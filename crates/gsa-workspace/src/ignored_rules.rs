//! Persistent per-game and global recommendation ignore list (`ignored_rules.json`).
//!
//! Stored under `$XDG_CONFIG_HOME/gamesetupadvisor/ignored_rules.json` (never mutating game
//! files or saved assessment snapshots). Symlinks and oversized files are rejected fail-closed.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use crate::{ReportView, SettingView};
use gsa_launch::launch_profile::is_allowed_env_key;
use rustix::fs::{FileType, Mode, OFlags, fstat, open};
use serde::{Deserialize, Serialize};

const MAX_IGNORED_RULES_BYTES: u64 = 64 * 1024;
const MAX_RULE_ENTRIES: usize = 512;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IgnoredRules {
    pub global: BTreeSet<String>,
    pub per_game: BTreeMap<String, BTreeSet<String>>,
}

/// Stable, assessment-independent rule identifier shared across Advice cards, Library counts,
/// and Global Tweaks recommendations.
pub fn rule_key_for_setting(setting: &SettingView) -> String {
    if let Some(control) = &setting.control {
        return format!("env:{}", control.name);
    }
    if let Some(target) = setting
        .change(false)
        .and_then(|c| c.targets.first())
        .filter(|t| !t.is_empty())
    {
        let key_part = target.split_once('=').map_or(target.as_str(), |(k, _)| k);
        if is_allowed_env_key(key_part) || matches!(key_part, "gamemoderun" | "game-performance") {
            return format!("env:{key_part}");
        }
        return format!("target:{target}");
    }
    format!("title:{}", setting.title)
}

pub fn rule_key_for_profile_item_name(name: &str) -> String {
    format!("env:{name}")
}

pub fn default_ignored_rules_path() -> Option<PathBuf> {
    gsa_storage::xdg_config_home()
        .ok()
        .map(|base| base.join(gsa_storage::TOOL_ID).join("ignored_rules.json"))
}

impl IgnoredRules {
    pub fn load_from(path: &Path) -> Self {
        let Ok(fd) = open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        ) else {
            return Self::default();
        };
        let Ok(st) = fstat(&fd) else {
            return Self::default();
        };
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
            || st.st_size < 0
            || st.st_size as u64 > MAX_IGNORED_RULES_BYTES
        {
            tracing::warn!("ignored_rules rejected non-regular or oversized file");
            return Self::default();
        }
        let mut raw = String::new();
        if File::from(fd)
            .take(MAX_IGNORED_RULES_BYTES + 1)
            .read_to_string(&mut raw)
            .is_err()
        {
            return Self::default();
        }
        if raw.len() as u64 > MAX_IGNORED_RULES_BYTES {
            return Self::default();
        }
        let mut parsed: Self = serde_json::from_str(&raw).unwrap_or_default();
        parsed.sanitize();
        tracing::debug!(
            global_count = parsed.global.len(),
            game_count = parsed.per_game.len(),
            "loaded ignored_rules"
        );
        parsed
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Could not serialize ignored rules: {e}"))?;
        let res = gsa_storage::atomic::write_private_file(path, body.as_bytes());
        match &res {
            Ok(()) => tracing::info!(
                global_count = self.global.len(),
                game_count = self.per_game.len(),
                "saved ignored_rules"
            ),
            Err(_) => tracing::warn!("failed to save ignored_rules"),
        }
        res
    }

    pub fn is_ignored(&self, game_key: &str, rule_key: &str) -> bool {
        self.global.contains(rule_key)
            || self
                .per_game
                .get(game_key)
                .is_some_and(|set| set.contains(rule_key))
    }

    pub fn is_ignored_globally(&self, rule_key: &str) -> bool {
        self.global.contains(rule_key)
    }

    pub fn ignore_global(&mut self, rule_key: &str) -> bool {
        if rule_key.is_empty() || self.global.len() >= MAX_RULE_ENTRIES {
            return false;
        }
        self.global.insert(rule_key.to_owned())
    }

    pub fn ignore_game(&mut self, game_key: &str, rule_key: &str) -> bool {
        if game_key.is_empty() || rule_key.is_empty() {
            return false;
        }
        let entry = self.per_game.entry(game_key.to_owned()).or_default();
        if entry.len() >= MAX_RULE_ENTRIES {
            return false;
        }
        entry.insert(rule_key.to_owned())
    }

    /// Remove `rule_key` from this game's ignore set AND from the global ignore set if present.
    /// Returns `(removed_global, removed_game)` so Undo can restore the exact prior scope.
    pub fn restore(&mut self, game_key: &str, rule_key: &str) -> (bool, bool) {
        let removed_global = self.global.remove(rule_key);
        let removed_game = if let Some(set) = self.per_game.get_mut(game_key) {
            let removed = set.remove(rule_key);
            if set.is_empty() {
                self.per_game.remove(game_key);
            }
            removed
        } else {
            false
        };
        (removed_global, removed_game)
    }

    /// Count active (non-ignored) suggested changes in a finalized report for Library badges.
    pub fn active_change_count(&self, report: &ReportView) -> usize {
        let game_key = &report.installation.key;
        report
            .suggested_changes()
            .filter(|s| !self.is_ignored(game_key, &rule_key_for_setting(s)))
            .count()
    }

    fn sanitize(&mut self) {
        self.global
            .retain(|k| !k.is_empty() && k.len() <= 256 && !k.chars().any(char::is_control));
        while self.global.len() > MAX_RULE_ENTRIES {
            self.global.pop_last();
        }
        self.per_game.retain(|game, set| {
            set.retain(|k| !k.is_empty() && k.len() <= 256 && !k.chars().any(char::is_control));
            while set.len() > MAX_RULE_ENTRIES {
                set.pop_last();
            }
            !game.is_empty() && !set.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_save_load_restore_and_reject_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gamesetupadvisor/ignored_rules.json");

        let mut rules = IgnoredRules::default();
        assert!(rules.ignore_global("env:MESA_SHADER_CACHE_MAX_SIZE"));
        assert!(rules.ignore_game("steam-native-1-abcd", "env:DXVK_HUD"));
        assert!(rules.is_ignored("steam-native-1-abcd", "env:MESA_SHADER_CACHE_MAX_SIZE"));
        assert!(rules.is_ignored("steam-native-2-ef01", "env:MESA_SHADER_CACHE_MAX_SIZE"));
        assert!(rules.is_ignored("steam-native-1-abcd", "env:DXVK_HUD"));
        assert!(!rules.is_ignored("steam-native-2-ef01", "env:DXVK_HUD"));

        rules.save_to(&path).unwrap();
        let loaded = IgnoredRules::load_from(&path);
        assert_eq!(loaded, rules);

        let mut restored = loaded;
        assert_eq!(
            restored.restore("steam-native-1-abcd", "env:DXVK_HUD"),
            (false, true)
        );
        assert!(!restored.per_game.contains_key("steam-native-1-abcd"));
        assert_eq!(
            restored.restore("steam-native-1-abcd", "env:MESA_SHADER_CACHE_MAX_SIZE"),
            (true, false)
        );
        assert!(!restored.is_ignored("steam-native-2-ef01", "env:MESA_SHADER_CACHE_MAX_SIZE"));

        // Symlinked file must be refused on save and ignored on load.
        let outside = dir.path().join("outside.json");
        std::fs::write(&outside, r#"{"global":["env:PROTON_USE_NTSYNC"]}"#).unwrap();
        let link = dir.path().join("gamesetupadvisor/link.json");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(IgnoredRules::load_from(&link).global.is_empty());
        assert!(rules.save_to(&link).is_err());
    }
}
