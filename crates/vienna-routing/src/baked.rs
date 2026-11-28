//! Baked file `vienna_routing.bin.zst` = zstd(postcard(`BakedNetwork`)).

use serde::{Deserialize, Serialize};

use crate::RoutingError;

pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BakedProfile {
    pub graph: fast_paths::FastGraph,
    pub in_scc: Vec<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BakedNetwork {
    pub format: u32,
    /// `<osm-timestamp>-<first 12 hex of sha256 over the sorted edge list>`
    pub graph_version: String,
    /// `min_lon, min_lat, max_lon, max_lat`
    pub bbox: [f64; 4],
    /// `(lat, lon) × 1e6`, index = vertex id.
    pub nodes: Vec<(i32, i32)>,
    pub truck: BakedProfile,
    pub van: BakedProfile,
}

impl BakedNetwork {
    pub fn to_bytes(&self, level: i32) -> Result<Vec<u8>, RoutingError> {
        let raw = postcard::to_stdvec(self).map_err(|e| RoutingError::BadFile(e.to_string()))?;
        zstd::encode_all(raw.as_slice(), level).map_err(|e| RoutingError::BadFile(e.to_string()))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, RoutingError> {
        let raw = zstd::decode_all(bytes).map_err(|e| RoutingError::BadFile(e.to_string()))?;
        let net: Self = postcard::from_bytes(&raw).map_err(|e| RoutingError::BadFile(e.to_string()))?;
        if net.format != FORMAT {
            return Err(RoutingError::BadFile(format!(
                "format {} (expected {FORMAT})",
                net.format
            )));
        }
        Ok(net)
    }
}
