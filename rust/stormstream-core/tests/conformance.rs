use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use stormstream_core::crypto;
use stormstream_core::manifest::{
    resolve_visible_settings, validate_manifest_value, validate_settings_list, PluginSetting,
};
use stormstream_core::media;
use stormstream_core::policy::{classify_address, domain_pattern_matches, is_address_allowed};
use stormstream_core::registry::{compare_semver, validate_registry_feed};
use stormstream_core::results::{
    adapt_nuvio_streams, adapt_stremio_manifest, adapt_stremio_streams, adapt_vega_streams,
    deduplicate_and_rank, normalize_source_results,
};
use stormstream_core::sandbox::{discover_plugin_capabilities, execute_plugin, PluginPackage};
use stormstream_core::store::{is_valid_store_key, sanitize_store_value, sanitize_store_value_json};

fn load_conformance(name: &str) -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../StreamPluginEngine/conformance")
        .join(name);
    let raw = fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("Missing conformance file {}: {e}", p.display()));
    serde_json::from_str(&raw).expect("invalid conformance JSON")
}

#[test]
fn conformance_manifest() {
    let cases = load_conformance("manifest.json");
    for c in cases.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let expected_ok = c["ok"].as_bool().unwrap();
        let got = validate_manifest_value(&c["input"]);
        assert_eq!(got.is_ok(), expected_ok, "manifest case failed: {name} -> {got:?}");
    }
}

#[test]
fn conformance_domains() {
    let cases = load_conformance("domains.json");
    for c in cases.as_array().unwrap() {
        let host = c["host"].as_str().unwrap();
        let pat = c["pattern"].as_str().unwrap();
        let expected = c["match"].as_bool().unwrap();
        assert_eq!(
            domain_pattern_matches(host, pat),
            expected,
            "domain match failed: host={host} pattern={pat}"
        );
    }
}

#[test]
fn conformance_network() {
    let cases = load_conformance("network.json");
    for c in cases.as_array().unwrap() {
        let addr = c["address"].as_str().unwrap();
        let expected_class = c["class"].as_str();
        let expected_allowed = c["allowed"].as_bool().unwrap();
        let got_class = classify_address(addr).map(|cl| cl.as_str());
        assert_eq!(got_class, expected_class, "class mismatch for {addr}");
        assert_eq!(is_address_allowed(addr), expected_allowed, "allowed mismatch for {addr}");
    }
}

#[test]
fn conformance_results() {
    let cases = load_conformance("results.json");
    for c in cases.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let expected_ok = c["ok"].as_bool().unwrap();
        let got = normalize_source_results(&c["input"]);
        assert_eq!(got.is_ok(), expected_ok, "results case failed: {name} -> {got:?}");
        if expected_ok {
            let items = got.unwrap();
            assert_eq!(items.len(), c["expectedCount"].as_u64().unwrap() as usize, "{name}");
            if name.contains("rich playback") {
                assert_eq!(items[0].title, "Movie 4K");
                assert_eq!(items[0].audio_languages.as_ref().unwrap(), &vec!["en", "ja"]);
                assert_eq!(items[0].skip_timings.as_ref().unwrap().len(), 1);
                let hdrs = items[0].headers.as_ref().unwrap();
                assert_eq!(hdrs.len(), 1);
                assert!(!hdrs.contains_key("Host"));
            }
            if name.contains("isLive") {
                assert_eq!(items[0].is_live, Some(true));
                assert_eq!(items[0].format, None);
            }
        } else if let Some(code) = c["errorCode"].as_str() {
            assert_eq!(got.unwrap_err().code, code, "{name}");
        }
    }
}

#[test]
fn conformance_store() {
    let data = load_conformance("store.json");
    for k in data["keys"].as_array().unwrap() {
        let key = k["key"].as_str().unwrap();
        assert_eq!(is_valid_store_key(key), k["valid"].as_bool().unwrap(), "key={key}");
    }
    for v in data["values"].as_array().unwrap() {
        let name = v["name"].as_str().unwrap();
        let expected_ok = v["ok"].as_bool().unwrap();
        let got = if let Some(raw) = v["valueJson"].as_str() {
            sanitize_store_value_json(raw).map(|_| 0)
        } else if let Some(depth) = v["depth"].as_u64() {
            let mut nested = json!(1);
            for _ in 0..depth {
                nested = json!({ "n": nested });
            }
            sanitize_store_value(&nested)
        } else if let Some(count) = v["repeatCount"].as_u64() {
            let ch = v["repeatChar"].as_str().unwrap();
            let val = Value::String(ch.repeat(count as usize));
            sanitize_store_value(&val)
        } else {
            sanitize_store_value(&v["value"])
        };
        assert_eq!(got.is_ok(), expected_ok, "store value case failed: {name} -> {got:?}");
        if !expected_ok {
            if let Some(code) = v["errorCode"].as_str() {
                assert_eq!(got.unwrap_err().code, code, "{name}");
            }
        }
    }
}

