//! Road routing for Vienna: the `Router` trait, a contraction-hierarchy router over the
//! baked OSM graph, a haversine fallback, the baked file format and the district lookup.

pub mod baked;
pub mod ch;
pub mod districts;
pub mod geo;
pub mod haversine;

use thiserror::Error;
use vrp_domain::{GeoPoint, Location, Matrix, Meters, Profile, Seconds, SnappedPoint};

pub use baked::{BakedNetwork, BakedProfile};
pub use ch::ChRouter;
pub use districts::Districts;
pub use haversine::HaversineRouter;

/// `[lon, lat]` geometry plus the matrix values of one leg.
#[derive(Clone, Debug, PartialEq)]
pub struct RoutePath {
    pub duration_s: Seconds,
    pub distance_m: Meters,
    pub geometry: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RoutingError {
    #[error("point is outside the routing area")]
    OutsideArea,
    #[error("no path from node {from} to node {to}")]
    NoPath { from: u32, to: u32 },
    #[error("unknown node {0}")]
    UnknownNode(u32),
    #[error("bad baked file: {0}")]
    BadFile(String),
}

pub trait Router: Send + Sync + std::fmt::Debug {
    fn graph_version(&self) -> &str;
    /// Bounding box `[min_lon, min_lat, max_lon, max_lat]`.
    fn bbox(&self) -> [f64; 4];
    fn snap(&self, p: GeoPoint, profile: Profile) -> Result<SnappedPoint, RoutingError>;
    fn route(&self, from: u32, to: u32, profile: Profile) -> Result<RoutePath, RoutingError>;
    /// All ordered pairs per profile; diagonal 0.
    fn matrix(&self, locations: &[Location]) -> Result<Matrix, RoutingError>;
}

/// The bbox of the baked metro area.
pub const VIENNA_BBOX: [f64; 4] = [16.17, 48.10, 16.59, 48.33];

pub fn in_bbox(bbox: [f64; 4], p: GeoPoint) -> bool {
    p.lon >= bbox[0] && p.lon <= bbox[2] && p.lat >= bbox[1] && p.lat <= bbox[3]
}

/// Extend `m` (built for `locations[..n-1]`) by the last location: one route per new pair.
pub fn extend_matrix(
    router: &dyn Router,
    locations: &[Location],
    m: &mut Matrix,
) -> Result<(), RoutingError> {
    let n = locations.len();
    let Some(new) = n.checked_sub(1) else {
        return Ok(());
    };
    for profile in Profile::ALL {
        let node = |i: usize| locations[i].snapped.get(profile).node;
        let mut row_d = Vec::with_capacity(n);
        let mut row_m = Vec::with_capacity(n);
        let mut col: Vec<(Seconds, Meters)> = Vec::with_capacity(new);
        for i in 0..new {
            let out = router.route(node(new), node(i), profile)?;
            row_d.push(out.duration_s);
            row_m.push(out.distance_m);
            let back = router.route(node(i), node(new), profile)?;
            col.push((back.duration_s, back.distance_m));
        }
        row_d.push(0);
        row_m.push(0);
        let durs = m.durations_s.get_mut(profile);
        for (row, (d, _)) in durs.iter_mut().zip(&col) {
            row.push(*d);
        }
        durs.push(row_d);
        let dists = m.distances_m.get_mut(profile);
        for (row, (_, dm)) in dists.iter_mut().zip(&col) {
            row.push(*dm);
        }
        dists.push(row_m);
    }
    Ok(())
}
