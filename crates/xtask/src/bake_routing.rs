//! `cargo xtask bake routing` (S2): OSM → per-profile CH graphs → `baked/vienna_routing.bin.zst`.

use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use osmpbf::{BlobDecode, BlobReader};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use vienna_routing::baked::{BakedNetwork, BakedProfile, FORMAT};
use vienna_routing::geo::haversine_lonlat;
use vienna_routing::{ChRouter, Router, VIENNA_BBOX};
use vrp_domain::Profile;
use vrp_domain::rng::SplitMix64;

use crate::util::{compact_http_date, download, hex, manifest_set, root, sha256_file};

pub const GEOFABRIK: &str = "https://download.geofabrik.de/europe/austria-latest.osm.pbf";
pub const BBBIKE: &str = "https://download.bbbike.org/osm/bbbike/Wien/Wien.osm.pbf";

const HIGHWAYS: [&str; 14] = [
    "motorway",
    "motorway_link",
    "trunk",
    "trunk_link",
    "primary",
    "primary_link",
    "secondary",
    "secondary_link",
    "tertiary",
    "tertiary_link",
    "unclassified",
    "residential",
    "living_street",
    "pedestrian",
];

/// Appendix B speeds (km/h); `None` = not admissible.
fn base_speed(highway: &str, profile: Profile) -> Option<f64> {
    let (t, v) = match highway {
        "motorway" => (70.0, 90.0),
        "trunk" => (60.0, 70.0),
        "motorway_link" | "trunk_link" => (40.0, 45.0),
        "primary" | "primary_link" => (38.0, 45.0),
        "secondary" | "secondary_link" => (32.0, 38.0),
        "tertiary" | "tertiary_link" => (28.0, 32.0),
        "unclassified" => (25.0, 30.0),
        "residential" => (22.0, 28.0),
        "living_street" => (8.0, 10.0),
        "pedestrian" => return if profile == Profile::Van { Some(6.0) } else { None },
        _ => return None,
    };
    Some(if profile == Profile::Truck { t } else { v })
}

/// Leading number of a tag value (`"3,5 t"` → 3.5).
fn leading_number(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    s[..end].parse().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Both,
    Forward,
    Backward,
}

#[derive(Clone, Debug)]
struct WayRec {
    refs: Vec<i64>,
    /// km/h per profile, `None` = not admissible.
    truck: Option<f64>,
    van: Option<f64>,
    dir: Dir,
}

fn classify<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Option<(Option<f64>, Option<f64>, Dir)> {
    let t: HashMap<&str, &str> = tags.collect();
    let hw = *t.get("highway")?;
    if !HIGHWAYS.contains(&hw) || t.get("area") == Some(&"yes") {
        return None;
    }
    let blocked = ["access", "vehicle", "motor_vehicle"]
        .iter()
        .any(|k| matches!(t.get(k), Some(&("no" | "private"))));
    let maxspeed = t.get("maxspeed").and_then(|s| leading_number(s));
    let maxweight = t.get("maxweight").and_then(|s| leading_number(s));
    let max_height = t.get("maxheight").and_then(|s| leading_number(s));
    let speed = |p: Profile| {
        let base = base_speed(hw, p)?;
        Some(match maxspeed {
            Some(ms) if ms > 0.0 && 0.85 * ms < base => 0.85 * ms,
            _ => base,
        })
    };
    let truck_ok = !blocked
        && t.get("hgv") != Some(&"no")
        && maxweight.is_none_or(|w| w >= 18.0)
        && max_height.is_none_or(|h| h >= 3.8);
    let van_ok = (!blocked || hw == "pedestrian")
        && maxweight.is_none_or(|w| w >= 3.5)
        && max_height.is_none_or(|h| h >= 2.8);
    let truck = if truck_ok { speed(Profile::Truck) } else { None };
    let van = if van_ok { speed(Profile::Van) } else { None };
    if truck.is_none() && van.is_none() {
        return None;
    }
    let dir = match t.get("oneway").copied() {
        Some("yes" | "true" | "1") => Dir::Forward,
        Some("-1" | "reverse") => Dir::Backward,
        _ if t.get("junction") == Some(&"roundabout") || hw == "motorway" => Dir::Forward,
        _ => Dir::Both,
    };
    Some((truck, van, dir))
}

