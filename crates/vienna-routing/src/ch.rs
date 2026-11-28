//! Contraction-hierarchy router over the baked graph.

use std::sync::{Arc, Mutex};

use fast_paths::{FastGraph, PathCalculator};
use rayon::prelude::*;
use rstar::RTree;
use rstar::primitives::GeomWithData;
use vrp_domain::{GeoPoint, Location, Matrix, Meters, PerProfile, Profile, Seconds, SnappedPoint};

use crate::baked::BakedNetwork;
use crate::geo::{LON_SCALE, haversine_lonlat};
use crate::{RoutePath, Router, RoutingError, in_bbox};

type Pt = GeomWithData<[f64; 2], u32>;
type Rows = (Vec<Vec<Seconds>>, Vec<Vec<Meters>>);
type Row = (Vec<Seconds>, Vec<Meters>);

struct ProfileGraph {
    graph: FastGraph,
    tree: RTree<Pt>,
    /// Reusable path calculators: one is taken per query/thread and put back.
    pool: Mutex<Vec<PathCalculator>>,
}

impl std::fmt::Debug for ProfileGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileGraph")
            .field("nodes", &self.graph.get_num_nodes())
            .finish_non_exhaustive()
    }
}

impl ProfileGraph {
    fn with_calc<T>(&self, f: impl FnOnce(&mut PathCalculator, &FastGraph) -> T) -> T {
        let calc = self.pool.lock().ok().and_then(|mut p| p.pop());
        let mut calc = calc.unwrap_or_else(|| fast_paths::create_calculator(&self.graph));
        let out = f(&mut calc, &self.graph);
        if let Ok(mut p) = self.pool.lock() {
            p.push(calc);
        }
        out
    }
}

#[derive(Debug)]
struct Inner {
    graph_version: String,
    bbox: [f64; 4],
    nodes: Vec<[f64; 2]>,
    truck: ProfileGraph,
    van: ProfileGraph,
}

/// Cheap to clone; shared state lives behind an `Arc`.
#[derive(Clone, Debug)]
pub struct ChRouter {
    inner: Arc<Inner>,
}

fn project(lon: f64, lat: f64) -> [f64; 2] {
    [lon * LON_SCALE, lat]
}

impl ChRouter {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, RoutingError> {
        Self::from_network(BakedNetwork::from_bytes(bytes)?)
    }

    pub fn from_network(net: BakedNetwork) -> Result<Self, RoutingError> {
        let nodes: Vec<[f64; 2]> = net
            .nodes
            .iter()
            .map(|&(lat, lon)| [f64::from(lon) / 1e6, f64::from(lat) / 1e6])
            .collect();
        let build = |bp: crate::baked::BakedProfile| -> Result<ProfileGraph, RoutingError> {
            if bp.in_scc.len() != nodes.len() {
                return Err(RoutingError::BadFile("in_scc length mismatch".into()));
            }
            let n_graph = bp.graph.get_num_nodes();
            let pts: Vec<Pt> = bp
                .in_scc
                .iter()
                .enumerate()
                .filter(|(i, s)| **s && *i < n_graph)
                .filter_map(|(i, _)| {
                    let id = u32::try_from(i).ok()?;
                    let [lon, lat] = nodes[i];
                    Some(Pt::new(project(lon, lat), id))
                })
                .collect();
            Ok(ProfileGraph {
                graph: bp.graph,
                tree: RTree::bulk_load(pts),
                pool: Mutex::new(Vec::new()),
            })
        };
        let truck = build(net.truck)?;
        let van = build(net.van)?;
        Ok(Self {
            inner: Arc::new(Inner {
                graph_version: net.graph_version,
                bbox: net.bbox,
                nodes,
                truck,
                van,
            }),
        })
    }

    fn pg(&self, p: Profile) -> &ProfileGraph {
        match p {
            Profile::Truck => &self.inner.truck,
            Profile::Van => &self.inner.van,
        }
    }

    pub fn node_count(&self) -> usize {
        self.inner.nodes.len()
    }

