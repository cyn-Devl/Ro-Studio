//! Clean-room client feature-flag registry (`FFlag`, `FInt`, `FString`).
//!
//! Provides a thread-safe in-memory store with offline fallback defaults,
//! optional JSON disk caching, and read-only lookup helpers for CoreScripts
//! and runtime services.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// Default offline boolean flags used when no remote or cached payload exists.
const DEFAULT_FFLAGS: &[(&str, bool)] = &[
    ("EnableLuauCoreScripts", true),
    ("EnableCoreGuiNav", true),
    ("EnableVoiceChat", false),
    ("EnableInExperienceMenu", true),
    ("UserCameraInputRefactor", true),
    ("UserFixCharacterSoundIssues", true),
    ("UseNewLuauTypeSolver", false),
];

/// Default offline integer flags.
const DEFAULT_FINTS: &[(&str, i64)] = &[
    ("MaxCoreScriptTimeoutMs", 5000),
    ("TaskSchedulerTargetFps", 60),
    ("HttpRetryMaxAttempts", 3),
];

/// Default offline string flags.
const DEFAULT_FSTRINGS: &[(&str, &str)] = &[
    ("ClientAppChannel", "production"),
    ("CoreScriptFallbackLocale", "en-us"),
];

#[derive(Debug, Default, Clone)]
struct FlagStore {
    bools: HashMap<String, bool>,
    ints: HashMap<String, i64>,
    strings: HashMap<String, String>,
    loaded_from_cache: bool,
}

impl FlagStore {
    fn with_defaults() -> Self {
        let mut store = Self::default();
        for &(k, v) in DEFAULT_FFLAGS {
            store.bools.insert(k.to_string(), v);
        }
        for &(k, v) in DEFAULT_FINTS {
            store.ints.insert(k.to_string(), v);
        }
        for &(k, v) in DEFAULT_FSTRINGS {
            store.strings.insert(k.to_string(), v.to_string());
        }
        store
    }

    /// Parses a flat JSON object (`{"FFlagFoo": true, "FIntBar": 42, "FStringBaz": "ok"}`)
    /// and merges values into this store. Supports both prefixed and bare keys.
    fn merge_json_str(&mut self, raw: &str) -> Result<usize, String> {
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("invalid client flags json: {e}"))?;
        let Some(map) = value.as_object() else {
            return Err("client flags payload must be a JSON object".to_string());
        };

        let mut merged = 0usize;
        for (raw_key, val) in map {
            if let Some(name) = strip_bool_prefix(raw_key) {
                if let Some(b) = parse_bool_value(val) {
                    self.bools.insert(name.to_string(), b);
                    merged += 1;
                }
            } else if let Some(name) = strip_int_prefix(raw_key) {
                if let Some(n) = parse_int_value(val) {
                    self.ints.insert(name.to_string(), n);
                    merged += 1;
                }
            } else if let Some(name) = strip_string_prefix(raw_key) {
                if let Some(s) = parse_string_value(val) {
                    self.strings.insert(name.to_string(), s);
                    merged += 1;
                }
            } else {
                // Bare key: classify by JSON value type.
                match val {
                    serde_json::Value::Bool(b) => {
                        self.bools.insert(raw_key.clone(), *b);
                        merged += 1;
                    }
                    serde_json::Value::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            self.ints.insert(raw_key.clone(), i);
                            merged += 1;
                        }
                    }
                    serde_json::Value::String(s) => {
                        self.strings.insert(raw_key.clone(), s.clone());
                        merged += 1;
                    }
                    _ => {}
                }
            }
        }
        Ok(merged)
    }

    fn to_json_string(&self) -> Result<String, String> {
        let mut out = serde_json::Map::new();
        for (k, v) in &self.bools {
            out.insert(format!("FFlag{k}"), serde_json::Value::Bool(*v));
        }
        for (k, v) in &self.ints {
            out.insert(format!("FInt{k}"), serde_json::Value::Number((*v).into()));
        }
        for (k, v) in &self.strings {
            out.insert(
                format!("FString{k}"),
                serde_json::Value::String(v.clone()),
            );
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(out))
            .map_err(|e| format!("failed to serialize client flags: {e}"))
    }
}

