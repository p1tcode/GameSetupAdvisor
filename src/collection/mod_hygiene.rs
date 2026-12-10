//! Read-only detection of leftover mod/proxy DLLs and injectors alongside anti-cheat markers.
use super::{
    adapters::{Collector, Configuration},
    io::{Entry, Host, Kind, ReadOnly},
    model::*,
    selection::{anti_cheat_hint, is_disabled_name, is_gsa_internal_dir},
};
use crate::{guard::Guard, model::SettingValue};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Component, Path, PathBuf},
};

const MAX_SCAN_DIRS: usize = 256;
const MAX_SCAN_ENTRIES: usize = 8192;
const MAX_SCAN_DEPTH: usize = 4;
const MAX_ARTIFACTS: usize = 64;

/// Validate a relative path label stored in reports or surfaced to UI/CLI.
/// Allows `/` as a relative path separator while rejecting absolute paths,
/// traversal segments, control characters, and shell/redaction sigils.
pub fn safe_relative_label(value: &str) -> Option<&str> {
    if value.is_empty()
        || value.len() > 256
        || value.starts_with('/')
        || value.ends_with('/')
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '$' | '\\' | '@' | '<' | '>'))
    {
        return None;
    }
    if value
        .split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
    {
        Some(value)
    } else {
        None
    }
}

fn rel_path_string(rel: &Path) -> Option<String> {
    if rel.as_os_str().is_empty() {
        return Some(String::new());
    }
    let mut parts = Vec::new();
    for comp in rel.components() {
        let Component::Normal(seg) = comp else {
            return None;
        };
        let seg_str = seg.to_str()?;
        parts.push(seg_str);
    }
    let joined = parts.join("/");
    safe_relative_label(&joined).map(str::to_owned)
}

fn join_rel(dir_rel: &str, name: &str) -> Option<String> {
    let joined = if dir_rel.is_empty() {
        name.to_owned()
    } else {
        format!("{dir_rel}/{name}")
    };
    safe_relative_label(&joined).map(str::to_owned)
}

fn is_proxy_dll(lower: &str) -> bool {
    matches!(
        lower,
        "dxgi.dll"
            | "d3d12.dll"
            | "d3d11.dll"
            | "d3d10.dll"
            | "d3d10core.dll"
            | "d3d9.dll"
            | "dinput8.dll"
            | "version.dll"
            | "winmm.dll"
            | "winhttp.dll"
    )
}

fn is_optiscaler_primary(lower: &str) -> bool {
    lower.starts_with("optiscaler")
        || matches!(
            lower,
            "dlss-enabler.dll"
                | "dlss-enabler-upscaler.dll"
                | "dlssg_to_fsr3_amd_is_better.dll"
                | "dlssg_to_fsr3_amd_is_better-3.0.dll"
        )
}

fn is_reshade_file(lower: &str) -> bool {
    matches!(
        lower,
        "reshade.ini"
            | "reshade64.dll"
            | "reshade32.dll"
            | "reshade.dll"
            | "reshade.log"
            | "reshade_presets.ini"
    )
}

fn is_fgmod_file(lower: &str) -> bool {
    matches!(
        lower,
        "fgmod" | "fgmod.sh" | "fgmod-remover.sh" | "fgmod-uninstaller.sh" | "fgmod.log"
    )
}

fn is_upscaler_dll(lower: &str) -> bool {
    lower.starts_with("amd_fidelityfx_") || lower.starts_with("libxess")
}

