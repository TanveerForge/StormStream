use crate::policy::normalize_domain_pattern;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const ENGINE_API_VERSION: u32 = 2;

const ALLOWED_TOP_KEYS: &[&str] = &[
    "id",
    "name",
    "version",
    "author",
    "description",
    "entry",
    "apiVersion",
    "domains",
    "mirrors",
    "providers",
    "settings",
    "icon",
    "homepage",
    "license",
    "language",
    "tags",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleWhen {
    pub key: String,
    pub equals: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSetting {
    pub key: String,
    #[serde(rename = "type")]
    pub setting_type: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub visible_when: Option<VisibleWhen>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginProvider {
    pub id: String,
    pub name: String,
    pub base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub entry: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub providers: Vec<PluginProvider>,
    #[serde(default)]
    pub settings: Vec<PluginSetting>,
}

fn default_api_version() -> u32 {
    1
}

impl PluginManifest {
    pub fn effective_domains(&self) -> Vec<String> {
        let mut out = Vec::new();
        for d in &self.domains {
            out.push(d.clone());
        }
        for m in &self.mirrors {
            if !out.contains(m) {
                out.push(m.clone());
            }
        }
        for p in &self.providers {
            let host = p
                .base_url
                .strip_prefix("https://")
                .or_else(|| p.base_url.strip_prefix("http://"))
                .unwrap_or(&p.base_url)
                .split('/')
                .next()
                .unwrap_or("");
            if !host.is_empty() && !out.iter().any(|x| x == host) {
                out.push(host.to_string());
            }
        }
        out
    }
}

fn is_valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        && !id.starts_with('.')
        && !id.ends_with('.')
        && !id.contains("..")
}

fn is_valid_entry_path(entry: &str) -> bool {
    let trimmed = entry.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return false;
    }
    if trimmed == "." || trimmed == "./" || trimmed == ".." {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "manifest.json" || lower.ends_with("/manifest.json") {
        return false;
    }
    if trimmed.contains('\\') || trimmed.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return false;
    }
    true
}

fn value_matches_setting_type(setting_type: &str, v: &Value) -> bool {
    match setting_type {
        "boolean" => v.is_boolean(),
        "number" => v.as_f64().is_some_and(f64::is_finite),
        "string" | "select" | "mirror" => v.is_string(),
        _ => false,
    }
}

pub fn check_setting_bounds(setting: &PluginSetting, value: &Value) -> Option<String> {
    if setting.setting_type != "number" {
        return None;
    }
    let n = value.as_f64()?;
    if !n.is_finite() {
        return Some(format!("Setting '{}' must be a finite number", setting.key));
    }
    if let Some(min) = setting.min {
        if n < min {
            return Some(format!("Setting '{}' must be >= {min} (got {n})", setting.key));
        }
    }
    if let Some(max) = setting.max {
        if n > max {
            return Some(format!("Setting '{}' must be <= {max} (got {n})", setting.key));
        }
    }
    None
}

pub fn validate_settings_list(settings: &[PluginSetting], mirrors: &[String]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut by_key: HashMap<&str, &PluginSetting> = HashMap::new();

    for s in settings {
        if s.key.is_empty() {
            errors.push("Setting key cannot be empty".into());
            continue;
        }
        if by_key.insert(s.key.as_str(), s).is_some() {
            errors.push(format!("Duplicate setting key '{}'", s.key));
        }
        match s.setting_type.as_str() {
            "boolean" | "string" | "number" | "select" | "mirror" => {}
            other => {
                errors.push(format!("Setting '{}' has unknown type '{other}'", s.key));
                continue;
            }
        }
        if s.setting_type != "number" && (s.min.is_some() || s.max.is_some() || s.step.is_some()) {
            errors.push(format!(
                "Setting '{}' of type '{}' cannot declare min/max/step",
                s.key, s.setting_type
            ));
        }
        if s.setting_type == "number" {
            if let (Some(min), Some(max)) = (s.min, s.max) {
                if min > max {
                    errors.push(format!("Setting '{}' has min ({min}) > max ({max})", s.key));
                }
            }
            if let Some(step) = s.step {
                if !step.is_finite() || step <= 0.0 {
                    errors.push(format!("Setting '{}' step must be > 0", s.key));
                }
            }
        }
        if s.setting_type == "select" {
            let Some(opts) = &s.options else {
                errors.push(format!("Select setting '{}' must declare options", s.key));
                continue;
            };
            if opts.is_empty() {
                errors.push(format!("Select setting '{}' options cannot be empty", s.key));
            }
            let mut seen = HashSet::new();
            for o in opts {
                if !seen.insert(o.as_str()) {
                    errors.push(format!("Select setting '{}' has duplicate option '{o}'", s.key));
                }
            }
            if let Some(def) = &s.default {
                if let Some(ds) = def.as_str() {
                    if !opts.iter().any(|o| o == ds) {
                        errors.push(format!(
                            "Select setting '{}' default '{ds}' is not in options",
                            s.key
                        ));
                    }
                } else {
                    errors.push(format!("Select setting '{}' default must be a string", s.key));
                }
            }
        }
        if s.setting_type == "mirror" {
            if let Some(def) = &s.default {
                if let Some(ds) = def.as_str() {
                    if !mirrors.iter().any(|m| m == ds) {
                        errors.push(format!(
                            "Mirror setting '{}' default '{ds}' is not in declared mirrors",
                            s.key
                        ));
                    }
                } else {
                    errors.push(format!("Mirror setting '{}' default must be a string", s.key));
                }
            }
        }
        if let Some(def) = &s.default {
            if !value_matches_setting_type(&s.setting_type, def) {
                errors.push(format!(
                    "Setting '{}' default does not match type '{}'",
                    s.key, s.setting_type
                ));
            } else if let Some(b_err) = check_setting_bounds(s, def) {
                errors.push(b_err);
            }
        }
    }

    // Validate visibleWhen target existence, equals type match, and acyclicity
    for s in settings {
        let Some(vw) = &s.visible_when else {
            continue;
        };
        if vw.key == s.key {
            errors.push(format!("Setting '{}' visibleWhen cannot reference itself", s.key));
            continue;
        }
        let Some(target) = by_key.get(vw.key.as_str()) else {
            errors.push(format!(
                "Setting '{}' visibleWhen references unknown key '{}'",
                s.key, vw.key
            ));
            continue;
        };
        if !value_matches_setting_type(&target.setting_type, &vw.equals) {
            errors.push(format!(
                "Setting '{}' visibleWhen.equals does not match type '{}' of '{}'",
                s.key, target.setting_type, target.key
            ));
        }
        // Cycle detection
        let mut cur = vw.key.as_str();
        let mut visited = HashSet::new();
        visited.insert(s.key.as_str());
        while let Some(node) = by_key.get(cur) {
            if !visited.insert(cur) {
                errors.push(format!("Circular visibleWhen dependency involving '{}'", s.key));
                break;
            }
            if let Some(next) = &node.visible_when {
                cur = next.key.as_str();
            } else {
                break;
            }
        }
    }

    errors
}

pub fn validate_manifest_value(value: &Value) -> Result<PluginManifest, Vec<String>> {
    let mut errors = Vec::new();
    let Some(obj) = value.as_object() else {
        return Err(vec!["Manifest must be a JSON object".into()]);
    };

    for key in obj.keys() {
        if !ALLOWED_TOP_KEYS.contains(&key.as_str()) {
            errors.push(format!("Unknown top-level manifest field '{key}'"));
        }
    }

    let manifest: PluginManifest = match serde_json::from_value(value.clone()) {
        Ok(m) => m,
        Err(e) => {
            errors.push(format!("Invalid manifest structure: {e}"));
            return Err(errors);
        }
    };

    if !is_valid_plugin_id(&manifest.id) {
        errors.push(format!("Invalid plugin id '{}'", manifest.id));
    }
    if manifest.name.trim().is_empty() {
        errors.push("Manifest 'name' cannot be empty".into());
    }
    if manifest.version.trim().is_empty() {
        errors.push("Manifest 'version' cannot be empty".into());
    }
    if !is_valid_entry_path(&manifest.entry) {
        errors.push(format!("Invalid entry path '{}'", manifest.entry));
    }
    if manifest.api_version == 0 || manifest.api_version > ENGINE_API_VERSION {
        errors.push(format!(
            "Unsupported apiVersion {} (supported: 1..={ENGINE_API_VERSION})",
            manifest.api_version
        ));
    }
    for d in &manifest.domains {
        if normalize_domain_pattern(d).is_none() {
            errors.push(format!("Invalid domain pattern '{d}'"));
        }
    }
    for m in &manifest.mirrors {
        if normalize_domain_pattern(m).is_none() {
            errors.push(format!("Invalid mirror host '{m}'"));
        }
    }
    errors.extend(validate_settings_list(&manifest.settings, &manifest.mirrors));

    if errors.is_empty() {
        Ok(manifest)
    } else {
        Err(errors)
    }
}

pub fn settings_defaults(manifest: &PluginManifest) -> HashMap<String, Value> {
    let mut map = HashMap::new();
    for s in &manifest.settings {
        if let Some(def) = &s.default {
            map.insert(s.key.clone(), def.clone());
        }
    }
    map
}

pub fn resolve_visible_settings<'a>(
    settings: &'a [PluginSetting],
    values: &HashMap<String, Value>,
) -> Vec<&'a PluginSetting> {
    let by_key: HashMap<&str, &PluginSetting> = settings.iter().map(|s| (s.key.as_str(), s)).collect();
    let mut effective: HashMap<String, Value> = HashMap::new();
    for s in settings {
        if let Some(v) = values.get(&s.key) {
            effective.insert(s.key.clone(), v.clone());
        } else if let Some(def) = &s.default {
            effective.insert(s.key.clone(), def.clone());
        }
    }

    fn is_vis(
        spec: &PluginSetting,
        by_key: &HashMap<&str, &PluginSetting>,
        effective: &HashMap<String, Value>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(vw) = &spec.visible_when else {
            return true;
        };
        if !visiting.insert(spec.key.clone()) {
            return false;
        }
        let Some(parent) = by_key.get(vw.key.as_str()) else {
            return false;
        };
        let parent_ok = is_vis(parent, by_key, effective, visiting);
        visiting.remove(&spec.key);
        if !parent_ok {
            return false;
        }
        effective.get(&vw.key) == Some(&vw.equals)
    }

    settings
        .iter()
        .filter(|s| {
            let mut visiting = HashSet::new();
            is_vis(s, &by_key, &effective, &mut visiting)
        })
        .collect()
}
