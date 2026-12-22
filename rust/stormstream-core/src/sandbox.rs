use crate::crypto;
use crate::html::HtmlSlab;
use crate::manifest::{settings_defaults, PluginManifest};
use crate::media;
use crate::policy;
use crate::results::{normalize_source_results, SourceResult};
use crate::store::PluginStore;
use crate::trace::ExecutionTrace;
use rquickjs::loader::{Loader, Resolver};
use rquickjs::{Context, Ctx, Function, Module, Runtime, Value as JsValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const DEFAULT_MEMORY_LIMIT_BYTES: usize = 32 * 1024 * 1024;
pub const DEFAULT_STACK_SIZE_BYTES: usize = 1024 * 1024;
pub const DEFAULT_DEADLINE_MS: u64 = 5_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpBridgeRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpBridgeResponse {
    pub status: u16,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

pub type HttpFetcher =
    Arc<dyn Fn(&HttpBridgeRequest) -> Result<HttpBridgeResponse, String> + Send + Sync>;

#[derive(Debug, Clone)]
pub struct PluginPackage {
    pub manifest: PluginManifest,
    /// Relative module path -> JS source code (e.g. "plugin.js", "sources.js", "search.js")
    pub files: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRunOutput {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized: Option<Vec<SourceResult>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub logs: Vec<String>,
    pub persisted_store: HashMap<String, Value>,
    pub store_dirty: bool,
    pub trace: ExecutionTrace,
}

#[derive(Clone)]
struct MemoryResolver {
    files: Arc<HashMap<String, String>>,
}

impl Resolver for MemoryResolver {
    fn resolve<'js>(&mut self, _ctx: &Ctx<'js>, base: &str, name: &str) -> rquickjs::Result<String> {
        let normalized = normalize_module_name(base, name);
        if self.files.contains_key(&normalized) {
            Ok(normalized)
        } else {
            Err(rquickjs::Error::new_resolving(base, name))
        }
    }
}

#[derive(Clone)]
struct MemoryLoader {
    files: Arc<HashMap<String, String>>,
}

impl Loader for MemoryLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        let src = self
            .files
            .get(name)
            .ok_or_else(|| rquickjs::Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, src.as_str())
    }
}

fn normalize_module_name(base: &str, rel: &str) -> String {
    let clean_rel = rel.trim();
    if !clean_rel.starts_with('.') {
        return clean_rel.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    if !parts.is_empty() {
        parts.pop(); // remove filename from base
    }
    for seg in clean_rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

struct HostState {
    slab: HtmlSlab,
    store: PluginStore,
    logs: Vec<String>,
    allowed_domains: Vec<String>,
    http_fetcher: Option<HttpFetcher>,
    http_requests: u64,
    http_bytes: u64,
    http_time_ms: f64,
    blocked_domains: u64,
}

fn js_to_json<'js>(ctx: &Ctx<'js>, val: &JsValue<'js>) -> Result<Value, String> {
    let s: rquickjs::String = ctx
        .json_stringify(val.clone())
        .map_err(|e| format!("JSON stringify error: {e}"))?
        .ok_or_else(|| "Value is not JSON-serializable".to_string())?;
    let rust_str = s.to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&rust_str).map_err(|e| format!("JSON parse error: {e}"))
}

fn json_to_js<'js>(ctx: &Ctx<'js>, val: &Value) -> rquickjs::Result<JsValue<'js>> {
    let s = serde_json::to_string(val).unwrap_or_else(|_| "null".into());
    ctx.json_parse(s)
}