fn in_bbox_e7(lat: i64, lon: i64) -> bool {
    // nano degrees → compare in f64 degrees
    #[allow(clippy::cast_precision_loss)] // coordinates in nano-degrees fit f64's mantissa
    let (la, lo) = (lat as f64 / 1e9, lon as f64 / 1e9);
    (VIENNA_BBOX[0]..=VIENNA_BBOX[2]).contains(&lo) && (VIENNA_BBOX[1]..=VIENNA_BBOX[3]).contains(&la)
}

struct Seg {
    a: i64,
    b: i64,
    truck: Option<f64>,
    van: Option<f64>,
    dir: Dir,
}

#[derive(Default)]
struct Parsed {
    nodes: Vec<(i64, i32, i32)>,
    ways: Vec<WayRec>,
}

fn parse(path: &std::path::Path) -> Result<Parsed> {
    let reader = BlobReader::from_path(path)?;
    let parts: Vec<Result<Parsed>> = reader
        .par_bridge()
        .map(|blob| -> Result<Parsed> {
            let blob = blob?;
            let mut out = Parsed::default();
            if let BlobDecode::OsmData(block) = blob.decode()? {
                for g in block.groups() {
                    for n in g.dense_nodes() {
                        if in_bbox_e7(n.nano_lat(), n.nano_lon()) {
                            out.nodes.push((n.id(), to_e6(n.nano_lat()), to_e6(n.nano_lon())));
                        }
                    }
                    for n in g.nodes() {
                        if in_bbox_e7(n.nano_lat(), n.nano_lon()) {
                            out.nodes.push((n.id(), to_e6(n.nano_lat()), to_e6(n.nano_lon())));
                        }
                    }
                    for w in g.ways() {
                        if let Some((truck, van, dir)) = classify(w.tags()) {
                            out.ways.push(WayRec {
                                refs: w.refs().collect(),
                                truck,
                                van,
                                dir,
                            });
                        }
                    }
                }
            }
            Ok(out)
        })
        .collect();
    let mut all = Parsed::default();
    for p in parts {
        let p = p?;
        all.nodes.extend(p.nodes);
        all.ways.extend(p.ways);
    }
    Ok(all)
}

fn to_e6(nano: i64) -> i32 {
    i32::try_from(nano / 1000).unwrap_or(0)
}

