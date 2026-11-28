//! Hosting guards (§5.8): per-IP token bucket for session creation, client IP extraction.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::Instant;

use axum::extract::ConnectInfo;
use axum::http::HeaderMap;
use axum::http::request::Parts;

/// Tokens refill continuously at `per_min / 60` per second, capacity `per_min`.
#[derive(Debug)]
pub struct RateLimiter {
    per_min: u32,
    buckets: Mutex<HashMap<IpAddr, (f64, Instant)>>,
}

impl RateLimiter {
    pub fn new(per_min: u32) -> Self {
        Self {
            per_min,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, ip: IpAddr) -> bool {
        let cap = f64::from(self.per_min);
        let Ok(mut b) = self.buckets.lock() else {
            return true;
        };
        if b.len() > 50_000 {
            b.clear();
        }
        let now = Instant::now();
        let e = b.entry(ip).or_insert((cap, now));
        let refill = now.duration_since(e.1).as_secs_f64() * cap / 60.0;
        e.0 = (e.0 + refill).min(cap);
        e.1 = now;
        if e.0 >= 1.0 {
            e.0 -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Client IP: the last `X-Forwarded-For` hop when `trust_proxy`, else the peer address.
pub fn client_ip(parts: &Parts, headers: &HeaderMap, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse().ok())
    {
        return ip;
    }
    parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([0, 0, 0, 0]), |c| c.0.ip())
}
