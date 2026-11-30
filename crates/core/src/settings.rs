//! SenseiDE's own settings, %APPDATA%\SenseiDE\settings.json: chosen launch switches, manual
//! game folder, theme, and the "while playing" watcher options.

use crate::util;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Launch switch names (see [`crate::launch::SWITCHES`]).
    pub switches: Vec<String>,
    /// Game folder picked by hand (wins over auto-detection when it holds the exe).
    pub game_path: Option<PathBuf>,
    /// "dark" or "light".
    pub theme: String,
    /// Watcher: switch to the high-performance power scheme while AoE2 runs.
    pub power_plan_while_playing: bool,
    /// Watcher: raise AoE2 to High priority when it starts.
    pub high_priority_while_playing: bool,
    /// GUID of the high-performance scheme the watcher switches to.
    pub perf_scheme: Option<String>,
    #[serde(skip)]
    pub root: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            switches: crate::launch::SWITCHES.iter().filter(|s| s.default_on).map(|s| s.name.to_string()).collect(),
            game_path: None,
            theme: "dark".into(),
            power_plan_while_playing: false,
            high_priority_while_playing: false,
            perf_scheme: None,
            root: PathBuf::new(),
        }
    }
}

impl Settings {
    /// Load from %APPDATA%\SenseiDE (or `root`, normally `journal.root`). Missing file = defaults.
    pub fn load(root: Option<&Path>) -> Result<Settings> {
        let root = match root {
            Some(r) => r.to_path_buf(),
            None => util::app_dir()?,
        };
        let path = root.join("settings.json");
        let mut s: Settings = if path.exists() {
            let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_slice(&bytes).unwrap_or_default()
        } else {
            Settings::default()
        };
        s.root = root;
        Ok(s)
    }

    pub fn save(&self) -> Result<()> {
        let root = if self.root.as_os_str().is_empty() { util::app_dir()? } else { self.root.clone() };
        util::write_atomic(&root.join("settings.json"), &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Settings::load(Some(d.path())).unwrap();
        assert!(s.switches.contains(&"SKIPINTRO".to_string()));
        s.theme = "light".into();
        s.game_path = Some(PathBuf::from(r"D:\Games\AoE2DE"));
        s.save().unwrap();
        let t = Settings::load(Some(d.path())).unwrap();
        assert_eq!(t, s);
    }
}