fn build_context_shim_js(manifest_json: &str) -> String {
    format!(
        r#"
(function() {{
  const __manifest = {manifest_json};
  const __html = {{
    parse: (raw) => __hostHtmlParse(String(raw ?? "")),
    select: (doc, sel) => JSON.parse(__hostHtmlSelect(Number(doc), String(sel ?? ""))),
    selectOne: (doc, sel) => {{
      const h = __hostHtmlSelectOne(Number(doc), String(sel ?? ""));
      return h < 0 ? null : h;
    }},
    extract: (handle, fields) => JSON.parse(__hostHtmlExtract(Number(handle), fields ? JSON.stringify(fields) : "")),
    extractMany: (handles, fields) => JSON.parse(__hostHtmlExtractMany(JSON.stringify(handles || []), fields ? JSON.stringify(fields) : "")),
    text: (handle) => __hostHtmlText(Number(handle)),
    attr: (handle, name) => {{
      const v = __hostHtmlAttr(Number(handle), String(name ?? ""));
      return v === "__NULL__" ? null : v;
    }},
  }};
  const __store = {{
    get: (key, fallback) => {{
      const raw = __hostStoreGet(String(key ?? ""), fallback === undefined ? "" : JSON.stringify(fallback));
      return raw === "__UNDEF__" ? fallback : JSON.parse(raw);
    }},
    set: (key, val) => {{
      const err = __hostStoreSet(String(key ?? ""), JSON.stringify(val));
      if (err) throw new Error(err);
    }},
    delete: (key) => __hostStoreDelete(String(key ?? "")),
  }};
  const __json = {{
    parse: (text) => JSON.parse(String(text)),
    stringify: (val) => JSON.stringify(val),
  }};
  const __crypto = {{
    base64Encode: (s) => __hostBase64Encode(String(s ?? "")),
    base64Decode: (s) => {{
      const r = JSON.parse(__hostBase64Decode(String(s ?? "")));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    sha256: (s) => __hostSha256(String(s ?? "")),
    hmacSha256: (k, m) => {{
      const r = JSON.parse(__hostHmacSha256(String(k ?? ""), String(m ?? "")));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    pbkdf2Sha256: (pw, salt, iter, len) => {{
      const r = JSON.parse(__hostPbkdf2(String(pw ?? ""), String(salt ?? ""), Number(iter), Number(len)));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    aesCbcEncrypt: (k, iv, pt) => {{
      const r = JSON.parse(__hostAesCbcEnc(String(k), String(iv), String(pt)));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    aesCbcDecrypt: (k, iv, ct) => {{
      const r = JSON.parse(__hostAesCbcDec(String(k), String(iv), String(ct)));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    aesCtrEncrypt: (k, ctr, pt) => {{
      const r = JSON.parse(__hostAesCtrEnc(String(k), String(ctr), String(pt)));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    aesCtrDecrypt: (k, ctr, ct) => {{
      const r = JSON.parse(__hostAesCtrDec(String(k), String(ctr), String(ct)));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
  }};
  const __http = {{
    request: (opts) => {{
      const r = JSON.parse(__hostHttpRequest(JSON.stringify(opts || {{}})));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    get: (url, opts) => __http.request(Object.assign({{}}, opts || {{}}, {{ method: "GET", url }})),
    post: (url, body, opts) => __http.request(Object.assign({{}}, opts || {{}}, {{ method: "POST", url, body: body == null ? undefined : String(body) }})),
  }};
  const __sdk = {{
    parseM3u8: (text, baseUrl) => JSON.parse(__hostParseM3u8(String(text ?? ""), String(baseUrl ?? ""))),
    parseMpd: (xml, baseUrl) => {{
      const r = JSON.parse(__hostParseMpd(String(xml ?? ""), String(baseUrl ?? "")));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
    srtToVtt: (srt) => __hostSrtToVtt(String(srt ?? "")),
    resolveUrl: (ref, base) => {{
      const r = JSON.parse(__hostResolveUrl(String(ref ?? ""), String(base ?? "")));
      if (!r.ok) throw new Error(r.error);
      return r.value;
    }},
  }};
  globalThis.__stormContext = {{
    manifest: __manifest,
    log: (...args) => __hostLog(args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ")),
    html: __html,
    store: __store,
    json: __json,
    crypto: __crypto,
    http: __http,
    sdk: __sdk,
  }};
}})();
"#
    )
}

fn wrap_ok(val: Result<String, String>) -> String {
    match val {
        Ok(v) => serde_json::json!({ "ok": true, "value": v }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
    }
}

fn wrap_ok_json(val: Result<Value, String>) -> String {
    match val {
        Ok(v) => serde_json::json!({ "ok": true, "value": v }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
    }
}

pub fn execute_plugin(
    pkg: &PluginPackage,
    capability: &str,
    args: &[Value],
    persisted_store: HashMap<String, Value>,
    http_fetcher: Option<HttpFetcher>,
    deadline_ms: Option<u64>,
) -> PluginRunOutput {
    let started = Instant::now();
    let defaults = settings_defaults(&pkg.manifest);
    let host_state = Arc::new(Mutex::new(HostState {
        slab: HtmlSlab::new(),
        store: PluginStore::new(defaults, persisted_store),
        logs: Vec::new(),
        allowed_domains: pkg.manifest.effective_domains(),
        http_fetcher,
        http_requests: 0,
        http_bytes: 0,
        http_time_ms: 0.0,
        blocked_domains: 0,
    }));

    let fail = |msg: String| -> PluginRunOutput {
        let mut st = host_state.lock().unwrap();
        let trace = ExecutionTrace {
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            http_requests: st.http_requests,
            http_bytes: st.http_bytes,
            http_time_ms: st.http_time_ms,
            blocked_domains: st.blocked_domains,
            html_parses: st.slab.parses,
            html_selects: st.slab.selects,
            html_extracts: st.slab.extracts,
            bytecode_cache_hit: false,
        };
        st.slab.clear();
        PluginRunOutput {
            success: false,
            value: None,
            normalized: None,
            error: Some(msg),
            logs: st.logs.clone(),
            persisted_store: st.store.snapshot().clone(),
            store_dirty: st.store.is_dirty(),
            trace,
        }
    };

    let rt = match Runtime::new() {
        Ok(r) => r,
        Err(e) => return fail(format!("QuickJS runtime init failed: {e}")),
    };
    rt.set_memory_limit(DEFAULT_MEMORY_LIMIT_BYTES);
    rt.set_max_stack_size(DEFAULT_STACK_SIZE_BYTES);

    let budget_ms = deadline_ms.unwrap_or(DEFAULT_DEADLINE_MS);
    let deadline_start = Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || {
        deadline_start.elapsed().as_millis() as u64 > budget_ms
    })));

    let files_arc = Arc::new(pkg.files.clone());
    rt.set_loader(
        MemoryResolver {
            files: Arc::clone(&files_arc),
        },
        MemoryLoader {
            files: Arc::clone(&files_arc),
        },
    );

    let ctx = match Context::full(&rt) {
        Ok(c) => c,
        Err(e) => return fail(format!("QuickJS context init failed: {e}")),
    };

    let entry_key = pkg.manifest.entry.trim_start_matches("./").to_string();
    let Some(entry_src) = pkg.files.get(&entry_key) else {
        return fail(format!("Plugin entry '{}' not found in package", pkg.manifest.entry));
    };

    let run_result: Result<Value, String> = ctx.with(|ctx| {
        let g = ctx.globals();

        // Register host functions
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostLog",
                Function::new(ctx.clone(), move |msg: String| {
                    st.lock().unwrap().logs.push(msg);
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlParse",
                Function::new(ctx.clone(), move |raw: String| -> u32 {
                    st.lock().unwrap().slab.parse(&raw)
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlSelect",
                Function::new(ctx.clone(), move |doc: u32, sel: String| -> String {
                    let res = st.lock().unwrap().slab.select(doc, &sel).unwrap_or_default();
                    serde_json::to_string(&res).unwrap_or_else(|_| "[]".into())
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlSelectOne",
                Function::new(ctx.clone(), move |doc: u32, sel: String| -> i64 {
                    st.lock()
                        .unwrap()
                        .slab
                        .select_one(doc, &sel)
                        .ok()
                        .flatten()
                        .map(|h| h as i64)
                        .unwrap_or(-1)
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlExtract",
                Function::new(ctx.clone(), move |handle: u32, fields_json: String| -> String {
                    let fields: Option<Vec<String>> = if fields_json.is_empty() {
                        None
                    } else {
                        serde_json::from_str(&fields_json).ok()
                    };
                    let info = st
                        .lock()
                        .unwrap()
                        .slab
                        .extract(handle, fields.as_deref())
                        .ok();
                    serde_json::to_string(&info).unwrap_or_else(|_| "null".into())
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlExtractMany",
                Function::new(ctx.clone(), move |handles_json: String, fields_json: String| -> String {
                    let handles: Vec<u32> = serde_json::from_str(&handles_json).unwrap_or_default();
                    let fields: Option<Vec<String>> = if fields_json.is_empty() {
                        None
                    } else {
                        serde_json::from_str(&fields_json).ok()
                    };
                    let infos = st
                        .lock()
                        .unwrap()
                        .slab
                        .extract_many(&handles, fields.as_deref())
                        .unwrap_or_default();
                    serde_json::to_string(&infos).unwrap_or_else(|_| "[]".into())
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlText",
                Function::new(ctx.clone(), move |handle: u32| -> String {
                    st.lock().unwrap().slab.text(handle).unwrap_or_default()
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHtmlAttr",
                Function::new(ctx.clone(), move |handle: u32, name: String| -> String {
                    st.lock()
                        .unwrap()
                        .slab
                        .attr(handle, &name)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "__NULL__".into())
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        // Store bindings
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostStoreGet",
                Function::new(ctx.clone(), move |key: String, fallback_json: String| -> String {
                    let fallback = if fallback_json.is_empty() {
                        None
                    } else {
                        serde_json::from_str::<Value>(&fallback_json).ok()
                    };
                    let guard = st.lock().unwrap();
                    let val = guard.store.get(&key, fallback);
                    if val.is_null() && !guard.store.merged().contains_key(&key) && fallback_json.is_empty() {
                        "__UNDEF__".into()
                    } else {
                        serde_json::to_string(&val).unwrap_or_else(|_| "null".into())
                    }
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostStoreSet",
                Function::new(ctx.clone(), move |key: String, value_json: String| -> String {
                    let val = match serde_json::from_str::<Value>(&value_json) {
                        Ok(v) => v,
                        Err(e) => return format!("Invalid value JSON: {e}"),
                    };
                    match st.lock().unwrap().store.set(&key, val) {
                        Ok(()) => String::new(),
                        Err(e) => format!("{}: {}", e.code, e.message),
                    }
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostStoreDelete",
                Function::new(ctx.clone(), move |key: String| -> bool {
                    st.lock().unwrap().store.delete(&key)
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        // Crypto bindings
        g.set(
            "__hostBase64Encode",
            Function::new(ctx.clone(), |s: String| crypto::base64_encode(&s))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostBase64Decode",
            Function::new(ctx.clone(), |s: String| wrap_ok(crypto::base64_decode(&s)))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostSha256",
            Function::new(ctx.clone(), |s: String| crypto::sha256_hex(&s))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostHmacSha256",
            Function::new(ctx.clone(), |k: String, m: String| {
                wrap_ok(crypto::hmac_sha256_hex(&k, &m))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostPbkdf2",
            Function::new(ctx.clone(), |pw: String, salt: String, iter: u32, len: usize| {
                wrap_ok(crypto::pbkdf2_sha256_hex(&pw, &salt, iter, len))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostAesCbcEnc",
            Function::new(ctx.clone(), |k: String, iv: String, pt: String| {
                wrap_ok(crypto::aes_cbc_encrypt_hex(&k, &iv, &pt))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostAesCbcDec",
            Function::new(ctx.clone(), |k: String, iv: String, ct: String| {
                wrap_ok(crypto::aes_cbc_decrypt_utf8(&k, &iv, &ct))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostAesCtrEnc",
            Function::new(ctx.clone(), |k: String, ctr: String, pt: String| {
                wrap_ok(crypto::aes_ctr_encrypt_hex(&k, &ctr, &pt))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostAesCtrDec",
            Function::new(ctx.clone(), |k: String, ctr: String, ct: String| {
                wrap_ok(crypto::aes_ctr_decrypt_utf8(&k, &ctr, &ct))
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

        // Media / SDK bindings
        g.set(
            "__hostParseM3u8",
            Function::new(ctx.clone(), |text: String, base: String| {
                serde_json::to_string(&media::parse_m3u8(&text, &base)).unwrap_or_else(|_| "{}".into())
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostParseMpd",
            Function::new(ctx.clone(), |xml: String, base: String| {
                wrap_ok_json(
                    media::parse_mpd(&xml, &base)
                        .and_then(|p| serde_json::to_value(p).map_err(|e| e.to_string())),
                )
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostSrtToVtt",
            Function::new(ctx.clone(), |srt: String| media::srt_to_vtt(&srt))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        g.set(
            "__hostResolveUrl",
            Function::new(ctx.clone(), |r: String, b: String| wrap_ok(media::resolve_url(&r, &b)))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

        // Policy-enforced HTTP bridge
        {
            let st = Arc::clone(&host_state);
            g.set(
                "__hostHttpRequest",
                Function::new(ctx.clone(), move |req_json: String| -> String {
                    let req: HttpBridgeRequest = match serde_json::from_str(&req_json) {
                        Ok(r) => r,
                        Err(e) => return wrap_ok_json(Err(format!("Invalid HTTP request: {e}"))),
                    };
                    let (allowed, fetcher) = {
                        let guard = st.lock().unwrap();
                        (guard.allowed_domains.clone(), guard.http_fetcher.clone())
                    };
                    let decision = policy::check_request_target(&req.url, &allowed);
                    if !decision.allowed {
                        st.lock().unwrap().blocked_domains += 1;
                        return wrap_ok_json(Err(format!(
                            "{}: {}",
                            decision.code.unwrap_or("HTTP_BLOCKED"),
                            decision.reason.unwrap_or_default()
                        )));
                    }
                    let Some(fetch_fn) = fetcher else {
                        return wrap_ok_json(Err("HTTP transport unavailable in offline mode".into()));
                    };
                    let t0 = Instant::now();
                    let resp = fetch_fn(&req);
                    let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
                    let mut guard = st.lock().unwrap();
                    guard.http_requests += 1;
                    guard.http_time_ms += elapsed;
                    match resp {
                        Ok(r) => {
                            guard.http_bytes += r.body.len() as u64;
                            wrap_ok_json(serde_json::to_value(r).map_err(|e| e.to_string()))
                        }
                        Err(e) => wrap_ok_json(Err(e)),
                    }
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }

        // Install JS context object
        let manifest_json = serde_json::to_string(&pkg.manifest).map_err(|e| e.to_string())?;
        let shim = build_context_shim_js(&manifest_json);
        ctx.eval::<(), _>(shim).map_err(|e| format!("Shim eval failed: {e}"))?;

        // Load ES module & resolve exported `plugin` object
        let module = Module::declare(ctx.clone(), entry_key.as_str(), entry_src.as_str())
            .map_err(|e| format!("Module compile error: {e}"))?;
        let (module, promise) = module.eval().map_err(|e| format!("Module eval error: {e}"))?;
        let _ = promise.finish::<()>().map_err(|e| format!("Module init error: {e}"))?;

        let plugin_obj: rquickjs::Object = module
            .get("plugin")
            .map_err(|_| "Plugin module must export `export const plugin = { ... }`".to_string())?;
        let cap_fn: Function = plugin_obj
            .get(capability)
            .map_err(|_| format!("Capability '{capability}' is not exported on plugin"))?;

        let mut js_args: Vec<JsValue<'_>> = Vec::with_capacity(args.len() + 1);
        for a in args {
            js_args.push(json_to_js(&ctx, a).map_err(|e| e.to_string())?);
        }
        let ctx_obj: JsValue<'_> = g.get("__stormContext").map_err(|e| e.to_string())?;
        js_args.push(ctx_obj);

        let mut call_args = rquickjs::function::Args::new(ctx.clone(), js_args.len());
        for a in js_args {
            call_args.push_arg(a).map_err(|e| e.to_string())?;
        }
        let ret: JsValue<'_> = cap_fn.call_arg(call_args).map_err(|e| format!("Plugin error: {e}"))?;

        // Handle Promise return synchronously inside QuickJS job queue
        let resolved: JsValue<'_> = if ret.is_promise() {
            let p = ret.into_promise().ok_or_else(|| "Invalid promise".to_string())?;
            p.finish::<JsValue<'_>>().map_err(|e| format!("Plugin promise rejected: {e}"))?
        } else {
            ret
        };

        js_to_json(&ctx, &resolved)
    });

    let mut st = host_state.lock().unwrap();
    let trace = ExecutionTrace {
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        http_requests: st.http_requests,
        http_bytes: st.http_bytes,
        http_time_ms: st.http_time_ms,
        blocked_domains: st.blocked_domains,
        html_parses: st.slab.parses,
        html_selects: st.slab.selects,
        html_extracts: st.slab.extracts,
        bytecode_cache_hit: false,
    };
    st.slab.clear();

    match run_result {
        Ok(val) => {
            let normalized = if val.is_array() {
                normalize_source_results(&val).ok()
            } else {
                None
            };
            PluginRunOutput {
                success: true,
                value: Some(val),
                normalized,
                error: None,
                logs: st.logs.clone(),
                persisted_store: st.store.snapshot().clone(),
                store_dirty: st.store.is_dirty(),
                trace,
            }
        }
        Err(err) => PluginRunOutput {
            success: false,
            value: None,
            normalized: None,
            error: Some(err),
            logs: st.logs.clone(),
            persisted_store: st.store.snapshot().clone(),
            store_dirty: st.store.is_dirty(),
            trace,
        },
    }
}

pub fn discover_plugin_capabilities(pkg: &PluginPackage) -> Result<Vec<String>, String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(DEFAULT_MEMORY_LIMIT_BYTES);
    let files_arc = Arc::new(pkg.files.clone());
    rt.set_loader(
        MemoryResolver {
            files: Arc::clone(&files_arc),
        },
        MemoryLoader {
            files: Arc::clone(&files_arc),
        },
    );
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    let entry_key = pkg.manifest.entry.trim_start_matches("./").to_string();
    let src = pkg
        .files
        .get(&entry_key)
        .ok_or_else(|| format!("Entry '{}' missing", pkg.manifest.entry))?;

    ctx.with(|ctx| {
        let module = Module::declare(ctx.clone(), entry_key.as_str(), src.as_str())
            .map_err(|e| e.to_string())?;
        let (module, promise) = module.eval().map_err(|e| e.to_string())?;
        let _ = promise.finish::<()>().map_err(|e| e.to_string())?;
        let obj: rquickjs::Object = module
            .get("plugin")
            .map_err(|_| "Missing `export const plugin`".to_string())?;
        let mut caps = Vec::new();
        for key in obj.keys::<String>() {
            let k = key.map_err(|e| e.to_string())?;
            let v: JsValue = obj.get(k.as_str()).map_err(|e| e.to_string())?;
            if v.is_function() {
                caps.push(k);
            }
        }
        caps.sort();
        Ok(caps)
    })
}
