use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const STORE_MAX_KEYS: usize = 256;
pub const STORE_MAX_KEY_LEN: usize = 64;
pub const STORE_MAX_VALUE_BYTES: usize = 4096;
pub const STORE_MAX_TOTAL_BYTES: usize = 65_536;
pub const STORE_MAX_DEPTH: usize = 8;

const FORBIDDEN_KEYS: &[&str] = &["__proto__", "constructor", "prototype"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError {
    pub code: &'static str,
    pub message: String,
}

impl StoreError {
    pub fn invalid_key(msg: impl Into<String>) -> Self {
        Self {
            code: "STORE_INVALID_KEY",
            message: msg.into(),
        }
    }

    pub fn invalid_value(msg: impl Into<String>) -> Self {
        Self {
            code: "STORE_INVALID_VALUE",
            message: msg.into(),
        }
    }

    pub fn quota(msg: impl Into<String>) -> Self {
        Self {
            code: "STORE_QUOTA_EXCEEDED",
            message: msg.into(),
        }
    }
}

pub fn is_valid_store_key(key: &str) -> bool {
    if key.is_empty() || key.len() > STORE_MAX_KEY_LEN {
        return false;
    }
    if FORBIDDEN_KEYS.contains(&key) {
        return false;
    }
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn validate_value_depth(value: &Value, depth: usize) -> Result<(), StoreError> {
    if depth > STORE_MAX_DEPTH {
        return Err(StoreError::invalid_value(format!(
            "Value nesting exceeds max depth {STORE_MAX_DEPTH}"
        )));
    }
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(()),
        Value::Number(n) => {
            if n.as_f64().is_some_and(f64::is_finite) {
                Ok(())
            } else {
                Err(StoreError::invalid_value("Non-finite number not allowed"))
            }
        }
        Value::Array(arr) => {
            for item in arr {
                validate_value_depth(item, depth + 1)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            for (k, v) in map {
                if FORBIDDEN_KEYS.contains(&k.as_str()) {
                    return Err(StoreError::invalid_value(format!(
                        "Forbidden key '{k}' inside value"
                    )));
                }
                validate_value_depth(v, depth + 1)?;
            }
            Ok(())
        }
    }
}

pub fn sanitize_store_value(value: &Value) -> Result<usize, StoreError> {
    validate_value_depth(value, 0)?;
    let encoded = serde_json::to_string(value)
        .map_err(|e| StoreError::invalid_value(format!("JSON encode failed: {e}")))?;
    let bytes = encoded.len();
    if bytes > STORE_MAX_VALUE_BYTES {
        return Err(StoreError::invalid_value(format!(
            "Value size {bytes} exceeds {STORE_MAX_VALUE_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

/// Validates a raw JSON string value without letting `serde_json` silently discard duplicate keys
/// like `{"__proto__": ...}`.
pub fn sanitize_store_value_json(raw_json: &str) -> Result<Value, StoreError> {
    let val: Value = serde_json::from_str(raw_json)
        .map_err(|e| StoreError::invalid_value(format!("Invalid JSON: {e}")))?;
    sanitize_store_value(&val)?;
    Ok(val)
}

#[derive(Debug, Clone, Default)]
pub struct PluginStore {
    defaults: HashMap<String, Value>,
    values: HashMap<String, Value>,
    dirty: bool,
}

impl PluginStore {
    pub fn new(defaults: HashMap<String, Value>, persisted: HashMap<String, Value>) -> Self {
        Self {
            defaults,
            values: persisted,
            dirty: false,
        }
    }

    pub fn get(&self, key: &str, fallback: Option<Value>) -> Value {
        if let Some(v) = self.values.get(key) {
            return v.clone();
        }
        if let Some(v) = self.defaults.get(key) {
            return v.clone();
        }
        fallback.unwrap_or(Value::Null)
    }

    pub fn set(&mut self, key: &str, value: Value) -> Result<(), StoreError> {
        if !is_valid_store_key(key) {
            return Err(StoreError::invalid_key(format!("Invalid store key '{key}'")));
        }
        sanitize_store_value(&value)?;
        let is_new = !self.values.contains_key(key);
        if is_new && self.values.len() >= STORE_MAX_KEYS {
            return Err(StoreError::quota(format!(
                "Store key count exceeds {STORE_MAX_KEYS}"
            )));
        }
        let mut candidate = self.values.clone();
        candidate.insert(key.to_string(), value.clone());
        let total = serde_json::to_string(&candidate)
            .map_err(|e| StoreError::invalid_value(e.to_string()))?
            .len();
        if total > STORE_MAX_TOTAL_BYTES {
            return Err(StoreError::quota(format!(
                "Store total size {total} exceeds {STORE_MAX_TOTAL_BYTES} bytes"
            )));
        }
        self.values.insert(key.to_string(), value);
        self.dirty = true;
        Ok(())
    }

    pub fn delete(&mut self, key: &str) -> bool {
        let removed = self.values.remove(key).is_some();
        if removed {
            self.dirty = true;
        }
        removed
    }

    pub fn snapshot(&self) -> &HashMap<String, Value> {
        &self.values
    }

    pub fn merged(&self) -> HashMap<String, Value> {
        let mut out = self.defaults.clone();
        for (k, v) in &self.values {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }
}

pub fn load_store_file(dir: &Path, plugin_id: &str) -> HashMap<String, Value> {
    let file = dir.join(format!("{}.json", safe_file_stem(plugin_id)));
    let Ok(raw) = fs::read_to_string(file) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_store_file_atomic(
    dir: &Path,
    plugin_id: &str,
    values: &HashMap<String, Value>,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("mkdir failed: {e}"))?;
    let stem = safe_file_stem(plugin_id);
    let target = dir.join(format!("{stem}.json"));
    let tmp = dir.join(format!("{stem}.json.tmp"));
    let payload = serde_json::to_string_pretty(values).map_err(|e| e.to_string())?;
    fs::write(&tmp, payload).map_err(|e| format!("write tmp failed: {e}"))?;
    fs::rename(&tmp, &target).map_err(|e| format!("atomic rename failed: {e}"))?;
    Ok(())
}

fn safe_file_stem(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