#[test]
fn conformance_registry() {
    let data = load_conformance("registry.json");
    for s in data["semver"].as_array().unwrap() {
        let a = s["a"].as_str().unwrap();
        let b = s["b"].as_str().unwrap();
        let exp = match s["expected"].as_i64().unwrap() {
            -1 => Ordering::Less,
            0 => Ordering::Equal,
            _ => Ordering::Greater,
        };
        assert_eq!(compare_semver(a, b), Some(exp), "semver {a} vs {b}");
    }
    for f in data["feeds"].as_array().unwrap() {
        let name = f["name"].as_str().unwrap();
        let res = validate_registry_feed(&f["input"]);
        assert_eq!(res.is_ok(), f["ok"].as_bool().unwrap(), "feed case failed: {name} -> {res:?}");
    }
}

#[test]
fn conformance_settings() {
    let data = load_conformance("settings.json");
    for m in data["manifests"].as_array().unwrap() {
        let name = m["name"].as_str().unwrap();
        let settings: Vec<PluginSetting> =
            serde_json::from_value(m["settings"].clone()).expect("settings deserialize");
        let errs = validate_settings_list(&settings, &[]);
        assert_eq!(errs.is_empty(), m["ok"].as_bool().unwrap(), "settings case failed: {name} -> {errs:?}");
    }
    for vis in data["visibility"].as_array().unwrap() {
        let name = vis["name"].as_str().unwrap();
        let settings: Vec<PluginSetting> =
            serde_json::from_value(vis["settings"].clone()).unwrap();
        let values: HashMap<String, Value> =
            serde_json::from_value(vis["values"].clone()).unwrap();
        let got: Vec<String> = resolve_visible_settings(&settings, &values)
            .into_iter()
            .map(|s| s.key.clone())
            .collect();
        let exp: Vec<String> = vis["expectedKeys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(got, exp, "visibility case failed: {name}");
    }
}

#[test]
fn conformance_sdk() {
    let d = load_conformance("sdk.json");

    for c in d["base64"].as_array().unwrap() {
        let t = c["text"].as_str().unwrap();
        let e = c["encoded"].as_str().unwrap();
        assert_eq!(crypto::base64_encode(t), e);
        assert_eq!(crypto::base64_decode(e).unwrap(), t);
    }
    for c in d["sha256"].as_array().unwrap() {
        assert_eq!(crypto::sha256_hex(c["text"].as_str().unwrap()), c["hex"].as_str().unwrap());
    }
    for c in d["hmacSha256"].as_array().unwrap() {
        assert_eq!(
            crypto::hmac_sha256_hex(c["key"].as_str().unwrap(), c["message"].as_str().unwrap()).unwrap(),
            c["hex"].as_str().unwrap()
        );
    }
    for c in d["query"].as_array().unwrap() {
        let got = media::parse_query(c["input"].as_str().unwrap());
        let exp: BTreeMap<String, String> = serde_json::from_value(c["expected"].clone()).unwrap();
        assert_eq!(got, exp);
    }
    for c in d["buildUrl"].as_array().unwrap() {
        let params: BTreeMap<String, String> = serde_json::from_value(c["params"].clone()).unwrap();
        assert_eq!(
            media::build_url(c["base"].as_str().unwrap(), &params).unwrap(),
            c["expected"].as_str().unwrap()
        );
    }
    for c in d["m3u8"].as_array().unwrap() {
        let parsed = media::parse_m3u8(c["playlist"].as_str().unwrap(), c["baseUrl"].as_str().unwrap());
        assert_eq!(parsed.kind, c["kind"].as_str().unwrap());
        if let Some(live) = c["isLive"].as_bool() {
            assert_eq!(parsed.is_live, live);
        }
        if let Some(n) = c["segmentCount"].as_u64() {
            assert_eq!(parsed.segments.len(), n as usize);
            assert_eq!(parsed.segments[0].url, c["firstUrl"].as_str().unwrap());
        }
        if let Some(n) = c["variantCount"].as_u64() {
            assert_eq!(parsed.variants.len(), n as usize);
            assert_eq!(parsed.variants[0].url, c["firstUrl"].as_str().unwrap());
        }
    }
    for c in d["aesCbc"].as_array().unwrap() {
        let ct = crypto::aes_cbc_encrypt_hex(
            c["keyHex"].as_str().unwrap(),
            c["ivHex"].as_str().unwrap(),
            c["plaintext"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(ct, c["ciphertextHex"].as_str().unwrap());
        let pt = crypto::aes_cbc_decrypt_utf8(
            c["keyHex"].as_str().unwrap(),
            c["ivHex"].as_str().unwrap(),
            &ct,
        )
        .unwrap();
        assert_eq!(pt, c["plaintext"].as_str().unwrap());
    }
    for c in d["aesCtr"].as_array().unwrap() {
        let ct = crypto::aes_ctr_encrypt_hex(
            c["keyHex"].as_str().unwrap(),
            c["counterHex"].as_str().unwrap(),
            c["plaintext"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(ct, c["ciphertextHex"].as_str().unwrap());
        let pt = crypto::aes_ctr_decrypt_utf8(
            c["keyHex"].as_str().unwrap(),
            c["counterHex"].as_str().unwrap(),
            &ct,
        )
        .unwrap();
        assert_eq!(pt, c["plaintext"].as_str().unwrap());
    }
    for c in d["pbkdf2Sha256"].as_array().unwrap() {
        let got = crypto::pbkdf2_sha256_hex(
            c["password"].as_str().unwrap(),
            c["salt"].as_str().unwrap(),
            c["iterations"].as_u64().unwrap() as u32,
            c["keyLenBytes"].as_u64().unwrap() as usize,
        )
        .unwrap();
        assert_eq!(got, c["hex"].as_str().unwrap());
    }
    for c in d["resolveUrl"].as_array().unwrap() {
        assert_eq!(
            media::resolve_url(c["ref"].as_str().unwrap(), c["base"].as_str().unwrap()).unwrap(),
            c["expected"].as_str().unwrap()
        );
    }
    for c in d["parseSetCookie"].as_array().unwrap() {
        let hdrs: Vec<String> = serde_json::from_value(c["header"].clone()).unwrap();
        let exp: BTreeMap<String, String> = serde_json::from_value(c["expected"].clone()).unwrap();
        assert_eq!(media::parse_set_cookie(&hdrs), exp);
    }
    for c in d["mpd"].as_array().unwrap() {
        let p = media::parse_mpd(c["xml"].as_str().unwrap(), c["baseUrl"].as_str().unwrap()).unwrap();
        assert_eq!(p.is_live, c["isLive"].as_bool().unwrap());
        assert_eq!(p.duration_seconds, c["durationSeconds"].as_f64());
        assert_eq!(p.video.len(), c["videoCount"].as_u64().unwrap() as usize);
        assert_eq!(p.audio.len(), c["audioCount"].as_u64().unwrap() as usize);
        assert_eq!(p.subtitles.len(), c["subtitleCount"].as_u64().unwrap() as usize);
        assert_eq!(p.subtitles[0].url.as_deref(), c["firstSubtitleUrl"].as_str());
    }
    for c in d["subtitles"].as_array().unwrap() {
        let srt = c["srt"].as_str().unwrap();
        let cues = media::parse_subtitles(srt);
        assert_eq!(cues.len(), c["cueCount"].as_u64().unwrap() as usize);
        assert_eq!(cues[0].start_ms, c["firstStartMs"].as_u64().unwrap());
        assert_eq!(cues[0].end_ms, c["firstEndMs"].as_u64().unwrap());
        let vtt = media::srt_to_vtt(srt);
        assert!(vtt.starts_with("WEBVTT"));
        assert!(vtt.contains(c["vttContains"].as_str().unwrap()));
    }
}

#[test]
fn conformance_compat() {
    let d = load_conformance("compat.json");
    for c in d["stremioManifest"].as_array().unwrap() {
        let got = adapt_stremio_manifest(c["baseUrl"].as_str().unwrap(), &c["input"]);
        assert_eq!(got.is_ok(), c["ok"].as_bool().unwrap());
        if let Some(dom) = c["expectedDomain"].as_str() {
            assert_eq!(got.unwrap(), dom);
        }
    }
    for c in d["stremioStreams"].as_array().unwrap() {
        let got = adapt_stremio_streams(&c["input"]).unwrap();
        assert_eq!(got.len(), c["expectedCount"].as_u64().unwrap() as usize);
        assert_eq!(got[0].format.as_deref(), c["firstFormat"].as_str());
    }
    for c in d["vegaStreams"].as_array().unwrap() {
        let got = adapt_vega_streams(&c["input"]).unwrap();
        assert_eq!(got.len(), c["expectedCount"].as_u64().unwrap() as usize);
        assert_eq!(got[0].format.as_deref(), c["firstFormat"].as_str());
    }
    for c in d["nuvioStreams"].as_array().unwrap() {
        let got = adapt_nuvio_streams(&c["input"]).unwrap();
        assert_eq!(got.len(), c["expectedCount"].as_u64().unwrap() as usize);
        assert_eq!(got[0].quality.as_deref(), c["firstQuality"].as_str());
    }
}

fn load_asset_plugin(dir_name: &str) -> PluginPackage {
    let base: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/src/main/assets/plugins")
        .join(dir_name);
    let m_raw: Value = serde_json::from_str(&fs::read_to_string(base.join("manifest.json")).unwrap()).unwrap();
    let manifest = validate_manifest_value(&m_raw).expect("valid plugin manifest");
    let mut files = HashMap::new();
    for entry in fs::read_dir(&base).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("js") {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            files.insert(name, fs::read_to_string(&p).unwrap());
        }
    }
    PluginPackage { manifest, files }
}

#[test]
fn quickjs_runs_demo_plugins_and_dedups() {
    let cinema = load_asset_plugin("demo-cinema");
    let docs = load_asset_plugin("demo-docs");

    let cinema_caps = discover_plugin_capabilities(&cinema).unwrap();
    assert!(cinema_caps.contains(&"sources".to_string()));
    assert!(cinema_caps.contains(&"search".to_string()));
    assert!(cinema_caps.contains(&"home".to_string()));
    assert!(cinema_caps.contains(&"getDetails".to_string()));
    assert!(cinema_caps.contains(&"getEpisodes".to_string()));
    assert!(cinema_caps.contains(&"test".to_string()));

    let c_out = execute_plugin(&cinema, "sources", &[], HashMap::new(), None, None);
    assert!(c_out.success, "cinema failed: {:?}", c_out.error);
    assert_eq!(c_out.trace.html_parses, 1);
    assert_eq!(c_out.trace.html_selects, 1);
    assert_eq!(c_out.trace.html_extracts, 5);
    let c_items = c_out.normalized.expect("normalized sources");
    assert_eq!(c_items.len(), 6);

    let d_out = execute_plugin(&docs, "sources", &[], HashMap::new(), None, None);
    assert!(d_out.success, "docs failed: {:?}", d_out.error);
    let d_items = d_out.normalized.expect("normalized docs");
    assert_eq!(d_items.len(), 3);

    let mut combined = c_items;
    combined.extend(d_items);
    let (ranked, removed) = deduplicate_and_rank(combined);
    assert_eq!(removed, 1, "shared-feature.m3u8 should dedup");
    assert_eq!(ranked.len(), 8);
    assert_eq!(ranked[0].quality.as_deref(), Some("4K"));

    // Verify search & store override affect QuickJS runtime immediately
    let mut store = HashMap::new();
    store.insert("mirrorHost".to_string(), json!("mirror.demo-cinema.net"));
    store.insert("maxResults".to_string(), json!(2));
    store.insert("includeLive".to_string(), json!(false));
    let s_out = execute_plugin(&cinema, "search", &[json!({ "query": "Horizon" })], store, None, None);
    assert!(s_out.success, "search failed: {:?}", s_out.error);
    let s_items = s_out.normalized.unwrap();
    assert_eq!(s_items.len(), 1);
    assert!(s_items[0].url.starts_with("https://mirror.demo-cinema.net/"));
}