pub(crate) fn has_optiscaler_or_fgmod_indicator(config: &Configuration) -> bool {
    if config.chain.wrappers.contains(&Wrapper::GoverlayFgmod) {
        return true;
    }
    if config.tools.get("goverlay.GOVERLAY_OPTISCALER") == Some(&SettingValue::Boolean(true)) {
        return true;
    }
    if config.proton_configuration.iter().any(|d| {
        d.key == super::proton_config::Key::UseOptiscaler
            && !matches!(
                d.selection,
                super::pacing::Selection::Disabled | super::pacing::Selection::Bypassed
            )
            && d.value
                .as_deref()
                .and_then(super::proton_config::literal)
                .is_some_and(|v| !matches!(v, "0" | "false" | "False" | "FALSE" | "no" | "off"))
    }) {
        return true;
    }
    if let Some(decl) = config.tuning_declarations.get("PROTON_USE_OPTISCALER") {
        let enabled = match &decl.value {
            crate::advice::Value::Boolean(b) => *b,
            crate::advice::Value::Integer(n) => *n != 0,
            crate::advice::Value::Tokens(t) => !t.is_empty(),
            crate::advice::Value::Unknown => false,
        };
        if enabled {
            return true;
        }
    }
    false
}

fn explicit_exe_rel_dir<H: Host>(
    host: &H,
    install_root: &Path,
    executable: Option<&Path>,
) -> Option<String> {
    let exe = executable?;
    let parent = exe.parent()?;
    if let Ok(rel) = parent.strip_prefix(install_root) {
        return rel_path_string(rel);
    }
    if parent.is_relative() {
        return rel_path_string(parent);
    }
    let resolved_root = host.resolve_root(install_root).ok()?;
    let resolved_parent = host.resolve_root(parent).ok()?;
    let rel = resolved_parent.strip_prefix(&resolved_root).ok()?;
    rel_path_string(rel)
}

struct ScannedDir {
    abs_path: PathBuf,
    entries: Vec<Entry>,
}

struct ScanState {
    dirs: BTreeMap<String, ScannedDir>,
    anti_cheat_hints: Vec<AntiCheatHint>,
    gaps: Vec<(String, CollectionIssue)>,
}

fn scan_tree<H: Host>(host: &H, install_root: &Path, guard: Option<&Guard>) -> ScanState {
    let mut dirs = BTreeMap::new();
    let mut anti_cheat_hints = Vec::new();
    let mut gaps = Vec::new();
    let mut pending = VecDeque::from([(install_root.to_path_buf(), String::new(), 0usize)]);
    let mut dir_count = 0usize;
    let mut entry_count = 0usize;

    while let Some((abs_dir, rel_dir, depth)) = pending.pop_front() {
        if guard.is_some_and(|g| g.reason().is_some()) {
            break;
        }
        dir_count += 1;
        if dir_count > MAX_SCAN_DIRS || entry_count > MAX_SCAN_ENTRIES {
            gaps.push(("mod_hygiene".into(), CollectionIssue::SelectionLimit));
            break;
        }
        let entries = match host.list(&abs_dir) {
            Ok(v) => v,
            Err(issue) => {
                gaps.push(("mod_hygiene".into(), issue));
                continue;
            }
        };
        for entry in &entries {
            entry_count += 1;
            let Some(name_str) = entry.name.to_str() else {
                continue;
            };
            let lower = name_str.to_ascii_lowercase();
            if entry.kind == Kind::Directory && is_gsa_internal_dir(&lower) {
                continue;
            }
            if entry.kind == Kind::File && is_disabled_name(&lower) {
                continue;
            }
            if let Some(hint) = anti_cheat_hint(&lower)
                && !anti_cheat_hints.contains(&hint)
            {
                anti_cheat_hints.push(hint);
                anti_cheat_hints.sort();
            }
            if entry.kind == Kind::Directory
                && depth < MAX_SCAN_DEPTH
                && let Some(child_rel) = join_rel(&rel_dir, name_str)
            {
                pending.push_back((abs_dir.join(&entry.name), child_rel, depth + 1));
            }
        }
        dirs.insert(
            rel_dir,
            ScannedDir {
                abs_path: abs_dir,
                entries,
            },
        );
    }

    ScanState {
        dirs,
        anti_cheat_hints,
        gaps,
    }
}

