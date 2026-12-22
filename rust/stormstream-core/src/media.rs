use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use url::Url;

pub fn parse_query(input: &str) -> BTreeMap<String, String> {
    let s = input.trim().strip_prefix('?').unwrap_or(input.trim());
    let mut out = BTreeMap::new();
    if s.is_empty() {
        return out;
    }
    for (k, v) in url::form_urlencoded::parse(s.as_bytes()) {
        out.insert(k.into_owned(), v.into_owned());
    }
    out
}

fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

pub fn build_url(base: &str, params: &BTreeMap<String, String>) -> Result<String, String> {
    let mut url = Url::parse(base).map_err(|e| format!("Invalid base URL: {e}"))?;
    let existing = url.query().map(|s| s.to_string()).unwrap_or_default();
    let mut parts: Vec<String> = if existing.is_empty() {
        Vec::new()
    } else {
        existing.split('&').filter(|p| !p.is_empty()).map(|s| s.to_string()).collect()
    };
    for (k, v) in params {
        parts.push(format!("{}={}", encode_uri_component(k), encode_uri_component(v)));
    }
    if parts.is_empty() {
        url.set_query(None);
    } else {
        url.set_query(Some(&parts.join("&")));
    }
    Ok(url.to_string())
}

pub fn resolve_url(reference: &str, base: &str) -> Result<String, String> {
    let base_url = Url::parse(base).map_err(|e| format!("Invalid base URL: {e}"))?;
    base_url
        .join(reference.trim())
        .map(|u| u.to_string())
        .map_err(|e| format!("Invalid relative URL: {e}"))
}

pub fn parse_set_cookie(headers: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in headers {
        let first = line.split(';').next().unwrap_or("").trim();
        if let Some((k, v)) = first.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                out.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct M3u8Variant {
    pub url: String,
    pub bandwidth: Option<u64>,
    pub resolution: Option<String>,
    pub codecs: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct M3u8AudioTrack {
    pub name: Option<String>,
    pub language: Option<String>,
    pub group_id: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct M3u8Segment {
    pub url: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedM3u8 {
    pub kind: String,
    pub is_live: bool,
    pub variants: Vec<M3u8Variant>,
    pub audio_tracks: Vec<M3u8AudioTrack>,
    pub segments: Vec<M3u8Segment>,
    pub target_duration: Option<f64>,
}

fn parse_attr_list(raw: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut chars = raw.chars().peekable();
    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(' ' | '\t' | ',')) {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' {
                chars.next();
                break;
            }
            key.push(c);
            chars.next();
        }
        if key.is_empty() {
            break;
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                val.push(c);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    chars.next();
                    break;
                }
                val.push(c);
                chars.next();
            }
        }
        out.insert(key.trim().to_ascii_uppercase(), val);
    }
    out
}

pub fn parse_m3u8(playlist: &str, base_url: &str) -> ParsedM3u8 {
    let mut is_master = false;
    let mut has_endlist = false;
    let mut target_duration = None;
    let mut variants = Vec::new();
    let mut audio_tracks = Vec::new();
    let mut segments = Vec::new();
    let mut pending_stream_inf: Option<BTreeMap<String, String>> = None;
    let mut pending_duration: Option<f64> = None;

    for raw_line in playlist.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            is_master = true;
            pending_stream_inf = Some(parse_attr_list(rest));
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            is_master = true;
            let attrs = parse_attr_list(rest);
            if attrs.get("TYPE").map(|s| s.as_str()) == Some("AUDIO") {
                let uri = attrs
                    .get("URI")
                    .map(|u| resolve_url(u, base_url).unwrap_or_else(|_| u.clone()));
                audio_tracks.push(M3u8AudioTrack {
                    name: attrs.get("NAME").cloned(),
                    language: attrs.get("LANGUAGE").cloned(),
                    group_id: attrs.get("GROUP-ID").cloned(),
                    url: uri,
                });
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            target_duration = rest.trim().parse::<f64>().ok();
            continue;
        }
        if line == "#EXT-X-ENDLIST" {
            has_endlist = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let dur_part = rest.split(',').next().unwrap_or("0").trim();
            pending_duration = dur_part.parse::<f64>().ok();
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let resolved = resolve_url(line, base_url).unwrap_or_else(|_| line.to_string());
        if let Some(attrs) = pending_stream_inf.take() {
            variants.push(M3u8Variant {
                url: resolved,
                bandwidth: attrs.get("BANDWIDTH").and_then(|s| s.parse().ok()),
                resolution: attrs.get("RESOLUTION").cloned(),
                codecs: attrs.get("CODECS").cloned(),
            });
        } else if let Some(dur) = pending_duration.take() {
            segments.push(M3u8Segment {
                url: resolved,
                duration: dur,
            });
        }
    }

    let kind = if is_master { "master" } else { "media" };
    let is_live = !is_master && !has_endlist;
    ParsedM3u8 {
        kind: kind.to_string(),
        is_live,
        variants,
        audio_tracks,
        segments,
        target_duration,
    }
}

