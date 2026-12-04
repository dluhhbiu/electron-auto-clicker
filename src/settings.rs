//! config.json persistence with the renderer's exact restore semantics,
//! ported from `loadExcludedKeys` (index.html:769-781) and the language
//! restore (`localStorage.getItem("lang") || "en"`, index.html:624).
//!
//! Clean start: there is deliberately NO migration from the Electron build's
//! localStorage — the first launch of the Rust app uses `default_config()`.
//!
//! Restore rules (the JS spec, verbatim):
//! - entry absent / unreadable / corrupt JSON / JSON not an object → defaults;
//! - `excludedKeys` not an array → default [F, R];
//! - an explicit EMPTY array means "press everything" — it must survive as
//!   empty, never be replaced by the default;
//! - array items: only exact integers (JS `Number.isInteger`) that are
//!   present in the `ALL_KEYS` universe; duplicates collapse keeping the
//!   first occurrence's order;
//! - `language` absent / not a string / unknown code → En.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;
use crate::keys::{ALL_KEYS, DEFAULT_EXCLUDED_CODES};

/// The persisted user configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub excluded_keys: Vec<u8>,
    pub language: Language,
}

/// The on-disk shape. Both fields stay raw JSON values so a wrong-typed
/// `language` (e.g. 42) degrades to the default for THAT field only — the two
/// localStorage keys of the Electron build were independent, and one bad field
/// must not discard the other. The camelCase rename keeps `excludedKeys`
/// spelled exactly like the storage key it ports.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RawConfig {
    excluded_keys: Option<serde_json::Value>,
    language: Option<serde_json::Value>,
}

/// `%LOCALAPPDATA%\ClickerApp` on Windows, the XDG data dir on Linux.
/// Deliberately `data_local_dir` (not `dirs::config_dir`, which would land in
/// Roaming `%APPDATA%` — a different path). Falls back to the current
/// directory when the OS reports no home dir, so the app still runs.
pub fn config_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ClickerApp")
}

/// `config_dir()/config.json` — the single settings file.
pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// First-launch state: F and R excluded (Bongo Cat issues #2/#7), English UI.
pub fn default_config() -> Config {
    Config {
        excluded_keys: DEFAULT_EXCLUDED_CODES.to_vec(),
        language: Language::En,
    }
}

/// JS `Number.isInteger(value)` for a raw JSON value: serde_json stores exact
/// non-negative integers as u64 and negatives as i64; floats (1.5), strings,
/// null and booleans fail the lookup. `as_u64()` accepts every non-negative
/// integer, and negatives plus everything above 255 are dropped by the `u8`
/// conversion — the same set the JS `Number.isInteger(c) && universe.has(c)`
/// filter drops (an integer that cannot exist in `ALL_KEYS`).
fn as_key_code(value: &serde_json::Value) -> Option<u8> {
    u8::try_from(value.as_u64()?).ok()
}

/// The `loadExcludedKeys` port: field absent or not an array → default
/// [F, R]; an explicit empty array stays empty ("press everything"); items
/// pass the integer test, then the universe membership test; duplicates
/// collapse keeping the first occurrence's order.
fn restore_excluded_keys(raw: Option<&serde_json::Value>) -> Vec<u8> {
    let Some(items) = raw.and_then(|value| value.as_array()) else {
        return DEFAULT_EXCLUDED_CODES.to_vec();
    };
    let mut out: Vec<u8> = Vec::new();
    for item in items {
        if let Some(code) = as_key_code(item) {
            if ALL_KEYS.contains(&code) && !out.contains(&code) {
                out.push(code);
            }
        }
    }
    out
}

/// The `localStorage.getItem("lang") || "en"` port: absent, non-string or
/// unknown codes all fall back to `En` (`from_code` already defaults unknown
/// codes to `En`).
fn restore_language(raw: Option<&serde_json::Value>) -> Language {
    raw.and_then(|value| value.as_str())
        .map(Language::from_code)
        .unwrap_or(Language::En)
}

/// Restore semantics for one file. A missing, unreadable, corrupt or
/// non-object file yields `default_config()` (the JS `catch` branch);
/// individual fields degrade independently (see `RawConfig`).
pub fn load_from(path: &Path) -> Config {
    let Ok(text) = fs::read_to_string(path) else {
        return default_config(); // absent or unreadable file
    };
    let Ok(raw) = serde_json::from_str::<RawConfig>(&text) else {
        return default_config(); // corrupt JSON, or valid JSON that is not an object
    };
    Config {
        excluded_keys: restore_excluded_keys(raw.excluded_keys.as_ref()),
        language: restore_language(raw.language.as_ref()),
    }
}

/// Serialize `cfg` and write it, creating the parent directory first.
pub fn save_to(path: &Path, cfg: &Config) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = RawConfig {
        excluded_keys: Some(serde_json::Value::Array(
            cfg.excluded_keys
                .iter()
                .map(|code| serde_json::Value::Number((*code).into()))
                .collect(),
        )),
        language: Some(serde_json::Value::String(cfg.language.code().to_owned())),
    };
    fs::write(path, serde_json::to_string_pretty(&raw)?)
}

/// Load from the real user config file (`config_path()`).
pub fn load() -> Config {
    load_from(&config_path())
}