fn strip_bool_prefix(key: &str) -> Option<&str> {
    for prefix in ["DFFlag", "SFFlag", "FFlag"] {
        if let Some(rest) = key.strip_prefix(prefix) {
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn strip_int_prefix(key: &str) -> Option<&str> {
    for prefix in ["DFInt", "SFInt", "FInt"] {
        if let Some(rest) = key.strip_prefix(prefix) {
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn strip_string_prefix(key: &str) -> Option<&str> {
    for prefix in ["DFString", "SFString", "FString"] {
        if let Some(rest) = key.strip_prefix(prefix) {
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn normalize_bool_key(key: &str) -> &str {
    strip_bool_prefix(key).unwrap_or(key)
}

fn normalize_int_key(key: &str) -> &str {
    strip_int_prefix(key).unwrap_or(key)
}

fn normalize_string_key(key: &str) -> &str {
    strip_string_prefix(key).unwrap_or(key)
}

fn parse_bool_value(val: &serde_json::Value) -> Option<bool> {
    match val {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        },
        serde_json::Value::Number(n) => n.as_i64().map(|v| v != 0),
        _ => None,
    }
}

fn parse_int_value(val: &serde_json::Value) -> Option<i64> {
    match val {
        serde_json::Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        serde_json::Value::String(s) => s.trim().parse::<i64>().ok(),
        serde_json::Value::Bool(b) => Some(if *b { 1 } else { 0 }),
        _ => None,
    }
}

fn parse_string_value(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(if *b { "True" } else { "False" }.to_string()),
        _ => None,
    }
}

static STORE: OnceLock<RwLock<FlagStore>> = OnceLock::new();

fn global_store() -> &'static RwLock<FlagStore> {
    STORE.get_or_init(|| {
        let mut store = FlagStore::with_defaults();
        if let Some(path) = default_cache_path() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if store.merge_json_str(&raw).is_ok() {
                    store.loaded_from_cache = true;
                }
            }
        }
        RwLock::new(store)
    })
}

/// Default on-disk cache path for remote client feature flags.
pub fn default_cache_path() -> Option<PathBuf> {
    Some(crate::assets::cache_dir().join("client_flags_cache.json"))
}

/// Loads and merges a JSON flag map from disk into the global store.
pub fn load_from_file(path: &Path) -> Result<usize, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read client flags cache {}: {e}", path.display()))?;
    let mut guard = global_store()
        .write()
        .unwrap_or_else(|e| e.into_inner());
    let count = guard.merge_json_str(&raw)?;
    guard.loaded_from_cache = true;
    Ok(count)
}

/// Merges a raw JSON flag payload into the global store and optionally persists
/// the updated snapshot to `cache_path`.
pub fn apply_json_payload(raw_json: &str, cache_path: Option<&Path>) -> Result<usize, String> {
    let mut guard = global_store()
        .write()
        .unwrap_or_else(|e| e.into_inner());
    let count = guard.merge_json_str(raw_json)?;
    if let Some(path) = cache_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let serialized = guard.to_json_string()?;
        std::fs::write(path, serialized)
            .map_err(|e| format!("failed to write client flags cache {}: {e}", path.display()))?;
    }
    Ok(count)
}

/// Read-only boolean feature-flag lookup (`FFlag` / `DFFlag` / bare name).
/// Returns `false` when the flag is absent.
pub fn get_fflag(name: &str) -> bool {
    try_get_fflag(name).unwrap_or(false)
}

/// Read-only boolean feature-flag lookup returning `None` if undefined.
pub fn try_get_fflag(name: &str) -> Option<bool> {
    let key = normalize_bool_key(name);
    let guard = global_store().read().unwrap_or_else(|e| e.into_inner());
    guard.bools.get(key).copied()
}

/// Read-only integer feature-flag lookup (`FInt` / `DFInt` / bare name).
/// Returns `0` when the flag is absent.
pub fn get_fint(name: &str) -> i64 {
    try_get_fint(name).unwrap_or(0)
}

/// Read-only integer feature-flag lookup returning `None` if undefined.
pub fn try_get_fint(name: &str) -> Option<i64> {
    let key = normalize_int_key(name);
    let guard = global_store().read().unwrap_or_else(|e| e.into_inner());
    guard.ints.get(key).copied()
}

/// Read-only string feature-flag lookup (`FString` / `DFString` / bare name).
/// Returns an empty string when the flag is absent.
pub fn get_fstring(name: &str) -> String {
    try_get_fstring(name).unwrap_or_default()
}

/// Read-only string feature-flag lookup returning `None` if undefined.
pub fn try_get_fstring(name: &str) -> Option<String> {
    let key = normalize_string_key(name);
    let guard = global_store().read().unwrap_or_else(|e| e.into_inner());
    guard.strings.get(key).cloned()
}

/// Returns whether a cached JSON file was successfully loaded at startup.
pub fn is_cache_loaded() -> bool {
    let guard = global_store().read().unwrap_or_else(|e| e.into_inner());
    guard.loaded_from_cache
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixed_and_bare_flags() {
        let mut store = FlagStore::with_defaults();
        let payload = r#"{
            "FFlagSampleEnabled": "True",
            "DFFlagDynamicOff": false,
            "FIntMaxItems": "128",
            "DFIntZero": 0,
            "FStringRegion": "us-west",
            "BareBool": true
        }"#;
        let count = store.merge_json_str(payload).expect("valid json");
        assert_eq!(count, 6);
        assert_eq!(store.bools.get("SampleEnabled"), Some(&true));
        assert_eq!(store.bools.get("DynamicOff"), Some(&false));
        assert_eq!(store.bools.get("BareBool"), Some(&true));
        assert_eq!(store.ints.get("MaxItems"), Some(&128));
        assert_eq!(store.ints.get("Zero"), Some(&0));
        assert_eq!(store.strings.get("Region").map(String::as_str), Some("us-west"));
    }

    #[test]
    fn offline_defaults_are_present() {
        assert!(get_fflag("EnableLuauCoreScripts"));
        assert!(get_fflag("FFlagEnableLuauCoreScripts"));
        assert_eq!(get_fint("TaskSchedulerTargetFps"), 60);
        assert_eq!(get_fstring("FStringClientAppChannel"), "production");
        assert_eq!(try_get_fflag("NonExistentFlagXYZ"), None);
    }

    #[test]
    fn roundtrip_cache_serialization() {
        let mut store = FlagStore::with_defaults();
        store.bools.insert("RoundTripFlag".to_string(), true);
        store.ints.insert("RoundTripInt".to_string(), 77);
        store.strings.insert("RoundTripStr".to_string(), "hello".to_string());
        let json = store.to_json_string().expect("serialize");

        let mut restored = FlagStore::default();
        restored.merge_json_str(&json).expect("deserialize");
        assert_eq!(restored.bools.get("RoundTripFlag"), Some(&true));
        assert_eq!(restored.ints.get("RoundTripInt"), Some(&77));
        assert_eq!(restored.strings.get("RoundTripStr").map(String::as_str), Some("hello"));
    }
}
