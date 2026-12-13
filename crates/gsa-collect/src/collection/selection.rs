use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::*,
};
use crate::guard::Guard;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "dxgi.dll" | "d3d9.dll" | "d3d10core.dll" | "d3d11.dll" => "graphics_wrapper",
        "d3d12.dll" | "d3d12core.dll" => "d3d12_component",
        "nvngx_dlss.dll" | "nvngx_dlssg.dll" | "nvngx_dlssd.dll" => "dlss_component",
        "libxess.dll" | "libxess_fg.dll" => "xess_component",
        "amd_fidelityfx_dx12.dll"
        | "amd_fidelityfx_vk.dll"
        | "amd_fidelityfx_upscaler_dx12.dll"
        | "amd_fidelityfx_framegeneration_dx12.dll" => "fsr31_component",
        "amd_fidelityfx_dx12_x64.dll"
        | "ffx_fsr2_api_dx12_x64.dll"
        | "ffx_fsr3upscaler_x64.dll"
        | "ffx_fsr3_x64.dll" => "fsr_component",
        "sl.dlss.dll" | "sl.dlss_g.dll" => "streamline_component",
        "sl.interposer.dll" | "sl.reflex.dll" => "streamline_reflex_component",
        "nvapi64.dll" | "nvapi.dll" => "nvapi_component",
        _ if name.ends_with(".exe") => "executable",
        _ => return None,
    })
}

type Candidate = (Area, PathBuf, PathBuf, String);

pub(crate) fn is_disabled_name(lower_name: &str) -> bool {
    lower_name.ends_with(".disabled")
        || lower_name
            .rsplit_once(".disabled.")
            .is_some_and(|(_, suffix)| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
}

pub(crate) fn is_gsa_internal_dir(lower_name: &str) -> bool {
    lower_name == ".gsa-quarantine" || lower_name.starts_with(".gsa-")
}

pub(crate) fn anti_cheat_hint(lower_name: &str) -> Option<AntiCheatHint> {
    if lower_name == "easyanticheat"
        || lower_name == "easyanticheat_eos"
        || lower_name.starts_with("easyanticheat_")
        || lower_name.starts_with("easyanticheat.")
        || lower_name == "start_protected_game.exe"
    {
        Some(AntiCheatHint::EasyAntiCheat)
    } else if lower_name == "battleye"
        || lower_name.starts_with("beclient")
        || lower_name.starts_with("beservice")
    {
        Some(AntiCheatHint::BattlEye)
    } else if lower_name == "gameguard"
        || lower_name.starts_with("gameguard.")
        || lower_name == "gamemon.des"
        || lower_name == "gamemon64.des"
        || lower_name.starts_with("npgg")
    {
        Some(AntiCheatHint::GameGuard)
    } else if lower_name == "anti-cheatexpert"
        || lower_name == "anticheatexpert"
        || lower_name.starts_with("ace-base")
        || lower_name.starts_with("ace-game")
        || lower_name.starts_with("ace-drv")
        || lower_name == "sguard64.exe"
        || lower_name == "sguardsvc64.exe"
        || lower_name == "ace_loader.dll"
    {
        Some(AntiCheatHint::Ace)
    } else if lower_name == "vac"
        || lower_name.starts_with("vac_")
        || lower_name == "vac.dll"
        || lower_name == "vac64.dll"
    {
        Some(AntiCheatHint::Vac)
    } else if lower_name == "denuvo-anti-cheat"
        || lower_name == "denuvo_anti_cheat"
        || lower_name == "denuvo_anticheat"
        || lower_name.starts_with("denuvo-anti-cheat.")
        || lower_name.starts_with("denuvo_anti_cheat.")
        || lower_name.starts_with("denuvo_anticheat.")
        || lower_name.starts_with("denuvo-anticheat")
    {
        Some(AntiCheatHint::DenuvoAntiCheat)
    } else {
        None
    }
}

fn prioritize(candidates: &mut [Candidate], executable: Option<&Path>) {
    candidates.sort_by_key(|(_, _, path, role)| {
        (
            Some(path.as_path()) != executable,
            match role.as_str() {
                "nvapi_component" => 0,
                "executable" => 1,
                "d3d12_component" => 2,
                "dlss_component"
                | "fsr31_component"
                | "fsr_component"
                | "xess_component"
                | "streamline_component"
                | "streamline_reflex_component" => 3,
                _ => 4,
            },
            path.clone(),
        )
    });
}

fn component_selection(mut components: Vec<Candidate>) -> (Vec<Candidate>, bool) {
    prioritize(&mut components, None);
    let overflow = components.split_off(components.len().min(6));
    let total = components.len() + overflow.len();
    // Preserve the existing NVAPI/D3D12 budget. Reserve four additional wrapper
    // slots across directories so one architecture cannot exclude all DXVK files.
    // Directory names are selection hints only, never proof of PE architecture.
    let mut directories: BTreeMap<PathBuf, Vec<Candidate>> = BTreeMap::new();
    for candidate in overflow {
        if candidate.3 == "graphics_wrapper"
            && let Some(parent) = candidate.2.parent()
        {
            directories
                .entry(parent.to_owned())
                .or_default()
                .push(candidate);
        }
    }
    for group in directories.values_mut() {
        group.sort_by_key(|c| {
            (
                match c
                    .2
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref()
                {
                    Some("d3d11.dll") => 0,
                    Some("dxgi.dll") => 1,
                    Some("d3d9.dll") => 2,
                    _ => 3,
                },
                c.2.clone(),
            )
        });
    }
    let mut remaining = 4;
    for index in 0..4 {
        for group in directories.values() {
            if remaining == 0 {
                break;
            }
            if let Some(candidate) = group.get(index) {
                components.push(candidate.clone());
                remaining -= 1;
            }
        }
    }
    let truncated = components.len() < total;
    (components, truncated)
}

#[derive(Debug, Clone)]
pub(crate) struct CachedRunnerBinaries {
    pub binaries: Vec<Binary>,
    pub gaps: Vec<(Area, String, CollectionIssue)>,
}

pub(crate) fn runner_dir_mtime_key(root: &Path) -> Option<u128> {
    std::fs::metadata(root)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
}

#[doc(hidden)]
pub fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
    guard: &Guard,
) -> Vec<Binary> {
    let game_tree = if config.native_scope() {
        super::game_tree::GameTreeIndex::default()
    } else {
        super::game_tree::GameTreeIndex::build(c.host, &game.installation, Some(guard), None)
    };
    collect_with_index(c, game, config, guard, &game_tree, None)
}

