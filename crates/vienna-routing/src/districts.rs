//! District lookup over `baked/districts.geojson` (23 polygons with `district` and `name`).

use serde_json::Value;
use vrp_domain::GeoPoint;

#[derive(Clone, Debug)]
struct District {
    number: u8,
    name: String,
    bbox: [f64; 4],
    /// Outer rings, `[lon, lat]`.
    rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Clone, Debug, Default)]
pub struct Districts {
    items: Vec<District>,
}

fn ring_of(v: &Value) -> Option<Vec<[f64; 2]>> {
    v.as_array()?
        .iter()
        .map(|p| {
            let a = p.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
        })
        .collect()
}

#[allow(clippy::many_single_char_names)] // textbook ray casting notation
fn inside(ring: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (xi, yi) = (ring[i][0], ring[i][1]);
        let (xj, yj) = (ring[j][0], ring[j][1]);
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            c = !c;
        }
        j = i;
    }
    c
}

impl Districts {
    /// Parses a `GeoJSON` `FeatureCollection`; unknown features are skipped.
    pub fn from_geojson(text: &str) -> Result<Self, serde_json::Error> {
        let v: Value = serde_json::from_str(text)?;
        let mut items = Vec::new();
        for f in v["features"].as_array().into_iter().flatten() {
            let Some(number) = f["properties"]["district"]
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
            else {
                continue;
            };
            let name = f["properties"]["name"].as_str().unwrap_or_default().to_owned();
            let g = &f["geometry"];
            let polys: Vec<&Value> = match g["type"].as_str() {
                Some("Polygon") => vec![&g["coordinates"]],
                Some("MultiPolygon") => g["coordinates"]
                    .as_array()
                    .map_or_else(Vec::new, |a| a.iter().collect()),
                _ => Vec::new(),
            };
            let rings: Vec<Vec<[f64; 2]>> = polys
                .into_iter()
                .filter_map(|p| p.as_array().and_then(|r| r.first()).and_then(ring_of))
                .collect();
            let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for p in rings.iter().flatten() {
                bbox = [
                    bbox[0].min(p[0]),
                    bbox[1].min(p[1]),
                    bbox[2].max(p[0]),
                    bbox[3].max(p[1]),
                ];
            }
            items.push(District {
                number,
                name,
                bbox,
                rings,
            });
        }
        Ok(Self { items })
    }

    pub const fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub const fn len(&self) -> usize {
        self.items.len()
    }

    /// District number, `0` when no polygon contains the point.
    pub fn district_of(&self, p: GeoPoint) -> u8 {
        for d in &self.items {
            let b = d.bbox;
            if p.lon < b[0] || p.lon > b[2] || p.lat < b[1] || p.lat > b[3] {
                continue;
            }
            if d.rings.iter().any(|r| inside(r, p.lon, p.lat)) {
                return d.number;
            }
        }
        0
    }

    pub fn name_of(&self, number: u8) -> Option<&str> {
        self.items
            .iter()
            .find(|d| d.number == number)
            .map(|d| d.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_lookup() {
        let gj = r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"district":5,"name":"X"},
          "geometry":{"type":"Polygon","coordinates":[[[16.0,48.0],[16.1,48.0],[16.1,48.1],[16.0,48.1],[16.0,48.0]]]}}]}"#;
        let d = Districts::from_geojson(gj).unwrap();
        assert_eq!(
            d.district_of(GeoPoint {
                lat: 48.05,
                lon: 16.05
            }),
            5
        );
        assert_eq!(
            d.district_of(GeoPoint {
                lat: 48.2,
                lon: 16.05
            }),
            0
        );
        assert_eq!(d.name_of(5), Some("X"));
    }
}