fn evaluate_artifacts<H: Host>(
    host: &H,
    install_root: &Path,
    executable: Option<&Path>,
    launcher_mod_indicator: bool,
    scan: &mut ScanState,
    guard: Option<&Guard>,
) -> Vec<ModArtifact> {
    let mut exe_dirs = BTreeSet::new();
    exe_dirs.insert(String::new()); // Always inspect installation root.
    if let Some(explicit_dir) = explicit_exe_rel_dir(host, install_root, executable) {
        exe_dirs.insert(explicit_dir);
    }
    for (rel_dir, dir_data) in &scan.dirs {
        if dir_data.entries.iter().any(|entry| {
            entry.kind == Kind::File
                && entry
                    .name
                    .to_str()
                    .map(str::to_ascii_lowercase)
                    .is_some_and(|lower| !is_disabled_name(&lower) && lower.ends_with(".exe"))
        }) {
            exe_dirs.insert(rel_dir.clone());
        }
    }

    // Track candidates before deciding conditional items (nvngx.dll, reshade-shaders, InjectedUpscaler).
    let mut primary_artifacts = Vec::<ModArtifact>::new();
    let mut nvngx_candidates = Vec::<String>::new();
    let mut reshade_shader_dirs = Vec::<String>::new();
    let mut upscaler_candidates = Vec::<String>::new();
    let mut seen_paths = BTreeSet::<String>::new();

    let mut has_optiscaler_primary = false;
    let mut has_fgmod = false;
    let mut has_reshade_file = false;
    let mut has_foreign_mod_indicator = false;

    let mut push_artifact =
        |list: &mut Vec<ModArtifact>, kind: ModArtifactKind, rel: String, is_directory: bool| {
            if seen_paths.insert(rel.clone()) {
                list.push(ModArtifact {
                    kind,
                    relative_path: rel,
                    is_directory,
                });
            }
        };

    // Check fgmod across installation root and executable directories.
    for exe_dir in &exe_dirs {
        let Some(dir_data) = scan.dirs.get(exe_dir) else {
            continue;
        };
        for entry in &dir_data.entries {
            let Some(name_str) = entry.name.to_str() else {
                continue;
            };
            let lower = name_str.to_ascii_lowercase();
            if entry.kind == Kind::Directory {
                if !is_gsa_internal_dir(&lower)
                    && lower == "reshade-shaders"
                    && let Some(rel) = join_rel(exe_dir, name_str)
                {
                    reshade_shader_dirs.push(rel);
                }
                continue;
            }
            if entry.kind != Kind::File || is_disabled_name(&lower) {
                continue;
            }
            let Some(rel) = join_rel(exe_dir, name_str) else {
                scan.gaps
                    .push(("mod_hygiene".into(), CollectionIssue::UnsafePath));
                continue;
            };
            if is_fgmod_file(&lower) {
                has_fgmod = true;
                has_foreign_mod_indicator = true;
                push_artifact(&mut primary_artifacts, ModArtifactKind::Fgmod, rel, false);
            } else if is_optiscaler_primary(&lower) {
                has_optiscaler_primary = true;
                has_foreign_mod_indicator = true;
                push_artifact(
                    &mut primary_artifacts,
                    ModArtifactKind::OptiScaler,
                    rel,
                    false,
                );
            } else if lower == "nvngx.dll" {
                nvngx_candidates.push(rel);
            } else if is_reshade_file(&lower) {
                has_reshade_file = true;
                has_foreign_mod_indicator = true;
                push_artifact(&mut primary_artifacts, ModArtifactKind::ReShade, rel, false);
            } else if lower.ends_with(".asi") {
                has_foreign_mod_indicator = true;
                push_artifact(
                    &mut primary_artifacts,
                    ModArtifactKind::AsiInjector,
                    rel,
                    false,
                );
            } else if is_proxy_dll(&lower) {
                has_foreign_mod_indicator = true;
                push_artifact(
                    &mut primary_artifacts,
                    ModArtifactKind::ProxyDll,
                    rel,
                    false,
                );
            } else if is_upscaler_dll(&lower) {
                upscaler_candidates.push(rel);
            }
        }
    }

    // Check immediate plugins/ and scripts/ subdirectories inside each executable directory.
    let exe_dir_list: Vec<String> = exe_dirs.iter().cloned().collect();
    for exe_dir in exe_dir_list {
        let Some(parent_abs) = scan.dirs.get(&exe_dir).map(|d| d.abs_path.clone()) else {
            continue;
        };
        let subdir_names: Vec<std::ffi::OsString> = scan
            .dirs
            .get(&exe_dir)
            .map(|d| {
                d.entries
                    .iter()
                    .filter(|e| e.kind == Kind::Directory)
                    .filter(|e| {
                        e.name.to_str().is_some_and(|s| {
                            let l = s.to_ascii_lowercase();
                            l == "plugins" || l == "scripts"
                        })
                    })
                    .map(|e| e.name.clone())
                    .collect()
            })
            .unwrap_or_default();

        for sub_name in subdir_names {
            if guard.is_some_and(|g| g.reason().is_some()) {
                break;
            }
            let Some(sub_str) = sub_name.to_str() else {
                continue;
            };
            let Some(sub_rel) = join_rel(&exe_dir, sub_str) else {
                continue;
            };
            let listed = if let Some(cached) = scan.dirs.get(&sub_rel) {
                cached
                    .entries
                    .iter()
                    .filter(|e| e.kind == Kind::File)
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>()
            } else {
                match host.list(&parent_abs.join(&sub_name)) {
                    Ok(entries) => entries
                        .into_iter()
                        .filter(|e| e.kind == Kind::File)
                        .map(|e| e.name)
                        .collect(),
                    Err(issue) => {
                        scan.gaps.push(("mod_hygiene".into(), issue));
                        Vec::new()
                    }
                }
            };
            for file_name in listed {
                let Some(file_str) = file_name.to_str() else {
                    continue;
                };
                let lower = file_str.to_ascii_lowercase();
                if is_disabled_name(&lower) {
                    continue;
                }
                if lower.ends_with(".asi") || lower.starts_with("ultimate-asi-loader") {
                    if let Some(rel) = join_rel(&sub_rel, file_str) {
                        has_foreign_mod_indicator = true;
                        push_artifact(
                            &mut primary_artifacts,
                            ModArtifactKind::AsiInjector,
                            rel,
                            false,
                        );
                    } else {
                        scan.gaps
                            .push(("mod_hygiene".into(), CollectionIssue::UnsafePath));
                    }
                }
            }
        }
    }

    if has_optiscaler_primary || has_fgmod {
        for rel in nvngx_candidates {
            has_foreign_mod_indicator = true;
            push_artifact(
                &mut primary_artifacts,
                ModArtifactKind::OptiScaler,
                rel,
                false,
            );
        }
    }

    if has_reshade_file {
        for rel in reshade_shader_dirs {
            push_artifact(&mut primary_artifacts, ModArtifactKind::ReShade, rel, true);
        }
    }

    if has_foreign_mod_indicator || launcher_mod_indicator {
        for rel in upscaler_candidates {
            push_artifact(
                &mut primary_artifacts,
                ModArtifactKind::InjectedUpscaler,
                rel,
                false,
            );
        }
    }

    primary_artifacts.sort_by(|a, b| {
        a.relative_path
            .cmp(&b.relative_path)
            .then(a.kind.cmp(&b.kind))
    });
    primary_artifacts.truncate(MAX_ARTIFACTS);
    primary_artifacts
}

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
    guard: &Guard,
) {
    if config.native_scope() || config.anti_cheat_hints.is_empty() || guard.reason().is_some() {
        config.mod_hygiene = None;
        return;
    }

    let mut scan = scan_tree(c.host, &game.installation, Some(guard));
    let launcher_mod_indicator = has_optiscaler_or_fgmod_indicator(config);
    let artifacts = evaluate_artifacts(
        c.host,
        &game.installation,
        game.executable.as_deref(),
        launcher_mod_indicator,
        &mut scan,
        Some(guard),
    );
    for (source, issue) in scan.gaps {
        gap(&mut c.gaps, Area::Game, &source, issue);
    }

    if artifacts.is_empty() {
        config.mod_hygiene = None;
    } else {
        let mut engines = config.anti_cheat_hints.clone();
        engines.sort();
        engines.dedup();
        config.mod_hygiene = Some(ModHygieneReport {
            conflict_detected: true,
            anti_cheat_engines: engines,
            artifacts,
        });
    }
}

