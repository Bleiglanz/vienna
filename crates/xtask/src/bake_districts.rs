//! `cargo xtask bake districts` (S3): the 23 district polygons from data.wien.gv.at.

use std::fs;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use vienna_routing::geo::simplify;

use crate::util::{agent, manifest_set, root, sha256_file};

const WFS: &str = "https://data.wien.gv.at/daten/geo?service=WFS&version=1.1.0&request=GetFeature&typeName=ogdwien:BEZIRKSGRENZEOGD&srsName=EPSG:4326&outputFormat=json";

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

fn ring(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
        .collect()
}

fn norm_polygon(rings: &Value) -> Value {
    Value::Array(
        rings
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let pts = simplify(&ring(r), 5.0);
                Value::Array(pts.iter().map(|p| json!([round6(p[0]), round6(p[1])])).collect())
            })
            .collect(),
    )
}

pub fn run_districts() -> Result<()> {
    let root = root();
    let raw: String = agent()
        .get(WFS)
        .call()
        .context("district WFS")?
        .body_mut()
        .with_config()
        .limit(200 * 1024 * 1024)
        .read_to_string()?;
    let raw: Value = serde_json::from_str(&raw)?;
    let mut features = Vec::new();
    for f in raw["features"].as_array().into_iter().flatten() {
        let p = &f["properties"];
        let number = p["BEZNR"].as_u64().context("BEZNR missing")?;
        let name = p["NAMEK"].as_str().unwrap_or_default();
        let g = &f["geometry"];
        let geometry = match g["type"].as_str() {
            Some("Polygon") => json!({ "type": "Polygon", "coordinates": norm_polygon(&g["coordinates"]) }),
            Some("MultiPolygon") => json!({
                "type": "MultiPolygon",
                "coordinates": g["coordinates"].as_array().into_iter().flatten().map(norm_polygon).collect::<Vec<_>>()
            }),
            other => bail!("unexpected geometry {other:?}"),
        };
        features.push(json!({ "type": "Feature", "properties": { "district": number, "name": name }, "geometry": geometry }));
    }
    features.sort_by_key(|f| f["properties"]["district"].as_u64());
    if features.len() != 23 {
        bail!("expected 23 districts, got {}", features.len());
    }
    let out = root.join("baked/districts.geojson");
    fs::write(
        &out,
        serde_json::to_string(&json!({ "type": "FeatureCollection", "features": features }))?,
    )?;
    let size = fs::metadata(&out)?.len();
    println!(
        "  districts.geojson: 23 districts, {:.0} kB",
        f64::from(u32::try_from(size).unwrap_or(0)) / 1e3
    );
    manifest_set(
        "districts",
        json!({
            "source": WFS,
            "licence": "CC BY 4.0 — Datenquelle: Stadt Wien – data.wien.gv.at",
            "count": 23,
            "size": size,
            "sha256": sha256_file(&out)?,
            "simplified_m": 5,
        }),
    )?;
    Ok(())
}
