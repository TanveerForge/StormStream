use crate::manifest::{
    check_setting_bounds, resolve_visible_settings, validate_manifest_value, PluginManifest,
};
use crate::media;
use crate::policy;
use crate::registry::{
    validate_registry_collection, validate_registry_feed, REGISTRY_COLLECTION_FORMAT,
    REGISTRY_FEED_FORMAT,
};
use crate::results::{deduplicate_and_rank, normalize_source_results, SourceResult};
use crate::sandbox::{
    discover_plugin_capabilities, execute_plugin, HttpBridgeRequest, HttpBridgeResponse,
    HttpFetcher, PluginPackage,
};
use crate::store::{is_valid_store_key, sanitize_store_value};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::jstring;
use jni::JNIEnv;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

fn get_str(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
    env.get_string(s)
        .map(|j| j.into())
        .unwrap_or_default()
}

fn out_str(env: &mut JNIEnv<'_>, s: impl AsRef<str>) -> jstring {
    env.new_string(s.as_ref())
        .expect("JNI new_string failed")
        .into_raw()
}

fn err_json(msg: impl Into<String>) -> String {
    json!({ "ok": false, "error": msg.into() }).to_string()
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_engineInfo(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let payload = json!({
        "name": crate::CORE_NAME,
        "version": crate::CORE_VERSION,
        "apiVersion": crate::manifest::ENGINE_API_VERSION,
        "engine": "rquickjs + scraper + rust-crypto",
    })
    .to_string();
    out_str(&mut env, payload)
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_validateManifest(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    manifest_json: JString<'_>,
) -> jstring {
    let raw = get_str(&mut env, &manifest_json);
    let resp = match serde_json::from_str::<Value>(&raw) {
        Ok(v) => match validate_manifest_value(&v) {
            Ok(m) => json!({ "ok": true, "manifest": m }),
            Err(errors) => json!({ "ok": false, "errors": errors }),
        },
        Err(e) => json!({ "ok": false, "errors": [format!("Invalid JSON: {e}")] }),
    };
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_inspectCapabilities(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    package_json: JString<'_>,
) -> jstring {
    let raw = get_str(&mut env, &package_json);
    let resp = (|| -> Result<Value, String> {
        let pkg = parse_package(&raw)?;
        let caps = discover_plugin_capabilities(&pkg)?;
        Ok(json!({ "ok": true, "capabilities": caps }))
    })()
    .unwrap_or_else(|e| json!({ "ok": false, "error": e }));
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_validateRegistry(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    payload_json: JString<'_>,
) -> jstring {
    let raw = get_str(&mut env, &payload_json);
    let resp = match serde_json::from_str::<Value>(&raw) {
        Ok(v) => {
            let fmt = v.get("format").and_then(|f| f.as_str()).unwrap_or("");
            if fmt == REGISTRY_COLLECTION_FORMAT {
                match validate_registry_collection(&v) {
                    Ok(c) => json!({ "ok": true, "kind": "collection", "data": c }),
                    Err(errors) => json!({ "ok": false, "errors": errors }),
                }
            } else if fmt == REGISTRY_FEED_FORMAT {
                match validate_registry_feed(&v) {
                    Ok(f) => json!({ "ok": true, "kind": "feed", "data": f }),
                    Err(errors) => json!({ "ok": false, "errors": errors }),
                }
            } else {
                json!({ "ok": false, "errors": [format!("Unknown format '{fmt}'")] })
            }
        }
        Err(e) => json!({ "ok": false, "errors": [format!("Invalid JSON: {e}")] }),
    };
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_validateSettingsUpdate(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    manifest_json: JString<'_>,
    incoming_json: JString<'_>,
    current_json: JString<'_>,
) -> jstring {
    let m_raw = get_str(&mut env, &manifest_json);
    let i_raw = get_str(&mut env, &incoming_json);
    let c_raw = get_str(&mut env, &current_json);

    let resp = (|| -> Result<Value, String> {
        let m_val: Value = serde_json::from_str(&m_raw).map_err(|e| e.to_string())?;
        let manifest: PluginManifest =
            validate_manifest_value(&m_val).map_err(|e| e.join("; "))?;
        let incoming: HashMap<String, Value> =
            serde_json::from_str(&i_raw).map_err(|e| e.to_string())?;
        let mut next: HashMap<String, Value> =
            serde_json::from_str(&c_raw).unwrap_or_default();
        let mut errors = Vec::new();

        for (k, v) in incoming {
            if !is_valid_store_key(&k) {
                errors.push(format!("Invalid key '{k}'"));
                continue;
            }
            let Some(spec) = manifest.settings.iter().find(|s| s.key == k) else {
                errors.push(format!("Unknown setting '{k}'"));
                continue;
            };
            if let Err(e) = sanitize_store_value(&v) {
                errors.push(format!("{k}: {}", e.message));
                continue;
            }
            match spec.setting_type.as_str() {
                "boolean" if !v.is_boolean() => {
                    errors.push(format!("Setting '{k}' must be a boolean"));
                    continue;
                }
                "number" if !v.as_f64().is_some_and(f64::is_finite) => {
                    errors.push(format!("Setting '{k}' must be a finite number"));
                    continue;
                }
                "string" if !v.is_string() => {
                    errors.push(format!("Setting '{k}' must be a string"));
                    continue;
                }
                "select" => {
                    let ok = v
                        .as_str()
                        .is_some_and(|s| spec.options.as_deref().unwrap_or(&[]).iter().any(|o| o == s));
                    if !ok {
                        errors.push(format!("Setting '{k}' value not in options"));
                        continue;
                    }
                }
                "mirror" => {
                    let ok = v.as_str().is_some_and(|s| manifest.mirrors.iter().any(|m| m == s));
                    if !ok {
                        errors.push(format!("Setting '{k}' must be a declared mirror"));
                        continue;
                    }
                }
                _ => {}
            }
            if let Some(b_err) = check_setting_bounds(spec, &v) {
                errors.push(b_err);
                continue;
            }
            next.insert(k, v);
        }

        if !errors.is_empty() {
            return Ok(json!({ "ok": false, "errors": errors }));
        }
        let visible: Vec<&str> = resolve_visible_settings(&manifest.settings, &next)
            .into_iter()
            .map(|s| s.key.as_str())
            .collect();
        Ok(json!({ "ok": true, "values": next, "visibleKeys": visible }))
    })()
    .unwrap_or_else(|e| json!({ "ok": false, "errors": [e] }));

    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_checkRequestTarget(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    url: JString<'_>,
    domains_json: JString<'_>,
) -> jstring {
    let raw_url = get_str(&mut env, &url);
    let raw_domains = get_str(&mut env, &domains_json);
    let domains: Vec<String> = serde_json::from_str(&raw_domains).unwrap_or_default();
    let dec = policy::check_request_target(&raw_url, &domains);
    let resp = json!({
        "allowed": dec.allowed,
        "code": dec.code,
        "reason": dec.reason,
    });
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_checkAddress(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    ip: JString<'_>,
) -> jstring {
    let raw_ip = get_str(&mut env, &ip);
    let class = policy::classify_address(&raw_ip).map(|c| c.as_str());
    let allowed = policy::is_address_allowed(&raw_ip);
    out_str(&mut env, json!({ "class": class, "allowed": allowed }).to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_parseM3u8(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    playlist: JString<'_>,
    base_url: JString<'_>,
) -> jstring {
    let p = get_str(&mut env, &playlist);
    let b = get_str(&mut env, &base_url);
    let parsed = media::parse_m3u8(&p, &b);
    out_str(
        &mut env,
        serde_json::to_string(&parsed).unwrap_or_else(|_| "{}".into()),
    )
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_parseMpd(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    xml: JString<'_>,
    base_url: JString<'_>,
) -> jstring {
    let x = get_str(&mut env, &xml);
    let b = get_str(&mut env, &base_url);
    let resp = match media::parse_mpd(&x, &b) {
        Ok(p) => json!({ "ok": true, "data": p }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_srtToVtt(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    srt: JString<'_>,
) -> jstring {
    let s = get_str(&mut env, &srt);
    out_str(&mut env, media::srt_to_vtt(&s))
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_normalizeAndRank(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    batches_json: JString<'_>,
) -> jstring {
    let raw = get_str(&mut env, &batches_json);
    let resp = (|| -> Result<Value, String> {
        let batches: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let mut all: Vec<SourceResult> = Vec::new();
        let mut errors = Vec::new();
        for batch in batches {
            match normalize_source_results(&batch) {
                Ok(items) => all.extend(items),
                Err(e) => errors.push(format!("{}: {}", e.code, e.message)),
            }
        }
        let (ranked, duplicates_removed) = deduplicate_and_rank(all);
        Ok(json!({
            "ok": true,
            "results": ranked,
            "duplicatesRemoved": duplicates_removed,
            "errors": errors,
        }))
    })()
    .unwrap_or_else(|e| json!({ "ok": false, "error": e }));
    out_str(&mut env, resp.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_stormstream_core_StormStreamNative_runPlugin(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    package_json: JString<'_>,
    capability: JString<'_>,
    args_json: JString<'_>,
    store_json: JString<'_>,
    http_bridge: JObject<'_>,
) -> jstring {
    let p_raw = get_str(&mut env, &package_json);
    let cap = get_str(&mut env, &capability);
    let a_raw = get_str(&mut env, &args_json);
    let s_raw = get_str(&mut env, &store_json);

    let pkg = match parse_package(&p_raw) {
        Ok(p) => p,
        Err(e) => return out_str(&mut env, err_json(e)),
    };
    let args: Vec<Value> = serde_json::from_str(&a_raw).unwrap_or_default();
    let store: HashMap<String, Value> = serde_json::from_str(&s_raw).unwrap_or_default();

    let fetcher: Option<HttpFetcher> = if http_bridge.is_null() {
        None
    } else {
        match (env.get_java_vm(), env.new_global_ref(http_bridge)) {
            (Ok(jvm), Ok(bridge_ref)) => Some(Arc::new(move |req: &HttpBridgeRequest| {
                let mut attached = jvm
                    .attach_current_thread()
                    .map_err(|e| format!("JVM attach failed: {e}"))?;
                let req_str = serde_json::to_string(req).map_err(|e| e.to_string())?;
                let j_req = attached
                    .new_string(req_str)
                    .map_err(|e| format!("JNI string failed: {e}"))?;
                let call = attached
                    .call_method(
                        &bridge_ref,
                        "execute",
                        "(Ljava/lang/String;)Ljava/lang/String;",
                        &[JValue::Object(&j_req)],
                    )
                    .map_err(|e| format!("HttpBridge call failed: {e}"))?;
                let j_resp = JString::from(call.l().map_err(|e| e.to_string())?);
                let resp_str: String = attached
                    .get_string(&j_resp)
                    .map_err(|e| e.to_string())?
                    .into();
                let parsed: Value =
                    serde_json::from_str(&resp_str).map_err(|e| format!("Bad HTTP response JSON: {e}"))?;
                if parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    let data = parsed.get("value").cloned().unwrap_or(Value::Null);
                    serde_json::from_value::<HttpBridgeResponse>(data)
                        .map_err(|e| format!("Invalid HttpBridgeResponse: {e}"))
                } else {
                    Err(parsed
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("HTTP error")
                        .to_string())
                }
            })),
            _ => None,
        }
    };

    let output = execute_plugin(&pkg, &cap, &args, store, fetcher, None);
    out_str(
        &mut env,
        serde_json::to_string(&output).unwrap_or_else(|e| err_json(e.to_string())),
    )
}

fn parse_package(raw: &str) -> Result<PluginPackage, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid package JSON: {e}"))?;
    let manifest_val = val
        .get("manifest")
        .ok_or_else(|| "Package missing 'manifest'".to_string())?;
    let manifest = validate_manifest_value(manifest_val).map_err(|e| e.join("; "))?;
    let files: HashMap<String, String> = val
        .get("files")
        .cloned()
        .ok_or_else(|| "Package missing 'files'".to_string())
        .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))?;
    Ok(PluginPackage { manifest, files })
}
