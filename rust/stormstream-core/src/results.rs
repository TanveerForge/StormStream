use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use url::Url;

const ALLOWED_FORMATS: &[&str] = &["m3u8", "hls", "mpd", "dash", "mp4", "mkv", "webm", "ts", "mov"];
const ALLOWED_HDR: &[&str] = &["dolby-vision", "hdr10+", "hdr10", "hlg", "sdr"];
const ALLOWED_SKIP_TYPES: &[&str] = &["intro", "outro", "recap", "preview", "credits"];
const FORBIDDEN_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "proxy-authorization",
    "te",
    "trailer",
    "upgrade",
];
const FORBIDDEN_META_KEYS: &[&str] = &["__proto__", "constructor", "prototype"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceSubtitle {
    pub url: String,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceSkipTiming {
    pub start: f64,
    pub end: f64,
    #[serde(rename = "type")]
    pub timing_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceResult {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub result_type: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_live: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_download: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_languages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_timings: Option<Vec<SourceSkipTiming>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<Vec<SourceSubtitle>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultError {
    pub code: &'static str,
    pub message: String,
}

fn is_safe_http_url(raw: &str) -> bool {
    Url::parse(raw.trim())
        .map(|u| u.scheme() == "https" || u.scheme() == "http")
        .unwrap_or(false)
}

pub fn normalize_source_results(value: &Value) -> Result<Vec<SourceResult>, ResultError> {
    let Some(arr) = value.as_array() else {
        return Err(ResultError {
            code: "RESULT_INVALID",
            message: "Plugin result must be an array".into(),
        });
    };

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    for entry in arr {
        let Some(obj) = entry.as_object() else {
            return Err(ResultError {
                code: "RESULT_INVALID",
                message: "Each result entry must be an object".into(),
            });
        };
        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if id.is_empty() {
            return Err(ResultError {
                code: "RESULT_INVALID",
                message: "Result missing required 'id'".into(),
            });
        }
        if !seen_ids.insert(id.clone()) {
            continue; // keep first occurrence on duplicate ID
        }
        let title = obj
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if title.is_empty() {
            return Err(ResultError {
                code: "RESULT_INVALID",
                message: format!("Result '{id}' missing required 'title'"),
            });
        }
        let result_type = obj
            .get("type")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "source".into());
        let raw_url = obj
            .get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");
        if !is_safe_http_url(raw_url) {
            return Err(ResultError {
                code: "RESULT_INVALID_URL",
                message: format!("Result '{id}' has unsafe or invalid URL '{raw_url}'"),
            });
        }

        let format = obj
            .get("format")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|f| ALLOWED_FORMATS.contains(&f.as_str()));

        let hdr = obj
            .get("hdr")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|h| ALLOWED_HDR.contains(&h.as_str()));

        let audio_languages = obj.get("audioLanguages").and_then(|v| v.as_array()).map(|langs| {
            let mut seen = HashSet::new();
            let mut cleaned = Vec::new();
            for l in langs {
                if let Some(s) = l.as_str() {
                    let norm = s.trim().to_ascii_lowercase();
                    if !norm.is_empty() && seen.insert(norm.clone()) {
                        cleaned.push(norm);
                    }
                }
            }
            cleaned
        });

        let skip_timings = obj.get("skipTimings").and_then(|v| v.as_array()).map(|list| {
            list.iter()
                .filter_map(|item| {
                    let o = item.as_object()?;
                    let start = o.get("start")?.as_f64()?;
                    let end = o.get("end")?.as_f64()?;
                    let ty = o.get("type")?.as_str()?.trim().to_ascii_lowercase();
                    if start < 0.0 || end <= start || !ALLOWED_SKIP_TYPES.contains(&ty.as_str()) {
                        return None;
                    }
                    Some(SourceSkipTiming {
                        start,
                        end,
                        timing_type: ty,
                    })
                })
                .collect()
        });

        let headers = obj.get("headers").and_then(|v| v.as_object()).map(|raw| {
            let mut seen_lower = HashSet::new();
            let mut cleaned = BTreeMap::new();
            for (k, v) in raw {
                let lower = k.trim().to_ascii_lowercase();
                if lower.is_empty() || FORBIDDEN_HEADERS.contains(&lower.as_str()) {
                    continue;
                }
                if let Some(vs) = v.as_str() {
                    if !vs.contains('\r') && !vs.contains('\n') && seen_lower.insert(lower) {
                        cleaned.insert(k.trim().to_string(), vs.trim().to_string());
                    }
                }
            }
            cleaned
        });

        let subtitles = obj.get("subtitles").and_then(|v| v.as_array()).map(|subs| {
            subs.iter()
                .filter_map(|s| {
                    let o = s.as_object()?;
                    let url = o.get("url")?.as_str()?.trim();
                    if !is_safe_http_url(url) {
                        return None;
                    }
                    Some(SourceSubtitle {
                        url: url.to_string(),
                        lang: o.get("lang").and_then(|v| v.as_str()).map(|x| x.to_string()),
                        label: o.get("label").and_then(|v| v.as_str()).map(|x| x.to_string()),
                        format: o.get("format").and_then(|v| v.as_str()).map(|x| x.to_string()),
                    })
                })
                .collect()
        });

        let metadata = if let Some(raw_meta) = obj.get("metadata") {
            let Some(m) = raw_meta.as_object() else {
                return Err(ResultError {
                    code: "RESULT_INVALID",
                    message: format!("Result '{id}' metadata must be a flat object"),
                });
            };
            let mut cleaned = BTreeMap::new();
            for (k, v) in m {
                if FORBIDDEN_META_KEYS.contains(&k.as_str()) {
                    return Err(ResultError {
                        code: "RESULT_INVALID",
                        message: format!("Result '{id}' metadata contains forbidden key '{k}'"),
                    });
                }
                if v.is_object() || v.is_array() {
                    return Err(ResultError {
                        code: "RESULT_INVALID",
                        message: format!("Result '{id}' metadata key '{k}' must be a primitive"),
                    });
                }
                cleaned.insert(k.clone(), v.clone());
            }
            Some(cleaned)
        } else {
            None
        };

        out.push(SourceResult {
            id,
            title,
            result_type,
            url: raw_url.to_string(),
            quality: obj.get("quality").and_then(|v| v.as_str()).map(|s| s.trim().to_string()),
            format,
            source: obj.get("source").and_then(|v| v.as_str()).map(|s| s.trim().to_string()),
            poster: obj
                .get("poster")
                .and_then(|v| v.as_str())
                .filter(|u| is_safe_http_url(u))
                .map(|s| s.trim().to_string()),
            backdrop: obj
                .get("backdrop")
                .and_then(|v| v.as_str())
                .filter(|u| is_safe_http_url(u))
                .map(|s| s.trim().to_string()),
            description: obj.get("description").and_then(|v| v.as_str()).map(|s| s.trim().to_string()),
            year: obj.get("year").and_then(|v| v.as_u64()).map(|n| n as u32),
            is_live: obj.get("isLive").and_then(|v| v.as_bool()),
            is_download: obj.get("isDownload").and_then(|v| v.as_bool()),
            bitrate: obj.get("bitrate").and_then(|v| v.as_u64()),
            codec: obj.get("codec").and_then(|v| v.as_str()).map(|s| s.trim().to_ascii_lowercase()),
            hdr,
            audio_languages,
            size_bytes: obj.get("sizeBytes").and_then(|v| v.as_u64()),
            skip_timings,
            headers,
            subtitles,
            metadata,
        });
    }

    Ok(out)
}

pub fn quality_score(quality: Option<&str>) -> i32 {
    match quality.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "4k" => 100,
        "2160p" => 98,
        "uhd" => 96,
        "1440p" => 90,
        "1080p" => 80,
        "fhd" => 78,
        "720p" => 60,
        "hd" => 58,
        "576p" => 50,
        "480p" => 40,
        "360p" => 25,
        _ => 10,
    }
}

