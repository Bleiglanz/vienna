#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::print_stdout)] // prints SKIPPED and measured numbers, as S2 asks

use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use vienna_routing::{ChRouter, Districts, HaversineRouter, Router};
use vrp_domain::{GeoPoint, Location, PerProfile, Profile};

const STEPHANSPLATZ: GeoPoint = GeoPoint {
    lat: 48.2085,
    lon: 16.3731,
};
const SEESTADT: GeoPoint = GeoPoint {
    lat: 48.2250,
    lon: 16.5080,
};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn ch() -> Option<&'static ChRouter> {
    static R: OnceLock<Option<ChRouter>> = OnceLock::new();
    R.get_or_init(|| {
        let bytes = std::fs::read(root().join("baked/vienna_routing.bin.zst")).ok()?;
        let t = Instant::now();
        let r = ChRouter::from_bytes(&bytes).expect("baked file loads");
        println!("ChRouter load: {:.2}s", t.elapsed().as_secs_f64());
        Some(r)
    })
    .as_ref()
}

fn loc(r: &dyn Router, p: GeoPoint) -> Location {
    Location {
        requested: p,
        snapped: PerProfile {
            truck: r.snap(p, Profile::Truck).unwrap(),
            van: r.snap(p, Profile::Van).unwrap(),
        },
    }
}

#[test]
fn haversine_router_basics() {
    let r = HaversineRouter::new();
    let a = r.snap(STEPHANSPLATZ, Profile::Van).unwrap();
    let b = r.snap(SEESTADT, Profile::Van).unwrap();
    let van = r.route(a.node, b.node, Profile::Van).unwrap();
    let truck = r.route(a.node, b.node, Profile::Truck).unwrap();
    assert!((13_000..14_000).contains(&van.distance_m), "{}", van.distance_m);
    assert!(truck.duration_s > van.duration_s);
    assert_eq!(van.geometry.len(), 2);
    assert_eq!(r.graph_version(), "haversine");
    let m = r.matrix(&[loc(&r, STEPHANSPLATZ), loc(&r, SEESTADT)]).unwrap();
    assert_eq!(m.durations_s.van[0][0], 0);
    assert_eq!(m.durations_s.van[0][1], van.duration_s);
}

#[test]
fn ch_stephansplatz_to_seestadt() {
    let Some(r) = ch() else {
        println!("SKIPPED: no baked graph");
        return;
    };
    let a = loc(r, STEPHANSPLATZ);
    let b = loc(r, SEESTADT);
    assert!(
        a.snapped.van.offset_m < 200.0,
        "snap offset {}",
        a.snapped.van.offset_m
    );
    let van = r
        .route(a.snapped.van.node, b.snapped.van.node, Profile::Van)
        .unwrap();
    let truck = r
        .route(a.snapped.truck.node, b.snapped.truck.node, Profile::Truck)
        .unwrap();
    println!(
        "van {} m / {} s · truck {} m / {} s",
        van.distance_m, van.duration_s, truck.distance_m, truck.duration_s
    );
    assert!(
        (9_000..=20_000).contains(&van.distance_m),
        "van distance {}",
        van.distance_m
    );
    assert!(
        (720..=2700).contains(&van.duration_s),
        "van duration {}",
        van.duration_s
    );
    // Compare both profiles over the same road points (the van may snap into the pedestrian zone).
    let van_same = r
        .route(a.snapped.truck.node, b.snapped.truck.node, Profile::Van)
        .unwrap();
    assert!(
        truck.duration_s >= van_same.duration_s,
        "truck {} < van {}",
        truck.duration_s,
        van_same.duration_s
    );
    assert!(van.geometry.len() > 10, "geometry follows the streets");
}

#[test]
fn ch_matrix_is_finite_and_asymmetric() {
    let Some(r) = ch() else {
        println!("SKIPPED: no baked graph");
        return;
    };
    let pts = [
        (48.2085, 16.3731),
        (48.2250, 16.5080),
        (48.2124, 16.3236),
        (48.1448, 16.3482),
        (48.2560, 16.3410),
        (48.1745, 16.3780),
        (48.1970, 16.2610),
        (48.3020, 16.4120),
        (48.1986, 16.3634),
        (48.2410, 16.3860),
    ];
    let locs: Vec<Location> = pts
        .iter()
        .map(|&(lat, lon)| loc(r, GeoPoint { lat, lon }))
        .collect();
    let t = Instant::now();
    let m = r.matrix(&locs).unwrap();
    println!(
        "10×10 matrix, both profiles: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let mut asym = false;
    for i in 0..10 {
        for j in 0..10 {
            let d = m.durations_s.van[i][j];
            assert!((0..4 * 3600).contains(&d));
            if i != j {
                assert!(d > 0);
                asym |= d != m.durations_s.van[j][i];
            }
        }
    }
    assert!(asym, "A→B differs from B→A somewhere");
    // mean query time
    let t = Instant::now();
    for i in 0..10 {
        for j in 0..10 {
            r.route(
                locs[i].snapped.truck.node,
                locs[j].snapped.truck.node,
                Profile::Truck,
            )
            .unwrap();
        }
    }
    println!("mean route query: {:.3} ms", t.elapsed().as_secs_f64() * 10.0);
}

#[test]
fn districts_lookup() {
    let Ok(text) = std::fs::read_to_string(root().join("baked/districts.geojson")) else {
        println!("SKIPPED: no districts file");
        return;
    };
    let d = Districts::from_geojson(&text).unwrap();
    assert_eq!(d.len(), 23);
    assert_eq!(d.district_of(STEPHANSPLATZ), 1);
    assert_eq!(d.district_of(SEESTADT), 22);
    assert_eq!(
        d.district_of(GeoPoint {
            lat: 48.2560,
            lon: 16.3410
        }),
        19,
        "Grinzing"
    );
    assert_eq!(
        d.district_of(GeoPoint {
            lat: 48.1410,
            lon: 16.4780
        }),
        0,
        "Schwechat"
    );
}
