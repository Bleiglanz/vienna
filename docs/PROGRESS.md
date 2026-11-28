# Progress

## S0 — Preflight and skeleton

Tools: rustc 1.100.0 (0ef1bc386 2026-11-09) · cargo 1.100.0 (3acc79c0c 2026-11-05) · node v24.14.1 · npm 11.11.0 · git version 2.43.0 · docker: not installed · postgres binaries: 14 16 18 19 

Hosts (HTTP HEAD): crates.io 403 (HEAD rejected; cargo works) · registry.npmjs.org 200 · download.geofabrik.de 200 · build.protomaps.com 404 on / (root only) · github.com 200 · data.wien.gv.at 302 · download.bbbike.org 200.

Reference clone: .cache/ref/vrp at v1.25.0.
Exit: scripts/check.sh PASS on skeleton.

## S1 — Domain model, evaluator, constraints

`cargo test -p vrp-domain`: 61 tests (eval 21, plan/edit 18, shift 13, solve 7, property 2) + 33 ts-rs export tests — all pass. `scripts/check.sh` PASS. 33 TS types generated.

## S2 — Routing graph bake and router

`cargo xtask bake routing` (Geofabrik Austria, Last-Modified 2026-11-28 01:51 UTC, 817 MB): parse 5.8 s, 4.30 M in-bbox nodes, 156 915 vertices, 167 322 segments. Truck 236 426 edges / SCC 142 791; van 254 132 edges / SCC 151 717. CH preparation ~1 s per profile. File 8.4 MB. Bake 13 s, peak RSS 0.8 GB. Load 0.12–0.13 s. Mean query 0.04–0.06 ms. 10×10 matrix (both profiles) 22 ms.
Stephansplatz → Seestadt: van 14.7 km / 26 min, truck 16.0 km / 25 min.
`cargo test -p vienna-routing`: 7 tests pass, ChRouter tests NOT skipped (districts test skipped until S3).
Vertex count is near the low end of the expected 150–400 k: every OSM node on a kept way is a vertex, but only ~157 k nodes lie on drivable ways inside the bbox.

## S3 — Basemap bake

`cargo xtask bake tiles`: pmtiles CLI v1.31.2, build 20261128, `extract --bbox=16.17,48.10,16.59,48.33 --maxzoom=15` → `vienna.pmtiles` 39.2 MB (PMTiles v3, `pmtiles show` OK). Sprites `dark*` (4 files). Fontstacks from the generated style: Noto Sans Regular / Medium / Italic → glyphs 11.1 MB (all ranges kept, < 25 MB). 21 s.
`cargo xtask bake districts`: WFS `ogdwien:BEZIRKSGRENZEOGD` (layer name verified via GetCapabilities), 23 features, simplified to 5 m, 6 decimals → 71 kB. District test (Stephansplatz 1, Seestadt 22, Grinzing 19, Schwechat 0) passes.