pub fn score_source(s: &SourceResult) -> i32 {
    let mut score = quality_score(s.quality.as_deref());
    score += match s.hdr.as_deref() {
        Some("dolby-vision") => 18,
        Some("hdr10+") => 14,
        Some("hdr10") => 12,
        Some("hlg") => 8,
        _ => 0,
    };
    score += match s.codec.as_deref() {
        Some("av1") => 8,
        Some("hevc") | Some("h265") => 6,
        Some("h264") | Some("avc") => 2,
        _ => 0,
    };
    if let Some(br) = s.bitrate {
        score += (br / 4_000_000).min(8) as i32;
    }
    score
}

pub fn deduplicate_and_rank(items: Vec<SourceResult>) -> (Vec<SourceResult>, usize) {
    let mut seen_urls = HashSet::new();
    let mut unique = Vec::new();
    let mut removed = 0;
    for item in items {
        if seen_urls.insert(item.url.clone()) {
            unique.push(item);
        } else {
            removed += 1;
        }
    }
    unique.sort_by(|a, b| {
        score_source(b)
            .cmp(&score_source(a))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.url.cmp(&b.url))
    });
    (unique, removed)
}

// --- Compatibility adapters (matching conformance/compat.json) ---

pub fn adapt_stremio_manifest(base_url: &str, input: &Value) -> Result<String, String> {
    let parsed = Url::parse(base_url).map_err(|e| format!("Invalid URL: {e}"))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Stremio addon baseUrl must be http or https".into());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Stremio addon baseUrl missing host".to_string())?
        .to_ascii_lowercase();
    if input.get("id").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        return Err("Stremio manifest missing id".into());
    }
    Ok(host)
}

