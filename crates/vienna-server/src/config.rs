//! Configuration from the environment (§5.8).

use std::net::SocketAddr;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub database_url: Option<String>,
    pub max_concurrent_solves: usize,
    pub solver_threads: usize,
    pub max_sessions: u64,
    pub session_ttl: Duration,
    pub rate_sessions_per_min: u32,
    pub trust_proxy: bool,
    pub author_name: Option<String>,
    pub author_url: Option<String>,
    pub imprint_url: Option<String>,
    pub contact_email: Option<String>,
    /// Queue length above which `solve` answers 429 `busy`.
    pub max_queue: usize,
    pub sweep_interval: Duration,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn num<T: std::str::FromStr>(name: &str, default: T) -> T {
    var(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl Default for Config {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8080)),
            database_url: None,
            max_concurrent_solves: (cores / 2).max(1),
            solver_threads: 2,
            max_sessions: 500,
            session_ttl: Duration::from_hours(24),
            rate_sessions_per_min: 10,
            trust_proxy: false,
            author_name: None,
            author_url: None,
            imprint_url: None,
            contact_email: None,
            max_queue: 8,
            sweep_interval: Duration::from_mins(10),
        }
    }
}

impl Config {
    pub fn from_env() -> Self {
        let d = Self::default();
        Self {
            bind: var("BIND_ADDR").and_then(|v| v.parse().ok()).unwrap_or(d.bind),
            database_url: var("DATABASE_URL"),
            max_concurrent_solves: num("MAX_CONCURRENT_SOLVES", d.max_concurrent_solves).max(1),
            solver_threads: num("SOLVER_THREADS", d.solver_threads).max(1),
            max_sessions: num("MAX_SESSIONS", d.max_sessions),
            session_ttl: Duration::from_hours(num("SESSION_TTL_HOURS", 24u64)),
            rate_sessions_per_min: num("RATE_SESSIONS_PER_MIN", d.rate_sessions_per_min),
            trust_proxy: var("TRUST_PROXY").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
            author_name: var("AUTHOR_NAME"),
            author_url: var("AUTHOR_URL"),
            imprint_url: var("IMPRINT_URL"),
            contact_email: var("CONTACT_EMAIL"),
            max_queue: d.max_queue,
            sweep_interval: d.sweep_interval,
        }
    }
}
