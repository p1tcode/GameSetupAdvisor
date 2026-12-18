use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::io::{Host, Kind};
use super::model::{AntiCheatHint, CollectionIssue};
use super::{CancelToken, Guard};

#[doc(hidden)]
pub const MAX_DEPTH: usize = 8;
#[doc(hidden)]
pub const MAX_DIRS: usize = 512;
pub(crate) const MAX_ENTRIES: usize = 32_768;

#[derive(Clone)]
pub(crate) struct IndexedEntry {
    pub name: OsString,
    pub kind: Kind,
}

#[derive(Clone)]
pub(crate) struct IndexedDir {
    pub abs_path: PathBuf,
    pub entries: Vec<IndexedEntry>,
}

#[derive(Clone, Default)]
pub(crate) struct GameTreeIndex {
    #[allow(dead_code)]
    pub root: PathBuf,
    pub dirs: BTreeMap<String, IndexedDir>,
    pub files: Vec<PathBuf>,
    pub role_candidates: Vec<(PathBuf, &'static str)>,
    pub anti_cheat_hints: Vec<AntiCheatHint>,
    pub list_gaps: Vec<CollectionIssue>,
    pub truncated_by_count: bool,
    pub truncated_by_depth: bool,
    pub first_issue: Option<CollectionIssue>,
}

pub(crate) fn is_gsa_internal_dir(lower_name: &str) -> bool {
    lower_name.starts_with(".gsa-")
}

pub(crate) fn is_disabled_name(lower_name: &str) -> bool {
    super::selection::is_disabled_name(lower_name)
        || lower_name.ends_with(".gsa-disabled")
        || lower_name.starts_with("disabled.")
}

pub(crate) fn join_rel(parent: &str, name: &str) -> Option<String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return None;
    }
    if parent.is_empty() {
        Some(name.to_owned())
    } else {
        Some(format!("{parent}/{name}"))
    }
}

fn ends_with_segment(rel_lower: &str, suffix: &str) -> bool {
    rel_lower == suffix
        || (rel_lower.len() > suffix.len()
            && rel_lower.ends_with(suffix)
            && rel_lower.as_bytes()[rel_lower.len() - suffix.len() - 1] == b'/')
}

#[doc(hidden)]
pub fn is_pruned_asset_dir(rel_lower: &str, name_lower: &str) -> bool {
    if is_gsa_internal_dir(name_lower) {
        return true;
    }
    if matches!(
        name_lower,
        "streamingassets"
            | "shader_cache"
            | "shadercache"
            | "dxvk_state_cache"
            | ".git"
            | "movies"
            | "videos"
            | "cutscenes"
            | "audio"
            | "sounds"
            | "music"
            | "localization"
            | "locales"
    ) {
        return true;
    }
    ends_with_segment(rel_lower, "content/paks")
        || ends_with_segment(rel_lower, "content/movies")
        || ends_with_segment(rel_lower, "content/audio")
        || ends_with_segment(rel_lower, "content/sounds")
        || ends_with_segment(rel_lower, "data/textures")
        || ends_with_segment(rel_lower, "data/meshes")
        || ends_with_segment(rel_lower, "data/sound")
        || ends_with_segment(rel_lower, "data/sounds")
        || ends_with_segment(rel_lower, "data/video")
        || ends_with_segment(rel_lower, "data/videos")
        || ends_with_segment(rel_lower, "data/shaders")
        || ends_with_segment(rel_lower, "data/music")
        || ends_with_segment(rel_lower, "data/voice")
}