/// Iterative Kosaraju over CSR adjacency: membership of the largest SCC.
fn largest_scc(n: usize, edges: &[(u32, u32, usize)]) -> Vec<bool> {
    let csr = |rev: bool| {
        let mut start = vec![0usize; n + 1];
        for &(a, b, _) in edges {
            let s = if rev { b } else { a } as usize;
            start[s + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut adj = vec![0u32; edges.len()];
        let mut fill = start.clone();
        for &(a, b, _) in edges {
            let (s, t) = if rev { (b, a) } else { (a, b) };
            adj[fill[s as usize]] = t;
            fill[s as usize] += 1;
        }
        (start, adj)
    };
    let (fs, fa) = csr(false);
    let (rs, ra) = csr(true);
    // pass 1: post-order
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for s in 0..n {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        stack.push((s, fs[s]));
        while let Some(&mut (v, ref mut it)) = stack.last_mut() {
            if *it < fs[v + 1] {
                let w = fa[*it] as usize;
                *it += 1;
                if !seen[w] {
                    seen[w] = true;
                    stack.push((w, fs[w]));
                }
            } else {
                order.push(v);
                stack.pop();
            }
        }
    }
    // pass 2: components on the reverse graph
    let mut comp = vec![u32::MAX; n];
    let mut sizes: Vec<usize> = Vec::new();
    let mut st: Vec<usize> = Vec::new();
    for &s in order.iter().rev() {
        if comp[s] != u32::MAX {
            continue;
        }
        let c = u32::try_from(sizes.len()).unwrap_or(u32::MAX);
        let mut size = 0;
        comp[s] = c;
        st.push(s);
        while let Some(v) = st.pop() {
            size += 1;
            for &w in &ra[rs[v]..rs[v + 1]] {
                if comp[w as usize] == u32::MAX {
                    comp[w as usize] = c;
                    st.push(w as usize);
                }
            }
        }
        sizes.push(size);
    }
    let best = sizes
        .iter()
        .enumerate()
        .max_by_key(|(_, s)| **s)
        .map_or(0, |(i, _)| i);
    let best = u32::try_from(best).unwrap_or(0);
    comp.iter().map(|c| *c == best).collect()
}

struct ProfileBuild {
    baked: BakedProfile,
    edges: usize,
    scc: usize,
    prepare_s: f64,
}

fn build_profile(n: usize, edges: &[(u32, u32, usize)]) -> ProfileBuild {
    let in_scc = largest_scc(n, edges);
    let mut g = fast_paths::InputGraph::new();
    let mut count = 0;
    for &(a, b, w) in edges {
        if in_scc[a as usize] && in_scc[b as usize] {
            g.add_edge(a as usize, b as usize, w.max(1));
            count += 1;
        }
    }
    g.freeze();
    let t = Instant::now();
    let graph = fast_paths::prepare(&g);
    let scc = in_scc.iter().filter(|x| **x).count();
    ProfileBuild {
        baked: BakedProfile { graph, in_scc },
        edges: count,
        scc,
        prepare_s: t.elapsed().as_secs_f64(),
    }
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // one pipeline, numbered like S2
pub fn run() -> Result<()> {
    let t0 = Instant::now();
    let root = root();
    let cache = root.join(".cache/osm");
    // 1. download (fallback a: BBBike)
    let (source, pbf, lm) = {
        let dest = cache.join("austria-latest.osm.pbf");
        match download(GEOFABRIK, &dest, Some(Duration::from_hours(14 * 24))) {
            Ok(lm) => (GEOFABRIK, dest, lm),
            Err(e) => {
                println!("  geofabrik failed ({e}); trying BBBike");
                let dest = cache.join("Wien.osm.pbf");
                let lm = download(BBBIKE, &dest, Some(Duration::from_hours(14 * 24)))?;
                (BBBIKE, dest, lm)
            }
        }
    };
    let osm_ts = lm
        .as_deref()
        .map_or_else(|| "unknown".to_owned(), compact_http_date);
    println!("  OSM timestamp {osm_ts}");
    // 2.–3. parse
    let tp = Instant::now();
    let parsed = parse(&pbf).context("parsing PBF")?;
    println!(
        "  parsed {} in-bbox nodes, {} candidate ways in {:.1}s",
        parsed.nodes.len(),
        parsed.ways.len(),
        tp.elapsed().as_secs_f64()
    );
    let coords: HashMap<i64, (i32, i32)> = parsed.nodes.iter().map(|&(id, la, lo)| (id, (la, lo))).collect();
    // segments of maximal in-bbox runs
    let mut segs: Vec<Seg> = Vec::new();
    for w in &parsed.ways {
        for pair in w.refs.windows(2) {
            if coords.contains_key(&pair[0]) && coords.contains_key(&pair[1]) && pair[0] != pair[1] {
                segs.push(Seg {
                    a: pair[0],
                    b: pair[1],
                    truck: w.truck,
                    van: w.van,
                    dir: w.dir,
                });
            }
        }
    }
    // 4. vertex ids sorted by OSM id
    let mut ids: Vec<i64> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    ids.sort_unstable();
    ids.dedup();
    let index: HashMap<i64, u32> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    let nodes: Vec<(i32, i32)> = ids.iter().map(|id| coords[id]).collect();
    let n = nodes.len();
    println!("  {n} vertices, {} segments", segs.len());
    // 5.–6. directed, weighted edges per profile
    let mut edges_t: Vec<(u32, u32, usize)> = Vec::new();
    let mut edges_v: Vec<(u32, u32, usize)> = Vec::new();
    for s in &segs {
        let (ia, ib) = (index[&s.a], index[&s.b]);
        let pa = nodes[ia as usize];
        let pb = nodes[ib as usize];
        let len = haversine_lonlat(
            [f64::from(pa.1) / 1e6, f64::from(pa.0) / 1e6],
            [f64::from(pb.1) / 1e6, f64::from(pb.0) / 1e6],
        );
        for (speed, out) in [(s.truck, &mut edges_t), (s.van, &mut edges_v)] {
            let Some(kmh) = speed else { continue };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive ms weights
            let w = ((len / (kmh / 3.6)) * 1000.0).round().max(1.0) as usize;
            if s.dir != Dir::Backward {
                out.push((ia, ib, w));
            }
            if s.dir != Dir::Forward {
                out.push((ib, ia, w));
            }
        }
    }
    // graph version: sha256 over the sorted edge list
    let mut h = Sha256::new();
    for (tag, list) in [("t", &edges_t), ("v", &edges_v)] {
        let mut sorted = list.clone();
        sorted.sort_unstable();
        for (a, b, w) in sorted {
            h.update(format!("{tag},{a},{b},{w}\n").as_bytes());
        }
    }
    let graph_version = format!("{osm_ts}-{}", &hex(&h.finalize())[..12]);
    // 7.–8. SCC + CH per profile, in parallel
    println!("  preparing contraction hierarchies …");
    let (truck, van) = rayon::join(|| build_profile(n, &edges_t), || build_profile(n, &edges_v));
    println!(
        "  truck: {} edges, SCC {} ({:.0}s) · van: {} edges, SCC {} ({:.0}s)",
        truck.edges, truck.scc, truck.prepare_s, van.edges, van.scc, van.prepare_s
    );
    let net = BakedNetwork {
        format: FORMAT,
        graph_version: graph_version.clone(),
        bbox: VIENNA_BBOX,
        nodes,
        truck: truck.baked,
        van: van.baked,
    };
    // 9. write
    let out = root.join("baked/vienna_routing.bin.zst");
    fs::create_dir_all(root.join("baked"))?;
    let bytes = net.to_bytes(19).map_err(|e| anyhow::anyhow!("{e}"))?;
    fs::write(&out, &bytes)?;
    // 10. self-test through the real loader
    let tl = Instant::now();
    let router = ChRouter::from_bytes(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let load_s = tl.elapsed().as_secs_f64();
    let mut rng = SplitMix64::new(20_261_128);
    let mut query_ms = Vec::new();
    for (profile, bp) in [(Profile::Truck, &net.truck), (Profile::Van, &net.van)] {
        let scc: Vec<u32> = bp
            .in_scc
            .iter()
            .enumerate()
            .filter(|(i, s)| **s && *i < bp.graph.get_num_nodes())
            .filter_map(|(i, _)| u32::try_from(i).ok())
            .collect();
        let tq = Instant::now();
        for _ in 0..500 {
            let a = scc[rng.below(scc.len())];
            let b = scc[rng.below(scc.len())];
            if a == b {
                continue;
            }
            let p = router
                .route(a, b, profile)
                .map_err(|e| anyhow::anyhow!("self-test {profile:?} {a}->{b}: {e}"))?;
            if p.duration_s < 0 || p.geometry.len() < 2 {
                bail!("self-test {profile:?}: bad path {a}->{b}");
            }
            let first = router.node_point(a);
            let last = router.node_point(b);
            if p.geometry.first().copied() != first || p.geometry.last().copied() != last {
                bail!("self-test {profile:?}: endpoints do not match");
            }
        }
        query_ms.push(tq.elapsed().as_secs_f64() * 1000.0 / 500.0);
    }
    let size = bytes.len();
    println!(
        "  wrote {} ({:.1} MB), load {:.2}s, mean query {:.3} ms (truck) / {:.3} ms (van)",
        out.display(),
        f64::from(u32::try_from(size).unwrap_or(u32::MAX)) / 1e6,
        load_s,
        query_ms[0],
        query_ms[1]
    );
    manifest_set(
        "routing",
        serde_json::json!({
            "source": source,
            "osm_timestamp": osm_ts,
            "bbox": VIENNA_BBOX,
            "vertices": n,
            "edges": { "truck": truck.edges, "van": van.edges },
            "scc": { "truck": truck.scc, "van": van.scc },
            "file": "vienna_routing.bin.zst",
            "file_size": size,
            "sha256": sha256_file(&out)?,
            "graph_version": graph_version,
            "bake_seconds": t0.elapsed().as_secs_f64().round(),
            "prepare_seconds": { "truck": truck.prepare_s.round(), "van": van.prepare_s.round() },
            "load_seconds": load_s,
            "mean_query_ms": { "truck": query_ms[0], "van": query_ms[1] },
        }),
    )?;
    println!("  routing bake done in {:.0}s", t0.elapsed().as_secs_f64());
    Ok(())
}
