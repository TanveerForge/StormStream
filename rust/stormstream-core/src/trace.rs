use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionTrace {
    pub duration_ms: f64,
    pub http_requests: u64,
    pub http_bytes: u64,
    pub http_time_ms: f64,
    pub blocked_domains: u64,
    pub html_parses: u64,
    pub html_selects: u64,
    pub html_extracts: u64,
    pub bytecode_cache_hit: bool,
}
