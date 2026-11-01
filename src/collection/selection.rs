use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::*,
};
use crate::guard::Guard;
use std::{
    collections::{BTreeSet, VecDeque},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "dxgi.dll" | "d3d9.dll" | "d3d10core.dll" | "d3d11.dll" => "graphics_wrapper",
        "d3d12.dll" | "d3d12core.dll" => "d3d12_component",
        "nvngx_dlss.dll" | "nvngx_dlssg.dll" | "nvngx_dlssd.dll" => "dlss_component",
        "libxess.dll" | "libxess_fg.dll" => "xess_component",
        "amd_fidelityfx_dx12.dll"
        | "ffx_fsr2_api_dx12_x64.dll"
        | "ffx_fsr3upscaler_x64.dll"
        | "ffx_fsr3_x64.dll" => "fsr_component",
        "sl.interposer.dll" | "sl.reflex.dll" | "sl.dlss.dll" | "sl.dlss_g.dll" => {
            "streamline_component"
        }
        "nvapi64.dll" | "nvapi.dll" => "nvapi_component",
        _ if name.ends_with(".exe") => "executable",
        _ => return None,
    })
}

type Candidate = (Area, PathBuf, PathBuf, String);

fn prioritize(candidates: &mut [Candidate], executable: Option<&Path>) {
    candidates.sort_by_key(|(_, _, path, role)| {
        (
            Some(path.as_path()) != executable,
            match role.as_str() {
                "nvapi_component" => 0,
                "executable" => 1,
                "d3d12_component" => 2,
                _ => 3,
            },
            path.clone(),
        )
    });
}

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &Configuration,
    guard: &Guard,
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
    let mut pending = VecDeque::from([(game.installation.clone(), 0)]);
    let mut entries_seen = 0;
    let mut directories = 0;
    while let Some((directory, depth)) = pending.pop_front() {
        if guard.reason().is_some() {
            break;
        }
        directories += 1;
        if directories > 256 || entries_seen > 8192 {
            gap(
                &mut c.gaps,
                Area::Game,
                "binary_search",
                CollectionIssue::SelectionLimit,
            );
            break;
        }
        let entries = match c.host.list(&directory) {
            Ok(v) => v,
            Err(issue) => {
                gap(&mut c.gaps, Area::Game, "binary_search", issue);
                continue;
            }
        };
        for entry in entries {
            entries_seen += 1;
            let path = directory.join(&entry.name);
            if entry.kind == Kind::Directory {
                if depth < 4 {
                    pending.push_back((path, depth + 1));
                } else {
                    gap(
                        &mut c.gaps,
                        Area::Game,
                        "binary_search_depth",
                        CollectionIssue::SelectionLimit,
                    );
                }
            } else if entry.kind == Kind::File
                && let Some(role) = entry
                    .name
                    .to_str()
                    .and_then(|s| role(&s.to_ascii_lowercase()))
                && seen.insert(path.clone())
            {
                candidates.push((Area::Game, game.installation.clone(), path, role.into()));
            }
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
    for (area, root, subdirs) in [
        (
            Area::Prefix,
            config.prefix.as_ref(),
            &["drive_c/windows/system32", "drive_c/windows/syswow64"][..],
        ),
        (
            Area::Runner,
            config.runner.as_ref(),
            &[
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
            ][..],
        ),
    ] {
        let Some(root) = root else {
            gap(
                &mut c.gaps,
                area,
                "component_root",
                CollectionIssue::NotCollected,
            );
            continue;
        };
        let root = match c.host.resolve_root(root) {
            Ok(root) => root,
            Err(issue) => {
                gap(&mut c.gaps, area, "component_root", issue);
                continue;
            }
        };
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
                    gap(&mut c.gaps, area, "component_directory", issue);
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
                    components.push((area, root.clone(), path, role.into()));
                }
            }
        }
        if missing_directories == subdirs.len() {
            gap(
                &mut c.gaps,
                area,
                "component_directory",
                CollectionIssue::Missing,
            );
        }
        // Gather both architectures before capping: alphabetical system32 DLLs
        // must not consume the budget before NVAPI or syswow64 is considered.
        prioritize(&mut components, None);
        if components.len() > 6 {
            gap(
                &mut c.gaps,
                area,
                "binary_candidates",
                CollectionIssue::SelectionLimit,
            );
            components.truncate(6);
        }
        candidates.extend(components);
    }
    // Reserve four additional slots for the exact reference's alternate DLL set.
    // A matching entry script gates these probes; no broad component-name guessing.
    if let (Some(root), Some(script)) = (&config.runner, &config.profile.runner_script)
        && let Ok(catalog) = crate::catalog::Catalog::builtin()
    {
        for reference in catalog
            .runner_artifacts
            .iter()
            .filter(|r| script.revision.as_ref() == Some(&r.runner_revision))
            .take(1)
        {
            for file in &reference.files {
                let path = root.join(&file.relative);
                if seen.insert(path.clone()) {
                    let role = if file.relative.ends_with("/d3d12core.dll") {
                        "low_latency_d3d12core"
                    } else {
                        "low_latency_d3d12"
                    };
                    candidates.push((Area::Runner, root.clone(), path, role.into()));
                }
            }
        }
    }
    let mut result = Vec::new();
    for (area, root, path, role) in candidates {
        if guard.reason().is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(60) {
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
        result.push(Binary {
            area,
            role,
            result: crate::inspection::collect_file(
                &root,
                Path::new(relative),
                guard,
                result.len() as u32 + 1,
            ),
        });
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
}
