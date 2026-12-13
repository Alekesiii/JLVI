//! Settings changed in F10 handed back to the launcher (`LARP_LAUNCHER_SYNC=1`;
//! off by default).
//!
//! With the switch on:
//! - an option the launcher fixes with its variable (`LARP_REFLEX`,
//!   `LARP_FOV_THIRD_ON_FOOT`...) is no longer locked in F10: the variable's
//!   value is where it starts, and a change made in F10 wins for the rest of
//!   the run (it takes effect as any change of that option does: at once, at
//!   the title's frame reset, or at the next start);
//! - every change made in F10's settings pages is written to `settings.ini`
//!   as before, and to `f10-sync.json` (`LARP_F10_SYNC_PATH`, else beside the
//!   title's data folder: `<data folder>\f10-sync.json`), through a `.tmp`
//!   file renamed in its place, with only the options changed in this run:
//!
//! ```json
//! {
//!   "version": 1,
//!   "updated_unix_ms": 1765540800000,
//!   "changes": {
//!     "fov_third_on_foot": "100"
//!   },
//!   "env": {
//!     "LARP_FOV_THIRD_ON_FOOT": "100"
//!   }
//! }
//! ```
//!
//! `changes` names each option by its `settings.ini` key and value text
//! (`default` for the title's or the layer's own); `env` gives, for an option
//! that has a variable, the value the variable takes (`""`: leave it unset).
//! The launcher reads the file once the game has closed, puts the values in
//! its profile and deletes the file: a run's first change writes a new file.
//! F10's Controls page writes `bindings.ini` itself (`LARP_MNK_BINDINGS`),
//! which is the launcher's profile file already.
//!
//! Ported from MiniXS v2.1.2 (Androtim, `crates/larp-hle/src/settings/sync.rs`,
//! GPL-3.0-or-later); the `env` object is JLVI's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SYNC_ENV: &str = "LARP_LAUNCHER_SYNC";
const SYNC_PATH_ENV: &str = "LARP_F10_SYNC_PATH";

/// The switch's value: `1`, `on`, `true` or `yes` turns it on.
pub(super) fn parse_enabled(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Whether the launcher sync is on for this run.
pub(super) fn enabled() -> bool {
    parse_enabled(std::env::var(SYNC_ENV).ok().as_deref())
}

/// Where `f10-sync.json` goes: `explicit` (`LARP_F10_SYNC_PATH`) when set,
/// else the data folder above the title's (`<data>\<title id>\settings.ini`).
pub(super) fn resolve_path(settings_path: &Path, explicit: Option<&str>) -> PathBuf {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(raw);
    }
    if let Some(title_dir) = settings_path.parent()
        && let Some(data_dir) = title_dir.parent()
        && !data_dir.as_os_str().is_empty()
    {
        return data_dir.join("f10-sync.json");
    }
    settings_path.with_file_name("f10-sync.json")
}

/// A JSON string literal of `s`.
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_object(out: &mut String, name: &str, entries: &BTreeMap<String, String>, last: bool) {
    out.push_str(&format!("  {}: {{\n", json_string(name)));
    for (i, (k, v)) in entries.iter().enumerate() {
        let comma = if i + 1 < entries.len() { "," } else { "" };
        out.push_str(&format!("    {}: {}{comma}\n", json_string(k), json_string(v)));
    }
    out.push_str(if last { "  }\n" } else { "  },\n" });
}

fn format_sync_json(updated_unix_ms: u64, changes: &BTreeMap<String, String>, env: &BTreeMap<String, String>) -> String {
    let mut out = String::from("{\n  \"version\": 1,\n");
    out.push_str(&format!("  \"updated_unix_ms\": {updated_unix_ms},\n"));
    json_object(&mut out, "changes", changes, false);
    json_object(&mut out, "env", env, true);
    out.push_str("}\n");
    out
}

/// The F10 changes of this run, written to `f10-sync.json` at each one.
pub(super) struct SyncLog {
    path: PathBuf,
    active: bool,
    changes: BTreeMap<String, String>,
    env: BTreeMap<String, String>,
}

impl SyncLog {
    pub(super) fn new(settings_path: &Path, active: bool) -> Self {
        let path = resolve_path(settings_path, std::env::var(SYNC_PATH_ENV).ok().as_deref());
        if active {
            tracing::info!(file = %path.display(), "settings: launcher sync on (LARP_LAUNCHER_SYNC): F10 may change what the launcher's variables set, and its changes go to this file");
        }
        Self::with_path(path, active)
    }

