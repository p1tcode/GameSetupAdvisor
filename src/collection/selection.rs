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

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &Configuration,
    guard: &Guard,
) -> Vec<Binary> {
    let started = Instant::now();
    let mut candidates = Vec::<(Area, PathBuf, PathBuf, String)>::new();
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
    // Launcher-selected executable first, then executables and allowlisted components.
    candidates.sort_by_key(|(_, _, path, role)| {
        (
            Some(path) != game.executable.as_ref(),
            role != "executable",
            path.clone(),
        )
    });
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
        let mut count = 0;
        for subdir in subdirs {
            let directory = root.join(subdir);
            let entries = match c.host.list(&directory) {
                Ok(v) => v,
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
                    if count >= 6 {
                        gap(
                            &mut c.gaps,
                            area,
                            "binary_candidates",
                            CollectionIssue::SelectionLimit,
                        );
                        break;
                    }
                    candidates.push((area, root.clone(), path, role.into()));
                    count += 1;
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