    pub fn node_point(&self, node: u32) -> Option<[f64; 2]> {
        self.inner.nodes.get(node as usize).copied()
    }

    fn path_nodes(&self, from: u32, to: u32, profile: Profile) -> Result<(usize, Vec<usize>), RoutingError> {
        let pg = self.pg(profile);
        let n = pg.graph.get_num_nodes();
        if from as usize >= n {
            return Err(RoutingError::UnknownNode(from));
        }
        if to as usize >= n {
            return Err(RoutingError::UnknownNode(to));
        }
        if from == to {
            return Ok((0, vec![from as usize]));
        }
        pg.with_calc(|c, g| c.calc_path(g, from as usize, to as usize))
            .map(|p| (p.get_weight(), p.get_nodes().clone()))
            .ok_or(RoutingError::NoPath { from, to })
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // ms weights / metres in a city
    fn path(
        &self,
        from: u32,
        to: u32,
        profile: Profile,
    ) -> Result<(Seconds, Meters, Vec<usize>), RoutingError> {
        let (w, nodes) = self.path_nodes(from, to, profile)?;
        let dist: f64 = nodes
            .windows(2)
            .map(|p| haversine_lonlat(self.inner.nodes[p[0]], self.inner.nodes[p[1]]))
            .sum();
        Ok((
            (w as f64 / 1000.0).round() as Seconds,
            dist.round() as Meters,
            nodes,
        ))
    }
}

impl Router for ChRouter {
    fn graph_version(&self) -> &str {
        &self.inner.graph_version
    }

    fn bbox(&self) -> [f64; 4] {
        self.inner.bbox
    }

    fn snap(&self, p: GeoPoint, profile: Profile) -> Result<SnappedPoint, RoutingError> {
        if !in_bbox(self.inner.bbox, p) {
            return Err(RoutingError::OutsideArea);
        }
        let near = self
            .pg(profile)
            .tree
            .nearest_neighbor(&project(p.lon, p.lat))
            .ok_or(RoutingError::OutsideArea)?;
        let node = near.data;
        let [lon, lat] = self.inner.nodes[node as usize];
        let offset_m = haversine_lonlat([p.lon, p.lat], [lon, lat]);
        Ok(SnappedPoint {
            node,
            point: GeoPoint { lat, lon },
            offset_m,
        })
    }

    fn route(&self, from: u32, to: u32, profile: Profile) -> Result<RoutePath, RoutingError> {
        let (duration_s, distance_m, nodes) = self.path(from, to, profile)?;
        let geometry = nodes.into_iter().map(|n| self.inner.nodes[n]).collect();
        Ok(RoutePath {
            duration_s,
            distance_m,
            geometry,
        })
    }

    #[allow(clippy::many_single_char_names)] // matrix indices i, j and per-row d, m
    fn matrix(&self, locations: &[Location]) -> Result<Matrix, RoutingError> {
        let n = locations.len();
        let one = |profile: Profile| -> Result<Rows, RoutingError> {
            let rows: Vec<Result<Row, RoutingError>> = (0..n)
                .into_par_iter()
                .map(|i| {
                    let mut d = vec![0; n];
                    let mut m = vec![0; n];
                    for j in 0..n {
                        if i == j {
                            continue;
                        }
                        let a = locations[i].snapped.get(profile).node;
                        let b = locations[j].snapped.get(profile).node;
                        let (dur, dist, _) = self.path(a, b, profile)?;
                        d[j] = dur;
                        m[j] = dist;
                    }
                    Ok((d, m))
                })
                .collect();
            let mut ds = Vec::with_capacity(n);
            let mut ms = Vec::with_capacity(n);
            for r in rows {
                let (d, m) = r?;
                ds.push(d);
                ms.push(m);
            }
            Ok((ds, ms))
        };
        let (td, tm) = one(Profile::Truck)?;
        let (vd, vm) = one(Profile::Van)?;
        Ok(Matrix {
            durations_s: PerProfile { truck: td, van: vd },
            distances_m: PerProfile { truck: tm, van: vm },
        })
    }
}