pub fn parse_iso8601_duration(raw: &str) -> Option<f64> {
    let s = raw.trim().strip_prefix("PT")?;
    let mut num = String::new();
    let mut total = 0.0;
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let v: f64 = num.parse().ok()?;
            num.clear();
            match c {
                'H' => total += v * 3600.0,
                'M' => total += v * 60.0,
                'S' => total += v,
                _ => return None,
            }
        }
    }
    if !num.is_empty() {
        return None;
    }
    Some(total)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MpdRepresentation {
    pub id: Option<String>,
    pub bandwidth: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Option<String>,
    pub lang: Option<String>,
    pub mime_type: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedMpd {
    pub is_live: bool,
    pub duration_seconds: Option<f64>,
    pub min_buffer_time_seconds: Option<f64>,
    pub video: Vec<MpdRepresentation>,
    pub audio: Vec<MpdRepresentation>,
    pub subtitles: Vec<MpdRepresentation>,
}

fn attr_str(e: &quick_xml::events::BytesStart<'_>, name: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        if a.key.as_ref() == name {
            return a.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

pub fn parse_mpd(xml: &str, base_url: &str) -> Result<ParsedMpd, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut is_live = false;
    let mut duration_seconds = None;
    let mut min_buffer_time_seconds = None;
    let mut video = Vec::new();
    let mut audio = Vec::new();
    let mut subtitles = Vec::new();

    let mut mpd_base = base_url.to_string();
    let mut current_tag = String::new();
    let mut in_base_url = false;
    let mut in_adaptation = false;
    let mut adapt_content_type = String::new();
    let mut adapt_mime = None;
    let mut adapt_lang = None;
    let mut current_rep: Option<MpdRepresentation> = None;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                current_tag = tag.clone();
                match tag.as_str() {
                    "MPD" => {
                        if attr_str(&e, b"type").as_deref() == Some("dynamic") {
                            is_live = true;
                        }
                        duration_seconds = attr_str(&e, b"mediaPresentationDuration")
                            .and_then(|s| parse_iso8601_duration(&s));
                        min_buffer_time_seconds = attr_str(&e, b"minBufferTime")
                            .and_then(|s| parse_iso8601_duration(&s));
                    }
                    "BaseURL" => in_base_url = true,
                    "AdaptationSet" => {
                        in_adaptation = true;
                        adapt_mime = attr_str(&e, b"mimeType");
                        adapt_lang = attr_str(&e, b"lang");
                        adapt_content_type = attr_str(&e, b"contentType").unwrap_or_else(|| {
                            if let Some(m) = adapt_mime.as_deref() {
                                if m.starts_with("video/") {
                                    "video".into()
                                } else if m.starts_with("audio/") {
                                    "audio".into()
                                } else if m.starts_with("text/") || m.contains("vtt") || m.contains("ttml") {
                                    "text".into()
                                } else {
                                    String::new()
                                }
                            } else {
                                String::new()
                            }
                        });
                    }
                    "Representation" if in_adaptation => {
                        current_rep = Some(MpdRepresentation {
                            id: attr_str(&e, b"id"),
                            bandwidth: attr_str(&e, b"bandwidth").and_then(|s| s.parse().ok()),
                            width: attr_str(&e, b"width").and_then(|s| s.parse().ok()),
                            height: attr_str(&e, b"height").and_then(|s| s.parse().ok()),
                            codecs: attr_str(&e, b"codecs"),
                            lang: attr_str(&e, b"lang").or_else(|| adapt_lang.clone()),
                            mime_type: attr_str(&e, b"mimeType").or_else(|| adapt_mime.clone()),
                            url: None,
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if tag == "Representation" && in_adaptation {
                    let rep = MpdRepresentation {
                        id: attr_str(&e, b"id"),
                        bandwidth: attr_str(&e, b"bandwidth").and_then(|s| s.parse().ok()),
                        width: attr_str(&e, b"width").and_then(|s| s.parse().ok()),
                        height: attr_str(&e, b"height").and_then(|s| s.parse().ok()),
                        codecs: attr_str(&e, b"codecs"),
                        lang: attr_str(&e, b"lang").or_else(|| adapt_lang.clone()),
                        mime_type: attr_str(&e, b"mimeType").or_else(|| adapt_mime.clone()),
                        url: None,
                    };
                    match adapt_content_type.as_str() {
                        "video" => video.push(rep),
                        "audio" => audio.push(rep),
                        "text" => subtitles.push(rep),
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_base_url && current_tag == "BaseURL" {
                    let val = t.unescape().map_err(|e| e.to_string())?.into_owned();
                    let resolved = resolve_url(&val, &mpd_base).unwrap_or(val);
                    if let Some(ref mut rep) = current_rep {
                        rep.url = Some(resolved);
                    } else {
                        mpd_base = resolved;
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match tag.as_str() {
                    "BaseURL" => in_base_url = false,
                    "Representation" => {
                        if let Some(rep) = current_rep.take() {
                            match adapt_content_type.as_str() {
                                "video" => video.push(rep),
                                "audio" => audio.push(rep),
                                "text" => subtitles.push(rep),
                                _ => {}
                            }
                        }
                    }
                    "AdaptationSet" => {
                        in_adaptation = false;
                        adapt_content_type.clear();
                        adapt_mime = None;
                        adapt_lang = None;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Invalid MPD XML: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(ParsedMpd {
        is_live,
        duration_seconds,
        min_buffer_time_seconds,
        video,
        audio,
        subtitles,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    let clean = raw.trim().replace(',', ".");
    let (hms, ms_str) = clean.split_once('.').unwrap_or((clean.as_str(), "0"));
    let parts: Vec<&str> = hms.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [hh, mm, ss] => (hh.parse::<u64>().ok()?, mm.parse::<u64>().ok()?, ss.parse::<u64>().ok()?),
        [mm, ss] => (0, mm.parse::<u64>().ok()?, ss.parse::<u64>().ok()?),
        _ => return None,
    };
    let mut ms_padded = ms_str.chars().take(3).collect::<String>();
    while ms_padded.len() < 3 {
        ms_padded.push('0');
    }
    let ms = ms_padded.parse::<u64>().ok()?;
    Some(((h * 3600) + (m * 60) + s) * 1000 + ms)
}

fn format_vtt_ts(ms: u64) -> String {
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let rem = ms % 1000;
    format!("{h:02}:{m:02}:{s:02}.{rem:03}")
}

pub fn parse_subtitles(input: &str) -> Vec<SubtitleCue> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() || lines[0] == "WEBVTT" {
            continue;
        }
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let timing = lines[arrow_idx];
        let Some((lhs, rhs)) = timing.split_once("-->") else {
            continue;
        };
        let rhs_ts = rhs.trim().split_whitespace().next().unwrap_or("");
        let (Some(start_ms), Some(end_ms)) = (parse_timestamp_ms(lhs), parse_timestamp_ms(rhs_ts)) else {
            continue;
        };
        let text = lines[arrow_idx + 1..].join("\n");
        cues.push(SubtitleCue {
            start_ms,
            end_ms,
            text,
        });
    }
    cues
}

pub fn srt_to_vtt(srt: &str) -> String {
    let cues = parse_subtitles(srt);
    let mut out = String::from("WEBVTT\n");
    for cue in cues {
        out.push('\n');
        out.push_str(&format!(
            "{} --> {}\n{}\n",
            format_vtt_ts(cue.start_ms),
            format_vtt_ts(cue.end_ms),
            cue.text
        ));
    }
    out
}
