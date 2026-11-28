//! Downloads, hashing and the bake manifest.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3600)))
        .user_agent("vienna-dispatch-xtask/0.1")
        .build()
        .into()
}

/// HEAD (falling back to a 1-byte range GET): status code, or `None` on network error.
pub fn probe(url: &str) -> Option<u16> {
    let a: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent("vienna-dispatch-xtask/0.1")
        .build()
        .into();
    match a.head(url).call() {
        Ok(r) if r.status().is_success() => Some(r.status().as_u16()),
        _ => a
            .get(url)
            .header("Range", "bytes=0-0")
            .call()
            .ok()
            .map(|r| r.status().as_u16()),
    }
}

/// Downloads `url` to `dest` unless it exists and is younger than `max_age`.
/// Writes to a temp name and renames. Returns the `Last-Modified` header if known.
pub fn download(url: &str, dest: &Path, max_age: Option<Duration>) -> Result<Option<String>> {
    let lm_path = dest.with_extension(format!(
        "{}.last-modified",
        dest.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    ));
    if let (Some(age), Ok(meta)) = (max_age, fs::metadata(dest)) {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|d| d < age);
        if fresh {
            println!("  cached: {}", dest.display());
            return Ok(fs::read_to_string(&lm_path).ok().map(|s| s.trim().to_owned()));
        }
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    println!("  downloading {url}");
    let mut resp = agent().get(url).call().with_context(|| format!("GET {url}"))?;
    let lm = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let tmp = dest.with_extension("part");
    let mut out = fs::File::create(&tmp)?;
    let mut reader = resp
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024 * 1024)
        .reader();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
    }
    drop(out);
    fs::rename(&tmp, dest)?;
    if let Some(lm) = &lm {
        fs::write(&lm_path, lm)?;
    }
    Ok(lm)
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Merges `section` into `baked/manifest.json`.
pub fn manifest_set(section: &str, value: serde_json::Value) -> Result<()> {
    let path = root().join("baked/manifest.json");
    let mut m: serde_json::Value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let Some(obj) = m.as_object_mut() else {
        bail!("manifest is not an object")
    };
    obj.insert(section.to_owned(), value);
    fs::write(&path, serde_json::to_string_pretty(&m)? + "\n")?;
    Ok(())
}

/// `Sat, 28 Nov 2026 01:51:16 GMT` → `20261128T015116Z`.
pub fn compact_http_date(s: &str) -> String {
    chrono::DateTime::parse_from_rfc2822(s).map_or_else(
        |_| "unknown".to_owned(),
        |d| d.with_timezone(&chrono::Utc).format("%Y%m%dT%H%M%SZ").to_string(),
    )
}
