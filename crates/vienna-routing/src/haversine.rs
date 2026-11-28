//! Straight-line router: great-circle distance × 1.35 at 28 km/h (truck) / 34 km/h (van).

use std::sync::Mutex;

use vrp_domain::{GeoPoint, Location, Matrix, PerProfile, Profile, SnappedPoint};

use crate::geo::haversine_m;
use crate::{RoutePath, Router, RoutingError, VIENNA_BBOX};

pub const DETOUR: f64 = 1.35;

/// Nodes are registered by `snap`; their ids index into an internal point list.
#[derive(Debug, Default)]
pub struct HaversineRouter {
    points: Mutex<Vec<GeoPoint>>,
}

impl HaversineRouter {
    pub fn new() -> Self {
        Self::default()
    }

    const fn speed_mps(profile: Profile) -> f64 {
        match profile {
            Profile::Truck => 28.0 / 3.6,
            Profile::Van => 34.0 / 3.6,
        }
    }

    fn point(&self, node: u32) -> Result<GeoPoint, RoutingError> {
        let pts = self.points.lock().map_err(|_| RoutingError::UnknownNode(node))?;
        pts.get(node as usize)
            .copied()
            .ok_or(RoutingError::UnknownNode(node))
    }

    #[allow(clippy::cast_possible_truncation)] // metres and seconds within a city fit i32
    fn leg(a: GeoPoint, b: GeoPoint, profile: Profile) -> (i32, i32) {
        let d = haversine_m(a, b) * DETOUR;
        ((d / Self::speed_mps(profile)).round() as i32, d.round() as i32)
    }
}

impl Router for HaversineRouter {
    fn graph_version(&self) -> &'static str {
        "haversine"
    }

    fn bbox(&self) -> [f64; 4] {
        VIENNA_BBOX
    }

    fn snap(&self, p: GeoPoint, _profile: Profile) -> Result<SnappedPoint, RoutingError> {
        let mut pts = self.points.lock().map_err(|_| RoutingError::OutsideArea)?;
        let node = if let Some(i) = pts.iter().position(|q| *q == p) {
            i
        } else {
            pts.push(p);
            pts.len() - 1
        };
        Ok(SnappedPoint {
            node: u32::try_from(node).map_err(|_| RoutingError::OutsideArea)?,
            point: p,
            offset_m: 0.0,
        })
    }

    fn route(&self, from: u32, to: u32, profile: Profile) -> Result<RoutePath, RoutingError> {
        let (a, b) = (self.point(from)?, self.point(to)?);
        let (duration_s, distance_m) = Self::leg(a, b, profile);
        Ok(RoutePath {
            duration_s,
            distance_m,
            geometry: vec![[a.lon, a.lat], [b.lon, b.lat]],
        })
    }

    fn matrix(&self, locations: &[Location]) -> Result<Matrix, RoutingError> {
        let build = |profile: Profile| {
            let mut d = vec![vec![0; locations.len()]; locations.len()];
            let mut m = vec![vec![0; locations.len()]; locations.len()];
            for (i, a) in locations.iter().enumerate() {
                for (j, b) in locations.iter().enumerate() {
                    if i != j {
                        let (dur, dist) = Self::leg(
                            a.snapped.get(profile).point,
                            b.snapped.get(profile).point,
                            profile,
                        );
                        d[i][j] = dur;
                        m[i][j] = dist;
                    }
                }
            }
            (d, m)
        };
        let (td, tm) = build(Profile::Truck);
        let (vd, vm) = build(Profile::Van);
        Ok(Matrix {
            durations_s: PerProfile { truck: td, van: vd },
            distances_m: PerProfile { truck: tm, van: vm },
        })
    }
}