/// Save to the real user config file (`config_path()`).
pub fn save(cfg: &Config) -> std::io::Result<()> {
    save_to(&config_path(), cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Write `text` as config.json inside `dir`, return its path. Every test
    /// path lives inside a `tempfile::TempDir` — the real user config at
    /// `config_path()` is never touched.
    fn write_config(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join("config.json");
        fs::write(&path, text).expect("write test fixture");
        path
    }

    /// a missing file is a fresh install → defaults
    #[test]
    fn missing_file_yields_the_default_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        assert_eq!(load_from(&path), default_config());
    }

    /// corrupt JSON is the JS `catch` branch → defaults
    #[test]
    fn corrupt_json_yields_the_default_config() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), "{not json");
        assert_eq!(load_from(&path), default_config());
    }

    /// valid JSON that is not an object → defaults (JS `Array.isArray` guard
    /// ran on the top level; anything non-object is garbage)
    #[test]
    fn json_that_is_not_an_object_yields_the_default_config() {
        let dir = tempdir().unwrap();
        for text in ["[1, 2, 3]", "\"x\"", "42", "null"] {
            let path = write_config(dir.path(), text);
            assert_eq!(load_from(&path), default_config(), "input: {text}");
        }
    }

    /// `excludedKeys` present but not an array → default [F, R]
    #[test]
    fn non_array_excluded_keys_falls_back_to_the_default_exclusions() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), r#"{"excludedKeys": 5}"#);
        let cfg = load_from(&path);
        assert_eq!(cfg.excluded_keys, DEFAULT_EXCLUDED_CODES.to_vec());
        assert_eq!(cfg.language, Language::En);
    }

    /// `excludedKeys` absent while another field exists → default [F, R]
    #[test]
    fn absent_excluded_keys_yields_the_default_exclusions() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), r#"{"language": "ru"}"#);
        let cfg = load_from(&path);
        assert_eq!(cfg.excluded_keys, DEFAULT_EXCLUDED_CODES.to_vec());
        assert_eq!(cfg.language, Language::Ru);
    }

    /// an explicit empty array means "press everything" — never the default
    #[test]
    fn explicit_empty_array_means_press_everything_not_the_default() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), r#"{"excludedKeys": []}"#);
        let cfg = load_from(&path);
        assert!(cfg.excluded_keys.is_empty(), "[] must stay empty");
        assert_ne!(cfg.excluded_keys, DEFAULT_EXCLUDED_CODES.to_vec());
    }

    /// duplicates collapse, keeping first-occurrence order
    #[test]
    fn duplicate_codes_collapse_keeping_first_occurrence_order() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), r#"{"excludedKeys": [70, 82, 70]}"#);
        assert_eq!(load_from(&path).excluded_keys, vec![0x46, 0x52]);
    }

    /// out-of-universe and non-integer items are dropped: 0x70 (F1) and 0x05
    /// are real bytes outside ALL_KEYS, 256 does not fit u8, "x"/1.5/null are
    /// not integers (JS `Number.isInteger`). Only 0x41 and 0x25 survive, in
    /// first-occurrence order (the trailing 0x41 is a duplicate).
    #[test]
    fn out_of_universe_and_non_integer_items_are_dropped() {
        let dir = tempdir().unwrap();
        let text = r#"{"excludedKeys": [112, 256, "x", 1.5, null, 5, 65, 37, 65]}"#;
        let path = write_config(dir.path(), text);
        assert_eq!(load_from(&path).excluded_keys, vec![0x41, 0x25]);
    }

    /// `language` "ru" → Ru; unknown "xx" → En
    #[test]
    fn language_restores_ru_and_falls_back_to_en() {
        let dir = tempdir().unwrap();
        let ru = write_config(dir.path(), r#"{"language": "ru"}"#);
        assert_eq!(load_from(&ru).language, Language::Ru);
        let xx = write_config(dir.path(), r#"{"language": "xx"}"#);
        assert_eq!(load_from(&xx).language, Language::En);
    }

    /// a non-string `language` degrades to En without discarding the other
    /// field — the Electron storage keys were independent
    #[test]
    fn non_string_language_degrades_to_en_without_losing_excluded_keys() {
        let dir = tempdir().unwrap();
        let path = write_config(dir.path(), r#"{"excludedKeys": [65], "language": 42}"#);
        let cfg = load_from(&path);
        assert_eq!(cfg.language, Language::En);
        assert_eq!(cfg.excluded_keys, vec![0x41]);
    }

    /// save → load preserves both fields, including a non-default language
    /// and a custom exclusion list
    #[test]
    fn roundtrip_preserves_both_fields() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        let cfg = Config {
            excluded_keys: vec![0x41, 0x25, 0x46],
            language: Language::Ko,
        };
        save_to(&path, &cfg).expect("save");
        assert_eq!(load_from(&path), cfg);
    }

    /// save_to creates missing parent directories
    #[test]
    fn save_to_creates_a_missing_parent_directory() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("deep").join("config.json");
        let cfg = default_config();
        save_to(&path, &cfg).expect("save must create parents");
        assert_eq!(load_from(&path), cfg);
    }

    /// config_dir() ends in "ClickerApp" (the %LOCALAPPDATA% subdir name) and
    /// config_path() is config.json inside it — pure path math, no fs access
    #[test]
    fn config_path_is_config_json_inside_config_dir() {
        assert!(config_dir().ends_with("ClickerApp"));
        assert_eq!(config_path(), config_dir().join("config.json"));
    }

    /// defaults are exactly [F, R] excluded and English
    #[test]
    fn default_config_is_f_r_excluded_and_english() {
        assert_eq!(default_config().excluded_keys, vec![0x46, 0x52]);
        assert_eq!(default_config().language, Language::En);
    }
}
