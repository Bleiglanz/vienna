//! Leg geometries: routed once per `(profile, from_node, to_node)`, simplified to 2 m, cached.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use vienna_routing::Router;
use vienna_routing::geo::simplify;
use vrp_domain::{Problem, Profile};

use crate::views::{LegGeometry, LegKey};

pub const MAX_LEGS: usize = 400;

type Key = (Profile, u32, u32);

#[derive(Debug, Default)]
pub struct GeometryCache {
    map: Mutex<HashMap<Key, Arc<Vec<[f64; 2]>>>>,
}

impl GeometryCache {
    pub fn get_or_route(&self, router: &dyn Router, key: Key) -> Option<Arc<Vec<[f64; 2]>>> {
        if let Some(g) = self.map.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return Some(g);
        }
        let path = router.route(key.1, key.2, key.0).ok()?;
        let g = Arc::new(simplify(&path.geometry, 2.0));
        if let Ok(mut m) = self.map.lock() {
            if m.len() > 200_000 {
                m.clear();
            }
            m.insert(key, g.clone());
        }
        Some(g)
    }

    pub fn legs(&self, router: &dyn Router, p: &Problem, legs: &[LegKey]) -> Vec<LegGeometry> {
        legs.iter()
            .filter_map(|k| {
                let a = p.locations.get(k.from as usize)?;
                let b = p.locations.get(k.to as usize)?;
                let (na, nb) = (a.snapped.get(k.profile), b.snapped.get(k.profile));
                let mut coords: Vec<[f64; 2]> = if k.from == k.to {
                    vec![[na.point.lon, na.point.lat]]
                } else {
                    self.get_or_route(router, (k.profile, na.node, nb.node))?
                        .as_ref()
                        .clone()
                };
                // connect the pins to the road network
                coords.insert(0, [a.requested.lon, a.requested.lat]);
                coords.push([b.requested.lon, b.requested.lat]);
                Some(LegGeometry {
                    profile: k.profile,
                    from: k.from,
                    to: k.to,
                    coords,
                })
            })
            .collect()
    }
}