pub fn adapt_stremio_streams(input: &Value) -> Result<Vec<SourceResult>, ResultError> {
    let arr = input
        .get("streams")
        .and_then(|v| v.as_array())
        .ok_or_else(|| ResultError {
            code: "RESULT_INVALID",
            message: "Missing streams array".into(),
        })?;
    let mut raw_list = Vec::new();
    for (i, s) in arr.iter().enumerate() {
        let Some(url) = s.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_safe_http_url(url) {
            continue;
        }
        let title = s
            .get("title")
            .or_else(|| s.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Stream")
            .lines()
            .next()
            .unwrap_or("Stream")
            .to_string();
        let format = if url.contains(".m3u8") {
            Some("m3u8")
        } else if url.contains(".mpd") {
            Some("mpd")
        } else if url.contains(".mp4") {
            Some("mp4")
        } else {
            None
        };
        let mut obj = serde_json::json!({
            "id": format!("stremio-{i}"),
            "title": title,
            "type": "source",
            "url": url,
        });
        if let Some(f) = format {
            obj["format"] = Value::String(f.into());
        }
        if let Some(hdrs) = s
            .get("behaviorHints")
            .and_then(|b| b.get("proxyHeaders"))
            .and_then(|p| p.get("request"))
        {
            obj["headers"] = hdrs.clone();
        }
        raw_list.push(obj);
    }
    normalize_source_results(&Value::Array(raw_list))
}

pub fn adapt_vega_streams(input: &Value) -> Result<Vec<SourceResult>, ResultError> {
    let arr = input.as_array().ok_or_else(|| ResultError {
        code: "RESULT_INVALID",
        message: "Expected array of Vega streams".into(),
    })?;
    let mut raw_list = Vec::new();
    for (i, s) in arr.iter().enumerate() {
        let Some(url) = s.get("link").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_safe_http_url(url) {
            continue;
        }
        let mut obj = serde_json::json!({
            "id": format!("vega-{i}"),
            "title": s.get("server").and_then(|v| v.as_str()).unwrap_or("Vega Stream"),
            "type": "source",
            "url": url,
        });
        for k in ["type", "quality", "headers", "subtitles"] {
            if let Some(v) = s.get(k) {
                let dst = if k == "type" { "format" } else { k };
                obj[dst] = v.clone();
            }
        }
        raw_list.push(obj);
    }
    normalize_source_results(&Value::Array(raw_list))
}

pub fn adapt_nuvio_streams(input: &Value) -> Result<Vec<SourceResult>, ResultError> {
    let arr = input.as_array().ok_or_else(|| ResultError {
        code: "RESULT_INVALID",
        message: "Expected array of Nuvio streams".into(),
    })?;
    let mut raw_list = Vec::new();
    for (i, s) in arr.iter().enumerate() {
        let Some(url) = s.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_safe_http_url(url) {
            continue;
        }
        let title = s
            .get("title")
            .or_else(|| s.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Nuvio Stream");
        let inferred_quality = if title.to_ascii_lowercase().contains("4k") {
            Some("4K")
        } else if title.contains("1080p") {
            Some("1080p")
        } else if title.contains("720p") {
            Some("720p")
        } else {
            None
        };
        let mut obj = serde_json::json!({
            "id": format!("nuvio-{i}"),
            "title": title,
            "type": "source",
            "url": url,
        });
        if let Some(q) = inferred_quality {
            obj["quality"] = Value::String(q.into());
        }
        for k in ["codec", "bitrate", "headers", "subtitles"] {
            if let Some(v) = s.get(k) {
                obj[k] = v.clone();
            }
        }
        raw_list.push(obj);
    }
    normalize_source_results(&Value::Array(raw_list))
}