impl GameTreeIndex {
    pub(crate) fn build<H: Host>(
        host: &H,
        install_root: &Path,
        guard: Option<&Guard>,
        cancel: Option<&CancelToken>,
    ) -> Self {
        let mut index = Self {
            root: install_root.to_path_buf(),
            ..Default::default()
        };
        let mut pending = VecDeque::from([(install_root.to_path_buf(), String::new(), 0usize)]);
        let mut seen_files = BTreeSet::new();
        let mut seen_hints = BTreeSet::new();
        let mut dir_count = 0usize;
        let mut entry_count = 0usize;

        while let Some((abs_dir, rel_dir, depth)) = pending.pop_front() {
            if guard.is_some_and(|g| g.reason().is_some())
                || cancel.is_some_and(CancelToken::is_cancelled)
            {
                if index.first_issue.is_none() {
                    index.first_issue = Some(CollectionIssue::Cancelled);
                }
                break;
            }
            dir_count += 1;
            if dir_count > MAX_DIRS || entry_count > MAX_ENTRIES {
                index.truncated_by_count = true;
                if index.first_issue.is_none() {
                    index.first_issue = Some(CollectionIssue::SelectionLimit);
                }
                break;
            }
            let entries = match host.list(&abs_dir) {
                Ok(v) => v,
                Err(issue) => {
                    index.list_gaps.push(issue);
                    if index.first_issue.is_none() {
                        index.first_issue = Some(issue);
                    }
                    if matches!(issue, CollectionIssue::Cancelled | CollectionIssue::Limit) {
                        break;
                    }
                    continue;
                }
            };

            for entry in &entries {
                entry_count += 1;
                if entry.kind == Kind::Symlink || entry.kind == Kind::Other {
                    // Skip symlinks gracefully in the game tree rather than
                    // failing collection or traversing outside the installation.
                    continue;
                }
                let Some(name_str) = entry.name.to_str() else {
                    continue;
                };
                let lower = name_str.to_ascii_lowercase();
                if entry.kind == Kind::Directory {
                    if is_gsa_internal_dir(&lower) {
                        continue;
                    }
                    let Some(child_rel) = join_rel(&rel_dir, name_str) else {
                        continue;
                    };
                    let child_rel_lower = child_rel.to_ascii_lowercase();
                    if is_pruned_asset_dir(&child_rel_lower, &lower) {
                        continue;
                    }
                    if let Some(hint) = super::selection::anti_cheat_hint(&lower)
                        && seen_hints.insert(hint)
                    {
                        index.anti_cheat_hints.push(hint);
                    }
                    if depth < MAX_DEPTH {
                        pending.push_back((abs_dir.join(&entry.name), child_rel, depth + 1));
                    } else {
                        index.truncated_by_depth = true;
                        if index.first_issue.is_none() {
                            index.first_issue = Some(CollectionIssue::SelectionLimit);
                        }
                    }
                } else if entry.kind == Kind::File {
                    if is_disabled_name(&lower) {
                        continue;
                    }
                    if let Some(hint) = super::selection::anti_cheat_hint(&lower)
                        && seen_hints.insert(hint)
                    {
                        index.anti_cheat_hints.push(hint);
                    }
                    let path = abs_dir.join(&entry.name);
                    if seen_files.insert(path.clone()) {
                        index.files.push(path.clone());
                        if let Some(role) = super::selection::role(&lower) {
                            index.role_candidates.push((path, role));
                        }
                    }
                }
            }

            let indexed_entries = entries
                .into_iter()
                .map(|entry| IndexedEntry {
                    name: entry.name,
                    kind: entry.kind,
                })
                .collect();

            index.dirs.insert(
                rel_dir,
                IndexedDir {
                    abs_path: abs_dir,
                    entries: indexed_entries,
                },
            );
        }

        index.anti_cheat_hints.sort();
        index.files.sort();
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::test_fixtures::Memory;

    #[test]
    fn prunes_large_asset_dirs_while_walking_depth_8() {
        let mut host = Memory::default();
        host.put("/game/a/b/c/d/e/f/g/h/deep.exe", b"MZ");
        host.put("/game/Content/Paks/pakchunk0.pak", b"pak");
        host.put("/game/Data/Textures/huge.dds", b"dds");
        host.aliases
            .insert("/game/mod_link".into(), "/outside/mod".into());

        let index = GameTreeIndex::build(&host, Path::new("/game"), None, None);
        assert!(
            index
                .files
                .iter()
                .any(|p| p == Path::new("/game/a/b/c/d/e/f/g/h/deep.exe"))
        );
        assert!(
            !index
                .files
                .iter()
                .any(|p| p.to_string_lossy().contains("pakchunk0"))
        );
        assert!(
            !index
                .files
                .iter()
                .any(|p| p.to_string_lossy().contains("huge.dds"))
        );
        assert!(!index.truncated_by_depth);
        assert!(index.first_issue.is_none());
    }

    #[test]
    fn is_disabled_name_skips_remediation_disabled_files() {
        assert!(is_disabled_name("optiscaler.ini.disabled"));
        assert!(is_disabled_name("libxess.dll.disabled.2"));
        assert!(is_disabled_name("foo.gsa-disabled"));
        assert!(!is_disabled_name("optiscaler.ini"));
        assert!(!is_disabled_name("libxess.dll"));
    }
}
