//! Small geodesy helpers.

use vrp_domain::GeoPoint;

pub const EARTH_RADIUS_M: f64 = 6_371_008.8;
/// cos(48.2°): longitude scale used to make planar distances isotropic around Vienna.
pub const LON_SCALE: f64 = 0.666_532;

pub fn haversine_m(a: GeoPoint, b: GeoPoint) -> f64 {
    let (la1, la2) = (a.lat.to_radians(), b.lat.to_radians());
    let dla = la2 - la1;
    let dlo = (b.lon - a.lon).to_radians();
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().asin()
}

pub fn haversine_lonlat(a: [f64; 2], b: [f64; 2]) -> f64 {
    haversine_m(
        GeoPoint { lat: a[1], lon: a[0] },
        GeoPoint { lat: b[1], lon: b[0] },
    )
}

/// Douglas–Peucker over `[lon, lat]` points with a tolerance in metres (local planar projection).
pub fn simplify(points: &[[f64; 2]], tolerance_m: f64) -> Vec<[f64; 2]> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let m_per_deg = EARTH_RADIUS_M.to_radians();
    let proj: Vec<(f64, f64)> = points
        .iter()
        .map(|p| (p[0] * LON_SCALE * m_per_deg, p[1] * m_per_deg))
        .collect();
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((s, e)) = stack.pop() {
        if e <= s + 1 {
            continue;
        }
        let (ax, ay) = proj[s];
        let (bx, by) = proj[e];
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let mut best = (0.0, s);
        for (i, &(px, py)) in proj.iter().enumerate().take(e).skip(s + 1) {
            let d = if len2 == 0.0 {
                ((px - ax).powi(2) + (py - ay).powi(2)).sqrt()
            } else {
                let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
            };
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > tolerance_m {
            keep[best.1] = true;
            stack.push((s, best.1));
            stack.push((best.1, e));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_known_distance() {
        // Stephansplatz → Seestadt, roughly 10 km apart.
        let d = haversine_m(
            GeoPoint {
                lat: 48.2085,
                lon: 16.3731,
            },
            GeoPoint {
                lat: 48.2250,
                lon: 16.5080,
            },
        );
        assert!((9_900.0..10_200.0).contains(&d), "{d}");
    }

    #[test]
    fn simplify_drops_collinear_points() {
        let line = vec![[16.0, 48.0], [16.001, 48.0], [16.002, 48.0], [16.003, 48.0]];
        assert_eq!(simplify(&line, 2.0), vec![[16.0, 48.0], [16.003, 48.0]]);
        let bent = vec![[16.0, 48.0], [16.001, 48.001], [16.002, 48.0]];
        assert_eq!(simplify(&bent, 2.0).len(), 3);
    }
}