    pub(super) fn with_path(path: PathBuf, active: bool) -> Self {
        Self { path, active, changes: BTreeMap::new(), env: BTreeMap::new() }
    }

    /// Off: nothing recorded (tests, and a run without the switch).
    #[cfg(test)]
    pub(super) fn off() -> Self {
        Self::with_path(PathBuf::new(), false)
    }

    pub(super) fn active(&self) -> bool {
        self.active
    }

    /// A change made in F10: `key = value` of `settings.ini`, and the
    /// option's variable with the value it takes (`""`: unset), if it has one
    /// that takes it. Writes the file at once.
    pub(super) fn record(&mut self, key: &str, value: &str, env: Option<(&str, &str)>) {
        if !self.active {
            return;
        }
        self.changes.insert(key.to_owned(), value.to_owned());
        if let Some((var, text)) = env {
            self.env.insert(var.to_owned(), text.to_owned());
        }
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let payload = format_sync_json(now_ms, &self.changes, &self.env);
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut tmp = self.path.as_os_str().to_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        if let Err(e) = std::fs::write(&tmp, &payload).and_then(|()| std::fs::rename(&tmp, &self.path)) {
            let _ = std::fs::remove_file(&tmp);
            tracing::warn!(path = %self.path.display(), error = %e, "settings: f10-sync.json not written");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_sync_is_off_unless_asked() {
        assert!(!parse_enabled(None));
        assert!(!parse_enabled(Some("")));
        assert!(!parse_enabled(Some("0")));
        assert!(!parse_enabled(Some("off")));
        assert!(parse_enabled(Some("1")));
        assert!(parse_enabled(Some(" 1 ")));
        assert!(parse_enabled(Some("true")));
        assert!(parse_enabled(Some("ON")));
    }

    #[test]
    fn launcher_sync_path_is_the_variables_or_beside_the_data_folder() {
        let settings = Path::new(r"D:\JLVI\data\4d4e8c61\settings.ini");
        assert_eq!(resolve_path(settings, None), PathBuf::from(r"D:\JLVI\data\f10-sync.json"));
        assert_eq!(resolve_path(settings, Some("  ")), PathBuf::from(r"D:\JLVI\data\f10-sync.json"));
        assert_eq!(resolve_path(settings, Some(r" C:\x\sync.json ")), PathBuf::from(r"C:\x\sync.json"));
        assert_eq!(resolve_path(Path::new("settings.ini"), None), PathBuf::from("f10-sync.json"));
    }

    #[test]
    fn launcher_sync_writes_only_the_changes_of_the_run() {
        let dir = std::env::temp_dir().join(format!("jlvi-f10-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("f10-sync.json");
        let mut off = SyncLog::with_path(path.clone(), false);
        off.record("reflex", "boost", Some(("LARP_REFLEX", "boost")));
        assert!(!path.exists(), "nothing without the switch");

        let mut on = SyncLog::with_path(path.clone(), true);
        on.record("fov_third_on_foot", "90", Some(("LARP_FOV_THIRD_ON_FOOT", "90")));
        on.record("fov_third_on_foot", "100", Some(("LARP_FOV_THIRD_ON_FOOT", "100")));
        on.record("sharpening", "default", Some(("LARP_SHARPENING", "")));
        on.record("quote_test", "a\"b\\c", None);
        let json = std::fs::read_to_string(&path).unwrap();
        assert!(json.contains("\"version\": 1"), "{json}");
        assert!(json.contains("\"fov_third_on_foot\": \"100\""), "{json}");
        assert!(!json.contains("\"90\""), "{json}");
        assert!(json.contains("\"LARP_FOV_THIRD_ON_FOOT\": \"100\""), "{json}");
        assert!(json.contains("\"LARP_SHARPENING\": \"\""), "{json}");
        assert!(json.contains("\"quote_test\": \"a\\\"b\\\\c\""), "{json}");
        assert!(!dir.join("f10-sync.json.tmp").exists());
        // Its objects close in order.
        let changes = json.find("\"changes\"").unwrap();
        let env = json.find("\"env\"").unwrap();
        assert!(changes < env && json.trim_end().ends_with('}'));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
