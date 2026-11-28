//! Embedded assets: the built SPA and the baked map data.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use rust_embed::RustEmbed;

use crate::api::App;

#[derive(RustEmbed, Debug)]
#[folder = "../../frontend/dist"]
pub struct Ui;

#[derive(RustEmbed, Debug)]
#[folder = "../../baked"]
#[exclude = "*.part"]
pub struct Baked;

/// Embedded data is `'static` in release builds: reference it instead of copying it to the heap.
fn cow_bytes(c: std::borrow::Cow<'static, [u8]>) -> Bytes {
    match c {
        std::borrow::Cow::Borrowed(b) => Bytes::from_static(b),
        std::borrow::Cow::Owned(v) => Bytes::from(v),
    }
}

pub fn baked(path: &str) -> Option<Bytes> {
    Baked::get(path).map(|f| cow_bytes(f.data))
}

fn file_response(bytes: Bytes, path: &str, cache: &'static str) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut r = Response::new(Body::from(bytes));
    if let Ok(v) = HeaderValue::from_str(mime.as_ref()) {
        r.headers_mut().insert(header::CONTENT_TYPE, v);
    }
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}

/// Parses `bytes=a-b`, `bytes=a-`, `bytes=-n` into an inclusive range.
#[allow(clippy::many_single_char_names)] // a, b, s, e, n mirror the header grammar
pub fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        if n == 0 {
            return None;
        }
        (len.saturating_sub(n), len - 1)
    } else {
        let s: u64 = a.parse().ok()?;
        let e: u64 = if b.is_empty() {
            len - 1
        } else {
            b.parse::<u64>().ok()?.min(len - 1)
        };
        (s, e)
    };
    (start <= end && start < len).then_some((start, end))
}

pub async fn pmtiles(State(app): App, headers: HeaderMap) -> Response {
    let Some(data) = app.blobs.pmtiles.clone() else {
        return (StatusCode::NOT_FOUND, "no basemap baked").into_response();
    };
    let len = data.len() as u64;
    let base = |mut r: Response| {
        let h = r.headers_mut();
        h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=86400"),
        );
        r
    };
    let Some(range) = headers.get(header::RANGE) else {
        let mut r = Response::new(Body::from(data));
        r.headers_mut()
            .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        return base(r);
    };
    let parsed = range.to_str().ok().and_then(|h| parse_range(h, len));
    let Some((s, e)) = parsed else {
        let mut r = Response::new(Body::empty());
        *r.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
        if let Ok(v) = HeaderValue::from_str(&format!("bytes */{len}")) {
            r.headers_mut().insert(header::CONTENT_RANGE, v);
        }
        return base(r);
    };
    let (su, eu) = (usize::try_from(s).unwrap_or(0), usize::try_from(e).unwrap_or(0));
    let mut r = Response::new(Body::from(data.slice(su..=eu)));
    *r.status_mut() = StatusCode::PARTIAL_CONTENT;
    if let Ok(v) = HeaderValue::from_str(&format!("bytes {s}-{e}/{len}")) {
        r.headers_mut().insert(header::CONTENT_RANGE, v);
    }
    r.headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(e - s + 1));
    base(r)
}

/// `{fontstack}/{range}.pbf`; an unknown range of a known fontstack → 200 with an empty body.
pub async fn glyphs(Path((fontstack, file)): Path<(String, String)>) -> Response {
    let stacks: Vec<&str> = fontstack.split(',').map(str::trim).collect();
    for fs in &stacks {
        if let Some(b) = baked(&format!("glyphs/{fs}/{file}")) {
            let mut r = file_response(b, "x.pbf", "public, max-age=604800");
            r.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/x-protobuf"),
            );
            return r;
        }
    }
    let known = stacks
        .iter()
        .any(|fs| Baked::iter().any(|p| p.starts_with(&format!("glyphs/{fs}/"))));
    if known {
        let mut r = Response::new(Body::empty());
        r.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/x-protobuf"),
        );
        return r;
    }
    (StatusCode::NOT_FOUND, "unknown fontstack").into_response()
}

pub async fn sprites(Path(file): Path<String>) -> Response {
    if file.contains('/') || file.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    baked(&format!("sprites/{file}")).map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |b| file_response(b, &file, "public, max-age=604800"),
    )
}

pub async fn districts(State(app): App) -> Response {
    app.blobs.districts_geojson.clone().map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |b| file_response(b, "districts.geojson", "public, max-age=86400"),
    )
}

pub async fn robots() -> Response {
    file_response(
        Bytes::from_static(b"User-agent: *\nDisallow: /\n"),
        "robots.txt",
        "public, max-age=86400",
    )
}

/// SPA: a known file, else `index.html`.
pub async fn spa(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if !path.is_empty()
        && let Some(f) = Ui::get(path)
    {
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return file_response(cow_bytes(f.data), path, cache);
    }
    Ui::get("index.html").map_or_else(
        || (StatusCode::NOT_FOUND, "frontend not built").into_response(),
        |f| file_response(cow_bytes(f.data), "index.html", "no-cache"),
    )
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=95-200", 100), Some((95, 99)));
        assert_eq!(parse_range("bytes=200-300", 100), None);
        assert_eq!(parse_range("bytes=9-0", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        assert_eq!(parse_range("bytes=a-b", 100), None);
    }
}