pub(crate) type RunnerCacheGet<'a> =
    &'a mut dyn FnMut(&Path, Option<&str>) -> Option<CachedRunnerBinaries>;
pub(crate) type RunnerCachePut<'a> = &'a mut dyn FnMut(&Path, Option<&str>, CachedRunnerBinaries);

#[allow(dead_code)]
pub(crate) fn collect_with_index<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
    guard: &Guard,
    game_tree: &super::game_tree::GameTreeIndex,
    runner_cache: Option<RunnerCacheGet<'_>>,
) -> Vec<Binary> {
    let mut runner_cache_store: Option<RunnerCachePut<'_>> = None;
    collect_with_index_and_store(
        c,
        game,
        config,
        guard,
        game_tree,
        runner_cache,
        &mut runner_cache_store,
    )
}

pub(crate) fn collect_with_index_and_store<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
    guard: &Guard,
    game_tree: &super::game_tree::GameTreeIndex,
    runner_cache_get: Option<RunnerCacheGet<'_>>,
    runner_cache_put: &mut Option<RunnerCachePut<'_>>,
) -> Vec<Binary> {
    collect_with_index_and_deadline(
        c,
        game,
        config,
        guard,
        game_tree,
        runner_cache_get,
        runner_cache_put,
        Duration::from_secs(60),
    )
}