/// Read-only scan used by user-triggered remediation after the guard preflight
/// has verified the game is not running (allowing `HostVisibility` in sandboxes).
pub(crate) fn scan_for_remediation(
    install_root: &Path,
    executable: Option<&Path>,
    launcher_mod_indicator: bool,
) -> Option<ModHygieneReport> {
    let host = ReadOnly::new(None);
    let mut scan = scan_tree(&host, install_root, None);
    if scan.anti_cheat_hints.is_empty() {
        return None;
    }
    let artifacts = evaluate_artifacts(
        &host,
        install_root,
        executable,
        launcher_mod_indicator,
        &mut scan,
        None,
    );
    if artifacts.is_empty() {
        None
    } else {
        Some(ModHygieneReport {
            conflict_detected: true,
            anti_cheat_engines: scan.anti_cheat_hints,
            artifacts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::discovery::Paths;
    use crate::collection::io::ReadOnly;
    use crate::guard::test_guard;

    fn make_game(root: &Path, exe: Option<PathBuf>) -> Game {
        Game {
            key: "steam-native-12345-0123456789ab".into(),
            title: "Test Game".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Auto,
                detected: true,
                format: "steam".into(),
            },
            installation: root.to_path_buf(),
            launcher_root: PathBuf::new(),
            config_root: PathBuf::new(),
            index: PathBuf::new(),
            local_id: "12345".into(),
            executable: exe,
            build: None,
            support_tool: false,
            library_index: None,
        }
    }

    fn run_collect(
        root: &Path,
        exe: Option<PathBuf>,
        hints: Vec<AntiCheatHint>,
        launcher_mod: bool,
    ) -> (Option<ModHygieneReport>, Vec<Gap>) {
        let paths = Paths {
            home: root.to_path_buf(),
            config: root.to_path_buf(),
            data: root.to_path_buf(),
            sys: root.to_path_buf(),
            proc: root.to_path_buf(),
            share: root.to_path_buf(),
            etc: root.to_path_buf(),
        };
        let guard = test_guard(None);
        let host = ReadOnly::new(Some(&guard));
        let mut c = Collector::with_paths(&host, &paths, "steam-native-12345-0123456789ab");
        let game = make_game(root, exe);
        let mut config = Configuration {
            anti_cheat_hints: hints,
            ..Default::default()
        };
        if launcher_mod {
            config.chain.wrappers.push(Wrapper::GoverlayFgmod);
        }
        collect(&mut c, &game, &mut config, &guard);
        let _ = guard.finish(false);
        (config.mod_hygiene, c.gaps)
    }

    #[test]
    fn clean_anticheat_game_with_stock_dlls_produces_no_hygiene_report() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("EasyAntiCheat")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64")).unwrap();
        std::fs::write(root.join("Binaries/Win64/Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/dbghelp.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/xinput1_3.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/bink2w64.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/libxess.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/amd_fidelityfx_dx12.dll"), b"MZ").unwrap();
        // Orphaned reshade-shaders without ReShade DLL/INI must not trigger.
        std::fs::create_dir_all(root.join("Binaries/Win64/reshade-shaders")).unwrap();
        // Disabled and quarantined artifacts must be ignored.
        std::fs::write(root.join("Binaries/Win64/dxgi.dll.disabled"), b"MZ").unwrap();
        std::fs::create_dir_all(root.join(".gsa-quarantine")).unwrap();
        std::fs::write(root.join(".gsa-quarantine/dxgi.dll"), b"MZ").unwrap();

        let (report, gaps) = run_collect(root, None, vec![AntiCheatHint::EasyAntiCheat], false);
        assert!(
            report.is_none(),
            "clean AC game must keep mod_hygiene = None"
        );
        assert!(gaps.is_empty());
    }

    #[test]
    fn anticheat_with_proxy_optiscaler_asi_reshade_fgmod_and_injected_upscalers_triggers() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("BattlEye")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64/plugins")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64/reshade-shaders")).unwrap();
        std::fs::write(root.join("Binaries/Win64/Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/dxgi.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/OptiScaler.ini"), b"[OptiScaler]").unwrap();
        std::fs::write(root.join("Binaries/Win64/nvngx.dll"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/ReShade.ini"), b"[GENERAL]").unwrap();
        std::fs::write(root.join("Binaries/Win64/plugins/mod.asi"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/libxess.dll"), b"MZ").unwrap();
        std::fs::write(root.join("fgmod.sh"), b"#!/bin/sh").unwrap();

        let (report, _) = run_collect(root, None, vec![AntiCheatHint::BattlEye], false);
        let hygiene = report.expect("expected ModHygieneReport");
        assert!(hygiene.conflict_detected);
        assert_eq!(hygiene.anti_cheat_engines, vec![AntiCheatHint::BattlEye]);
        let paths: Vec<_> = hygiene
            .artifacts
            .iter()
            .map(|a| (a.relative_path.as_str(), a.kind, a.is_directory))
            .collect();
        assert!(paths.contains(&("Binaries/Win64/dxgi.dll", ModArtifactKind::ProxyDll, false)));
        assert!(paths.contains(&(
            "Binaries/Win64/OptiScaler.ini",
            ModArtifactKind::OptiScaler,
            false
        )));
        assert!(paths.contains(&(
            "Binaries/Win64/nvngx.dll",
            ModArtifactKind::OptiScaler,
            false
        )));
        assert!(paths.contains(&(
            "Binaries/Win64/ReShade.ini",
            ModArtifactKind::ReShade,
            false
        )));
        assert!(paths.contains(&(
            "Binaries/Win64/reshade-shaders",
            ModArtifactKind::ReShade,
            true
        )));
        assert!(paths.contains(&(
            "Binaries/Win64/plugins/mod.asi",
            ModArtifactKind::AsiInjector,
            false
        )));
        assert!(paths.contains(&(
            "Binaries/Win64/libxess.dll",
            ModArtifactKind::InjectedUpscaler,
            false
        )));
        assert!(paths.contains(&("fgmod.sh", ModArtifactKind::Fgmod, false)));
    }

    #[test]
    fn launcher_optiscaler_triggers_injected_upscaler_even_without_proxy_dll() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("EasyAntiCheat")).unwrap();
        std::fs::write(root.join("Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("amd_fidelityfx_dx12.dll"), b"MZ").unwrap();

        let (report, _) = run_collect(root, None, vec![AntiCheatHint::EasyAntiCheat], true);
        let hygiene = report.expect("launcher indicator should trigger InjectedUpscaler");
        assert_eq!(hygiene.artifacts.len(), 1);
        assert_eq!(hygiene.artifacts[0].kind, ModArtifactKind::InjectedUpscaler);
        assert_eq!(
            hygiene.artifacts[0].relative_path,
            "amd_fidelityfx_dx12.dll"
        );
    }

    #[test]
    fn safe_relative_label_validates_strictly() {
        assert_eq!(safe_relative_label("dxgi.dll"), Some("dxgi.dll"));
        assert_eq!(
            safe_relative_label("Binaries/Win64/plugins/mod.asi"),
            Some("Binaries/Win64/plugins/mod.asi")
        );
        assert!(safe_relative_label("").is_none());
        assert!(safe_relative_label("/abs/dxgi.dll").is_none());
        assert!(safe_relative_label("../dxgi.dll").is_none());
        assert!(safe_relative_label("a/../dxgi.dll").is_none());
        assert!(safe_relative_label("a/./dxgi.dll").is_none());
        assert!(safe_relative_label("a\\dxgi.dll").is_none());
        assert!(safe_relative_label("$HOME/dxgi.dll").is_none());
        assert!(safe_relative_label("a<script>").is_none());
        assert!(safe_relative_label("a\0b").is_none());
    }
}
