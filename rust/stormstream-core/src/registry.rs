use crate::crypto::sha256_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use url::Url;

pub const REGISTRY_FEED_FORMAT: &str = "stream-plugin-engine-registry";
pub const REGISTRY_COLLECTION_FORMAT: &str = "stream-plugin-engine-collection";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Semver {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<String>,
}

fn parse_semver(raw: &str) -> Option<Semver> {
    let no_build = raw.trim().split('+').next()?;
    let (core, pre_str) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (no_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let pre = pre_str
        .map(|p| p.split('.').map(|s| s.to_string()).collect())
        .unwrap_or_default();
    Some(Semver {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn compare_semver(a: &str, b: &str) -> Option<Ordering> {
    let sa = parse_semver(a)?;
    let sb = parse_semver(b)?;
    match sa
        .major
        .cmp(&sb.major)
        .then(sa.minor.cmp(&sb.minor))
        .then(sa.patch.cmp(&sb.patch))
    {
        Ordering::Equal => {}
        non_eq => return Some(non_eq),
    }
    match (sa.pre.is_empty(), sb.pre.is_empty()) {
        (true, true) => Some(Ordering::Equal),
        (true, false) => Some(Ordering::Greater),
        (false, true) => Some(Ordering::Less),
        (false, false) => {
            for (xa, xb) in sa.pre.iter().zip(sb.pre.iter()) {
                if xa == xb {
                    continue;
                }
                let na = xa.parse::<u64>().ok();
                let nb = xb.parse::<u64>().ok();
                return Some(match (na, nb) {
                    (Some(va), Some(vb)) => va.cmp(&vb),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => xa.cmp(xb),
                });
            }
            Some(sa.pre.len().cmp(&sb.pre.len()))
        }
    }
}

pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> bool {
    let actual = hex::encode(sha256_bytes(bytes));
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

fn is_safe_relative_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains('\\') {
        return false;
    }
    trimmed
        .split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn is_http_url(raw: &str) -> bool {
    Url::parse(raw)
        .map(|u| u.scheme() == "https" || u.scheme() == "http")
        .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryFileEntry {
    pub path: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryPluginEntry {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub version: String,
    #[serde(default)]
    pub api_version: Option<u32>,
    pub url: String,
    pub manifest_url: String,
    pub sha256: String,
    #[serde(default)]
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub files: Vec<RegistryFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryFeed {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: Option<String>,
    pub plugins: Vec<RegistryPluginEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryCollection {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: Option<String>,
    pub repositories: Vec<String>,
}

pub fn validate_registry_feed(value: &Value) -> Result<RegistryFeed, Vec<String>> {
    let feed: RegistryFeed = match serde_json::from_value(value.clone()) {
        Ok(f) => f,
        Err(e) => return Err(vec![format!("Invalid registry feed: {e}")]),
    };
    let mut errors = Vec::new();
    if feed.format != REGISTRY_FEED_FORMAT {
        errors.push(format!("Expected format '{REGISTRY_FEED_FORMAT}'"));
    }
    if feed.version != 1 {
        errors.push(format!("Unsupported registry feed version {}", feed.version));
    }
    for p in &feed.plugins {
        if !is_http_url(&p.url) {
            errors.push(format!("Plugin '{}' has invalid url '{}'", p.id, p.url));
        }
        if !is_http_url(&p.manifest_url) {
            errors.push(format!(
                "Plugin '{}' has invalid manifestUrl '{}'",
                p.id, p.manifest_url
            ));
        }
        if !is_valid_sha256_hex(&p.sha256) {
            errors.push(format!("Plugin '{}' has missing or invalid sha256", p.id));
        }
        if let Some(msha) = &p.manifest_sha256 {
            if !is_valid_sha256_hex(msha) {
                errors.push(format!("Plugin '{}' has invalid manifestSha256", p.id));
            }
        }
        for f in &p.files {
            if !is_safe_relative_path(&f.path) {
                errors.push(format!(
                    "Plugin '{}' file path '{}' is unsafe",
                    p.id, f.path
                ));
            }
            if !is_http_url(&f.url) {
                errors.push(format!(
                    "Plugin '{}' file '{}' has invalid url",
                    p.id, f.path
                ));
            }
            if !is_valid_sha256_hex(&f.sha256) {
                errors.push(format!(
                    "Plugin '{}' file '{}' has invalid sha256",
                    p.id, f.path
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(feed)
    } else {
        Err(errors)
    }
}

pub fn validate_registry_collection(value: &Value) -> Result<RegistryCollection, Vec<String>> {
    let col: RegistryCollection = match serde_json::from_value(value.clone()) {
        Ok(c) => c,
        Err(e) => return Err(vec![format!("Invalid registry collection: {e}")]),
    };
    let mut errors = Vec::new();
    if col.format != REGISTRY_COLLECTION_FORMAT {
        errors.push(format!("Expected format '{REGISTRY_COLLECTION_FORMAT}'"));
    }
    if col.version != 1 {
        errors.push(format!(
            "Unsupported registry collection version {}",
            col.version
        ));
    }
    for repo in &col.repositories {
        if !is_http_url(repo) {
            errors.push(format!("Invalid repository URL '{repo}'"));
        }
    }
    if errors.is_empty() {
        Ok(col)
    } else {
        Err(errors)
    }
}