#[allow(clippy::too_many_arguments)]
fn collect_with_index_and_deadline<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
    guard: &Guard,
    game_tree: &super::game_tree::GameTreeIndex,
    mut runner_cache_get: Option<RunnerCacheGet<'_>>,
    runner_cache_put: &mut Option<RunnerCachePut<'_>>,
    deadline: Duration,
) -> Vec<Binary> {
    if config.native_scope() {
        // Select by configured platform, not by stray Windows DLLs in a Linux
        // installation. ELF and script inspection have no implemented worker yet.
        gap(
            &mut c.gaps,
            Area::Game,
            "native_elf_and_script_inspection",
            CollectionIssue::NotCollected,
        );
        return Vec::new();
    }
    let started = Instant::now();
    let mut candidates = Vec::<Candidate>::new();
    let mut seen = BTreeSet::new();

    for &issue in &game_tree.list_gaps {
        gap(&mut c.gaps, Area::Game, "binary_search", issue);
    }
    if game_tree.truncated_by_count {
        gap(
            &mut c.gaps,
            Area::Game,
            "binary_search",
            CollectionIssue::SelectionLimit,
        );
    }
    if game_tree.truncated_by_depth {
        gap(
            &mut c.gaps,
            Area::Game,
            "binary_search_depth",
            CollectionIssue::SelectionLimit,
        );
    }
    for &hint in &game_tree.anti_cheat_hints {
        if !config.anti_cheat_hints.contains(&hint) {
            config.anti_cheat_hints.push(hint);
        }
    }
    config.anti_cheat_hints.sort();
    for (path, role_name) in &game_tree.role_candidates {
        if guard.reason().is_some() {
            break;
        }
        if seen.insert(path.clone()) {
            candidates.push((
                Area::Game,
                game.installation.clone(),
                path.clone(),
                (*role_name).into(),
            ));
        }
    }
    // Selected executable first, then NVAPI, other executables and components.
    prioritize(&mut candidates, game.executable.as_deref());
    if candidates.len() > 20 {
        gap(
            &mut c.gaps,
            Area::Game,
            "binary_candidates",
            CollectionIssue::SelectionLimit,
        );
        candidates.truncate(20);
    }

    let runner_subdirs: &[&str] = &[
        "files/lib/wine/nvapi/i386-windows",
        "files/lib/wine/nvapi/x86_64-windows",
        "files/lib/wine/dxvk/i386-windows",
        "files/lib/wine/dxvk/x86_64-windows",
        "files/lib/wine/vkd3d-proton/i386-windows",
        "files/lib/wine/vkd3d-proton/x86_64-windows",
        "files/lib64/wine/nvapi",
        "files/lib/wine/nvapi",
        "files/lib64/wine/dxvk",
        "files/lib64/wine/vkd3d-proton",
        "files/lib/wine/dxvk",
        "files/lib/wine/vkd3d-proton",
    ];
    let prefix_subdirs: &[&str] = &["drive_c/windows/system32", "drive_c/windows/syswow64"];

    // Collect Area::Prefix as usual.
    let mut collect_component_candidates =
        |area: Area,
         root: &Path,
         subdirs: &[&str],
         out: &mut Vec<Candidate>,
         local_gaps: &mut Vec<(Area, String, CollectionIssue)>| {
            let mut components = Vec::new();
            let mut missing_directories = 0;
            for subdir in subdirs {
                if guard.reason().is_some() {
                    break;
                }
                let directory = root.join(subdir);
                let entries = match c.host.list(&directory) {
                    Ok(v) => v,
                    Err(CollectionIssue::Missing) => {
                        missing_directories += 1;
                        continue;
                    }
                    Err(issue) => {
                        local_gaps.push((area, "component_directory".into(), issue));
                        continue;
                    }
                };
                for entry in entries {
                    let path = directory.join(&entry.name);
                    if entry.kind == Kind::File
                        && let Some(role) = entry
                            .name
                            .to_str()
                            .and_then(|s| role(&s.to_ascii_lowercase()))
                        && role != "executable"
                        && seen.insert(path.clone())
                    {
                        components.push((area, root.to_owned(), path, role.into()));
                    }
                }
            }
            if missing_directories == subdirs.len() {
                local_gaps.push((area, "component_directory".into(), CollectionIssue::Missing));
            }
            let (components, truncated) = component_selection(components);
            if truncated {
                local_gaps.push((
                    area,
                    "binary_candidates".into(),
                    CollectionIssue::SelectionLimit,
                ));
            }
            out.extend(components);
        };

    // Prefix area:
    match config.prefix.as_ref() {
        None => gap(
            &mut c.gaps,
            Area::Prefix,
            "component_root",
            CollectionIssue::NotCollected,
        ),
        Some(prefix_root) => match c.host.resolve_root(prefix_root) {
            Err(issue) => gap(&mut c.gaps, Area::Prefix, "component_root", issue),
            Ok(resolved_prefix) => {
                let mut local_gaps = Vec::new();
                collect_component_candidates(
                    Area::Prefix,
                    &resolved_prefix,
                    prefix_subdirs,
                    &mut candidates,
                    &mut local_gaps,
                );
                for (area, source, issue) in local_gaps {
                    gap(&mut c.gaps, area, &source, issue);
                }
            }
        },
    }

    // Check Runner area via HostSnapshot cache if available, otherwise collect & optionally populate cache.
    let script_revision: Option<String> = config
        .profile
        .runner_script
        .as_ref()
        .and_then(|s| s.revision.as_ref().map(|r| r.as_str().to_owned()));
    let mut cached_runner_hit: Option<CachedRunnerBinaries> = None;
    let mut runner_cache_key: Option<(PathBuf, Option<String>)> = None;
    let mut runner_gaps_for_cache = Vec::new();
    match config.runner.as_ref() {
        None => gap(
            &mut c.gaps,
            Area::Runner,
            "component_root",
            CollectionIssue::NotCollected,
        ),
        Some(runner_root) => match c.host.resolve_root(runner_root) {
            Err(issue) => gap(&mut c.gaps, Area::Runner, "component_root", issue),
            Ok(resolved_runner) => {
                if let Some(getter) = runner_cache_get.as_mut()
                    && let Some(hit) = getter(&resolved_runner, script_revision.as_deref())
                {
                    cached_runner_hit = Some(hit);
                } else {
                    if runner_cache_put.is_some() {
                        runner_cache_key = Some((resolved_runner.clone(), script_revision.clone()));
                    }
                    let mut local_gaps = Vec::new();
                    collect_component_candidates(
                        Area::Runner,
                        &resolved_runner,
                        runner_subdirs,
                        &mut candidates,
                        &mut local_gaps,
                    );
                    for (area, source, issue) in &local_gaps {
                        gap(&mut c.gaps, *area, source, *issue);
                    }
                    runner_gaps_for_cache = local_gaps;
                    if let Some(script) = &config.profile.runner_script
                        && let Ok(catalog) = crate::catalog::Catalog::builtin()
                    {
                        for reference in catalog
                            .runner_artifacts
                            .iter()
                            .filter(|r| script.revision.as_ref() == Some(&r.runner_revision))
                            .take(1)
                        {
                            for file in &reference.files {
                                let path = resolved_runner.join(&file.relative);
                                if seen.insert(path.clone()) {
                                    let role = if file.relative.ends_with("/d3d12core.dll") {
                                        "low_latency_d3d12core"
                                    } else {
                                        "low_latency_d3d12"
                                    };
                                    candidates.push((
                                        Area::Runner,
                                        resolved_runner.clone(),
                                        path,
                                        role.into(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        },
    }

    let mut result = Vec::new();
    let mut runner_results_for_cache = Vec::new();
    let mut hit_deadline = false;
    for (area, root, path, role) in candidates {
        if guard.reason().is_some() {
            break;
        }
        if started.elapsed() > deadline {
            hit_deadline = true;
            gap(
                &mut c.gaps,
                area,
                "binary_collection_deadline",
                CollectionIssue::Limit,
            );
            break;
        }
        let Ok(relative) = path.strip_prefix(&root) else {
            continue;
        };
        let binary = Binary {
            area,
            role,
            result: crate::inspection::collect_file(
                &root,
                Path::new(relative),
                guard,
                result.len() as u32 + 1,
            ),
        };
        if area == Area::Runner {
            runner_results_for_cache.push(binary.clone());
        }
        result.push(binary);
    }

    if let Some(hit) = cached_runner_hit {
        for (area, source, issue) in hit.gaps {
            gap(&mut c.gaps, area, &source, issue);
        }
        for mut binary in hit.binaries {
            binary.result.slot = result.len() as u32 + 1;
            result.push(binary);
        }
    } else if let Some((resolved_runner, rev)) = runner_cache_key
        && let Some(putter) = runner_cache_put.as_mut()
        && guard.reason().is_none()
        && !hit_deadline
    {
        putter(
            &resolved_runner,
            rev.as_deref(),
            CachedRunnerBinaries {
                binaries: runner_results_for_cache,
                gaps: runner_gaps_for_cache,
            },
        );
    }

    if result.is_empty() {
        gap(
            &mut c.gaps,
            Area::Game,
            "binary_candidates",
            CollectionIssue::Missing,
        );
    }
    gap(
        &mut c.gaps,
        Area::Runner,
        "binary_revision_and_effective_copy",
        CollectionIssue::ComponentIdentityUnknown,
    );
    c.gaps
        .sort_by(|a, b| (a.area, &a.source, a.issue).cmp(&(b.area, &b.source, b.issue)));
    c.gaps
        .dedup_by(|a, b| a.area == b.area && a.source == b.source && a.issue == b.issue);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_wrappers_keep_reserved_slots_across_architectures() {
        let mut input = Vec::new();
        for directory in ["system32", "syswow64"] {
            for name in [
                "nvapi.dll",
                "nvapi64.dll",
                "d3d12.dll",
                "d3d12core.dll",
                "d3d11.dll",
                "dxgi.dll",
                "d3d9.dll",
                "d3d10core.dll",
            ] {
                input.push((
                    Area::Prefix,
                    "/prefix".into(),
                    format!("/prefix/{directory}/{name}").into(),
                    role(name).unwrap().into(),
                ));
            }
        }
        let (selected, truncated) = component_selection(input.clone());
        assert!(truncated);
        assert_eq!(selected.len(), 10);
        assert_eq!(
            selected.iter().filter(|c| c.3 == "nvapi_component").count(),
            4
        );
        for directory in ["system32", "syswow64"] {
            for file in ["d3d11.dll", "dxgi.dll"] {
                assert!(
                    selected
                        .iter()
                        .any(|c| c.2 == Path::new(&format!("/prefix/{directory}/{file}")))
                );
            }
        }
        assert_eq!(
            selected.iter().map(|c| &c.2).collect::<BTreeSet<_>>().len(),
            selected.len()
        );
        input.reverse();
        assert_eq!(component_selection(input).0, selected);
        for count in 0..=6 {
            let subset = selected[..count].to_vec();
            let (actual, truncated) = component_selection(subset);
            assert!(!truncated);
            assert_eq!(actual.len(), count);
        }
    }
    #[test]
    fn limits_preserve_selected_executable_and_nvapi_across_architectures() {
        let mut game: Vec<Candidate> = (0..30)
            .map(|i| {
                (
                    Area::Game,
                    "/game".into(),
                    format!("/game/{i}.exe").into(),
                    "executable".into(),
                )
            })
            .collect();
        game.push((
            Area::Game,
            "/game".into(),
            "/game/nvapi64.dll".into(),
            "nvapi_component".into(),
        ));
        prioritize(&mut game, Some(Path::new("/game/29.exe")));
        game.truncate(20);
        assert_eq!(game[0].2, Path::new("/game/29.exe"));
        assert_eq!(game[1].3, "nvapi_component");
        let mut prefix = Vec::new();
        for directory in ["system32", "syswow64"] {
            for name in [
                "d3d9.dll",
                "d3d10core.dll",
                "d3d11.dll",
                "d3d12.dll",
                "d3d12core.dll",
                "dxgi.dll",
                "nvapi.dll",
                "nvapi64.dll",
            ] {
                prefix.push((
                    Area::Prefix,
                    "/prefix".into(),
                    format!("/prefix/{directory}/{name}").into(),
                    role(name).unwrap().into(),
                ));
            }
        }
        prioritize(&mut prefix, None);
        prefix.truncate(6);
        assert_eq!(
            prefix.iter().filter(|c| c.3 == "nvapi_component").count(),
            4
        );
        assert!(prefix.iter().any(|c| c.2.starts_with("/prefix/syswow64")));
    }

    #[test]
    fn roles_split_fsr31_vs_legacy_and_streamline_dlss_vs_reflex_plus_expanded_anticheat() {
        assert_eq!(role("amd_fidelityfx_dx12.dll"), Some("fsr31_component"));
        assert_eq!(role("amd_fidelityfx_vk.dll"), Some("fsr31_component"));
        assert_eq!(
            role("amd_fidelityfx_upscaler_dx12.dll"),
            Some("fsr31_component")
        );
        assert_eq!(role("ffx_fsr2_api_dx12_x64.dll"), Some("fsr_component"));
        assert_eq!(role("ffx_fsr3upscaler_x64.dll"), Some("fsr_component"));
        assert_eq!(role("sl.dlss.dll"), Some("streamline_component"));
        assert_eq!(role("sl.dlss_g.dll"), Some("streamline_component"));
        assert_eq!(
            role("sl.interposer.dll"),
            Some("streamline_reflex_component")
        );
        assert_eq!(role("sl.reflex.dll"), Some("streamline_reflex_component"));

        assert_eq!(anti_cheat_hint("gameguard"), Some(AntiCheatHint::GameGuard));
        assert_eq!(
            anti_cheat_hint("gamemon64.des"),
            Some(AntiCheatHint::GameGuard)
        );
        assert_eq!(anti_cheat_hint("sguard64.exe"), Some(AntiCheatHint::Ace));
        assert_eq!(anti_cheat_hint("vac"), Some(AntiCheatHint::Vac));
        assert_eq!(
            anti_cheat_hint("denuvo-anti-cheat.sys"),
            Some(AntiCheatHint::DenuvoAntiCheat)
        );
        // Plain DRM/Steam DLLs must never trigger false positives.
        assert_eq!(anti_cheat_hint("steam_api64.dll"), None);
        assert_eq!(anti_cheat_hint("denuvo.dll"), None);
    }

    #[test]
    fn deadline_interruption_does_not_poison_runner_cache() {
        use crate::collection::test_fixtures::{Memory, paths};

        let mut host = Memory::default();
        let runner_root = PathBuf::from("/fixture/runner");
        host.put(
            runner_root.join("files/lib/wine/dxvk/x86_64-windows/d3d11.dll"),
            b"MZ",
        );
        let game_root = PathBuf::from("/fixture/game");
        host.put(game_root.join("Game.exe"), b"MZ");

        let game = Game {
            key: "steam-native-730-0123456789ab".into(),
            title: "Demo".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "keyvalues".into(),
            },
            installation: game_root.clone(),
            launcher_root: "/fixture/steam".into(),
            config_root: "/fixture/steam".into(),
            index: "/fixture/steam/appmanifest_730.acf".into(),
            local_id: "730".into(),
            executable: Some(game_root.join("Game.exe")),
            build: None,
            support_tool: false,
            library_index: None,
        };
        let mut config = Configuration::default();
        config.execution.platform = LaunchPlatform::Windows;
        config.runner = Some(runner_root.clone());

        let guard = Guard::start(&game_root);
        let game_tree =
            super::super::game_tree::GameTreeIndex::build(&host, &game_root, Some(&guard), None);

        let cached_entries = std::cell::RefCell::new(BTreeMap::new());
        let mut putter = |root: &Path, rev: Option<&str>, entry: CachedRunnerBinaries| {
            cached_entries
                .borrow_mut()
                .insert((root.to_path_buf(), rev.map(str::to_owned)), entry);
        };
        let mut put_opt: Option<RunnerCachePut<'_>> = Some(&mut putter);

        // With Duration::ZERO deadline, inspection hits the deadline and must NOT cache partial runner data.
        let mut c = Collector::with_paths(&host, &paths(), &game.key);
        let _ = collect_with_index_and_deadline(
            &mut c,
            &game,
            &mut config,
            &guard,
            &game_tree,
            None,
            &mut put_opt,
            Duration::ZERO,
        );
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "binary_collection_deadline"
                    && g.issue == CollectionIssue::Limit),
            "expected deadline gap, got {:?}",
            c.gaps
        );
        assert!(
            cached_entries.borrow().is_empty(),
            "deadline interruption must not store partial runner cache"
        );

        // Normal deadline completes and stores the runner cache entry.
        let mut c_ok = Collector::with_paths(&host, &paths(), &game.key);
        let _ = collect_with_index_and_deadline(
            &mut c_ok,
            &game,
            &mut config,
            &guard,
            &game_tree,
            None,
            &mut put_opt,
            Duration::from_secs(60),
        );
        assert_eq!(cached_entries.borrow().len(), 1);
    }

    #[test]
    fn runner_cache_excludes_prior_per_game_runner_gaps() {
        use crate::collection::test_fixtures::{Memory, paths};

        let mut host = Memory::default();
        let runner_root = PathBuf::from("/fixture/runner");
        host.put(
            runner_root.join("files/lib/wine/dxvk/x86_64-windows/d3d11.dll"),
            b"MZ",
        );
        let game_root = PathBuf::from("/fixture/game");
        host.put(game_root.join("Game.exe"), b"MZ");

        let game = Game {
            key: "steam-native-730-0123456789ab".into(),
            title: "Demo".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "keyvalues".into(),
            },
            installation: game_root.clone(),
            launcher_root: "/fixture/steam".into(),
            config_root: "/fixture/steam".into(),
            index: "/fixture/steam/appmanifest_730.acf".into(),
            local_id: "730".into(),
            executable: Some(game_root.join("Game.exe")),
            build: None,
            support_tool: false,
            library_index: None,
        };
        let mut config = Configuration::default();
        config.execution.platform = LaunchPlatform::Windows;
        config.runner = Some(runner_root.clone());

        let guard = Guard::start(&game_root);
        let game_tree =
            super::super::game_tree::GameTreeIndex::build(&host, &game_root, Some(&guard), None);

        let cached_entries = std::cell::RefCell::new(BTreeMap::new());
        let mut getter = |root: &Path, rev: Option<&str>| {
            cached_entries
                .borrow()
                .get(&(root.to_path_buf(), rev.map(str::to_owned)))
                .cloned()
        };
        let mut putter = |root: &Path, rev: Option<&str>, entry: CachedRunnerBinaries| {
            cached_entries
                .borrow_mut()
                .insert((root.to_path_buf(), rev.map(str::to_owned)), entry);
        };
        let mut put_opt: Option<RunnerCachePut<'_>> = Some(&mut putter);

        // Pre-populate a per-game Area::Runner gap before selection runs on game 1.
        let mut c1 = Collector::with_paths(&host, &paths(), &game.key);
        gap(
            &mut c1.gaps,
            Area::Runner,
            "runner.protonfixes",
            CollectionIssue::Unreadable,
        );
        let _ = collect_with_index_and_store(
            &mut c1,
            &game,
            &mut config,
            &guard,
            &game_tree,
            Some(&mut getter),
            &mut put_opt,
        );

        let entry = cached_entries
            .borrow()
            .get(&(runner_root, None))
            .cloned()
            .expect("runner entry should be cached");
        assert!(
            !entry
                .gaps
                .iter()
                .any(|(_, src, _)| src == "runner.protonfixes"),
            "per-game gap must not be stored in runner cache: {:?}",
            entry.gaps
        );

        // Game 2 hits the runner cache and must not receive game 1's per-game gap.
        let mut c2 = Collector::with_paths(&host, &paths(), &game.key);
        let _ = collect_with_index_and_store(
            &mut c2,
            &game,
            &mut config,
            &guard,
            &game_tree,
            Some(&mut getter),
            &mut put_opt,
        );
        assert!(
            !c2.gaps.iter().any(|g| g.source == "runner.protonfixes"),
            "game 2 must not inherit game 1's per-game runner gap: {:?}",
            c2.gaps
        );
    }
}
