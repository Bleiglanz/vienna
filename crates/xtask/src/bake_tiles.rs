//! `cargo xtask bake tiles` (S3): Protomaps extract + dark sprites + glyphs.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail};

use crate::util::{agent, download, manifest_set, probe, root, sha256_file};

const BBOX: &str = "16.17,48.10,16.59,48.33";
const ASSETS_ZIP: &str = "https://github.com/protomaps/basemaps-assets/archive/refs/heads/main.zip";

fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd.output().with_context(|| format!("running {cmd:?}"))?;
    if !out.status.success() {
        bail!("{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// 1. The `pmtiles` CLI from the latest GitHub release.
fn pmtiles_cli(root: &Path) -> Result<(std::path::PathBuf, String)> {
    let bin_dir = root.join(".cache/bin");
    let bin = bin_dir.join("pmtiles");
    let rel: String = agent()
        .get("https://api.github.com/repos/protomaps/go-pmtiles/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_to_string()?;
    let rel: serde_json::Value = serde_json::from_str(&rel)?;
    let tag = rel["tag_name"].as_str().unwrap_or("unknown").to_owned();
    if bin.exists() {
        return Ok((bin, tag));
    }
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x86_64",
    };
    let url = rel["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["browser_download_url"].as_str())
        .find(|u| u.contains("Linux") && u.contains(arch) && u.ends_with(".tar.gz"))
        .context("no Linux tarball in the latest go-pmtiles release")?
        .to_owned();
    let tgz = bin_dir.join("pmtiles.tar.gz");
    download(&url, &tgz, None)?;
    run(Command::new("tar").arg("-xzf").arg(&tgz).arg("-C").arg(&bin_dir))?;
    if !bin.exists() {
        bail!("pmtiles binary not found after extracting {url}");
    }
    Ok((bin, tag))
}

/// 2. Newest daily build within 10 days.
fn newest_build() -> Option<(String, String)> {
    let today = chrono::Utc::now().date_naive();
    (0..10).find_map(|d| {
        let day = today - chrono::Duration::days(d);
        let name = day.format("%Y%m%d").to_string();
        let url = format!("https://build.protomaps.com/{name}.pmtiles");
        matches!(probe(&url), Some(200 | 206)).then_some((name, url))
    })
}

fn validate(path: &Path, cli: &Path) -> Result<u64> {
    let bytes = fs::read(path)?;
    if bytes.len() < 8 || &bytes[..7] != b"PMTiles" || bytes[7] != 3 {
        bail!("{} is not a PMTiles v3 archive", path.display());
    }
    run(Command::new(cli).arg("show").arg(path))?;
    let size = u64::try_from(bytes.len()).unwrap_or(0);
    if !(3_000_000..=200_000_000).contains(&size) {
        bail!("pmtiles size {size} outside 3–200 MB");
    }
    Ok(size)
}

fn copy_dir(from: &Path, to: &Path) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut total = 0;
    for e in fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            total += copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            total += fs::copy(&p, to.join(e.file_name()))?;
        }
    }
    Ok(total)
}

#[allow(clippy::too_many_lines)] // one pipeline, numbered like S3
pub fn run_tiles() -> Result<()> {
    let t0 = Instant::now();
    let root = root();
    let baked = root.join("baked");
    fs::create_dir_all(&baked)?;
    let (cli, cli_version) = pmtiles_cli(&root)?;
    println!("  pmtiles CLI {cli_version}");
    let (build, url) = newest_build().context("no Protomaps daily build found in the last 10 days")?;
    println!("  build {build}");
    let out = baked.join("vienna.pmtiles");
    let mut maxzoom = 15;
    let extract = |z: u32| {
        run(Command::new(&cli)
            .arg("extract")
            .arg(&url)
            .arg(&out)
            .arg(format!("--bbox={BBOX}"))
            .arg(format!("--maxzoom={z}")))
    };
    if let Err(e) = extract(15) {
        println!("  extract failed ({e}); retrying with --maxzoom=14");
        maxzoom = 14;
        extract(14)?;
    }
    let size = validate(&out, &cli)?;
    println!(
        "  vienna.pmtiles {:.1} MB",
        f64::from(u32::try_from(size).unwrap_or(0)) / 1e6
    );

    // 5. sprites and glyphs
    let zip = root.join(".cache/basemaps-assets.zip");
    let mut assets_ok = true;
    if let Err(e) = download(ASSETS_ZIP, &zip, Some(std::time::Duration::from_hours(30 * 24))) {
        println!("  assets zip unreachable: {e}");
        assets_ok = false;
    }
    let mut fontstacks: Vec<String> = Vec::new();
    let mut glyph_bytes = 0;
    if assets_ok {
        let unz = root.join(".cache/basemaps-assets");
        if !unz.exists() {
            run(Command::new("unzip")
                .arg("-q")
                .arg("-o")
                .arg(&zip)
                .arg("-d")
                .arg(&unz))?;
        }
        let base = unz.join("basemaps-assets-main");
        let sprites = baked.join("sprites");
        fs::create_dir_all(&sprites)?;
        for e in fs::read_dir(base.join("sprites/v4"))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("dark") {
                fs::copy(e.path(), sprites.join(&name))?;
            }
        }
        let stacks = run(Command::new("node")
            .arg("scripts/fontstacks.mjs")
            .current_dir(root.join("frontend")))?;
        fontstacks = serde_json::from_str(stacks.trim())?;
        let glyphs = baked.join("glyphs");
        for fs_name in &fontstacks {
            glyph_bytes += copy_dir(&base.join("fonts").join(fs_name), &glyphs.join(fs_name))?;
        }
        if glyph_bytes > 25_000_000 {
            // keep only ranges below 1024 and 7680–8447
            for fs_name in &fontstacks {
                for e in fs::read_dir(glyphs.join(fs_name))? {
                    let e = e?;
                    let name = e.file_name().to_string_lossy().into_owned();
                    let start: u32 = name.split('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    if !(start < 1024 || (7680..=8447).contains(&start)) {
                        fs::remove_file(e.path())?;
                    }
                }
            }
        }
    }
    manifest_set(
        "tiles",
        serde_json::json!({
            "build": build,
            "source": url,
            "cli_version": cli_version,
            "bbox": BBOX,
            "zoom": [0, maxzoom],
            "file": "vienna.pmtiles",
            "size": size,
            "sha256": sha256_file(&out)?,
            "fontstacks": fontstacks,
            "glyph_bytes": glyph_bytes,
            "assets": if assets_ok { ASSETS_ZIP } else { "unavailable" },
            "bake_seconds": t0.elapsed().as_secs_f64().round(),
        }),
    )?;
    println!("  tiles bake done in {:.0}s", t0.elapsed().as_secs_f64());
    Ok(())
}
