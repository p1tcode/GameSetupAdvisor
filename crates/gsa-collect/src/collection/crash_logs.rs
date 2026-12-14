//! Bounded read-only scanner for Unreal Engine `d3d12core` crash contexts in a Wine/Proton prefix.
//!
//! Never follows symlinks (enforced via `Host`), never reads outside the game's resolved Wine
//! prefix, and exports only sanitized crash-class and engine-version metadata (zero paths,
//! usernames, addresses, or raw crash strings).
use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::D3d12CrashEvidence,
};
use crate::guard::Guard;
use std::path::Path;

const MAX_USER_DIRS: usize = 8;
const MAX_APP_DIRS: usize = 64;
const MAX_CRASH_DIRS: usize = 32;
const MAX_CRASH_FILES_READ: usize = 16;
const MAX_CRASH_XML_BYTES: u64 = 256 * 1024;

#[derive(Debug, PartialEq, Eq)]
struct ParsedCrash {
    time_of_crash: u64,
    error_kind: Option<String>,
    engine_version: Option<String>,
}

/// Inspect the game's Wine/Proton prefix for Unreal Engine `CrashContext.runtime-xml` dumps
/// faulting inside `d3d12core`.
pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    guard: &Guard,
) {
    if config.native_scope() || guard.reason().is_some() {
        return;
    }
    let Some(prefix) = config.prefix.as_deref() else {
        return;
    };
    config.d3d12_crash_evidence = scan_prefix(c.host, prefix, Some(guard));
}

fn scan_prefix<H: Host>(
    host: &H,
    prefix: &Path,
    guard: Option<&Guard>,
) -> Option<D3d12CrashEvidence> {
    let resolved_prefix = host
        .resolve_root(prefix)
        .unwrap_or_else(|_| prefix.to_path_buf());
    let direct_users = resolved_prefix.join("drive_c").join("users");
    let users_dir = if host.list(&direct_users).is_ok() {
        direct_users
    } else {
        let nested_users = resolved_prefix.join("pfx").join("drive_c").join("users");
        if host.list(&nested_users).is_ok() {
            nested_users
        } else {
            return None;
        }
    };

    let mut user_entries = host.list(&users_dir).ok()?;
    user_entries.sort_by(|a, b| a.name.cmp(&b.name));

    let mut files_read = 0usize;
    let mut matched_count = 0u32;
    let mut latest: Option<ParsedCrash> = None;

    for user in user_entries
        .into_iter()
        .filter(|e| e.kind == Kind::Directory)
        .take(MAX_USER_DIRS)
    {
        if guard.is_some_and(|g| g.reason().is_some()) || files_read >= MAX_CRASH_FILES_READ {
            break;
        }
        let Some(user_name) = user.name.to_str() else {
            continue;
        };
        if is_skipped_user_dir(user_name) {
            continue;
        }

        let local_app_data = users_dir.join(&user.name).join("AppData").join("Local");
        let Ok(mut app_entries) = host.list(&local_app_data) else {
            continue;
        };
        app_entries.sort_by(|a, b| a.name.cmp(&b.name));

        for app in app_entries
            .into_iter()
            .filter(|e| e.kind == Kind::Directory)
            .take(MAX_APP_DIRS)
        {
            if guard.is_some_and(|g| g.reason().is_some()) || files_read >= MAX_CRASH_FILES_READ {
                break;
            }
            let Some(app_name) = app.name.to_str() else {
                continue;
            };
            if is_skipped_app_dir(app_name) {
                continue;
            }

            let crashes_dir = local_app_data.join(&app.name).join("Saved").join("Crashes");
            let Ok(mut crash_entries) = host.list(&crashes_dir) else {
                continue;
            };
            crash_entries.sort_by(|a, b| a.name.cmp(&b.name));

            for crash_dir in crash_entries
                .into_iter()
                .filter(|e| e.kind == Kind::Directory)
                .take(MAX_CRASH_DIRS)
            {
                if guard.is_some_and(|g| g.reason().is_some()) || files_read >= MAX_CRASH_FILES_READ
                {
                    break;
                }
                let xml_path = crashes_dir
                    .join(&crash_dir.name)
                    .join("CrashContext.runtime-xml");
                let Ok(data) = host.read(&xml_path, MAX_CRASH_XML_BYTES) else {
                    continue;
                };
                files_read += 1;
                let Ok(text) = std::str::from_utf8(&data.bytes) else {
                    continue;
                };
                let Some(parsed) = parse_unreal_crash_context(text) else {
                    continue;
                };
                matched_count = matched_count.saturating_add(1);
                let replace = latest
                    .as_ref()
                    .is_none_or(|cur| parsed.time_of_crash >= cur.time_of_crash);
                if replace {
                    latest = Some(parsed);
                }
            }
        }
    }

    let latest = latest?;
    Some(D3d12CrashEvidence {
        d3d12core_crash_count: matched_count,
        error_kind: latest.error_kind,
        engine_version: latest.engine_version,
        source: "unreal_crash_context".into(),
    })
}

fn is_skipped_user_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "public" | "default" | "default user" | "all users"
        )
}

fn is_skipped_app_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "microsoft"
                | "temp"
                | "steam"
                | "crashdumps"
                | "nvidia"
                | "nvidia corporation"
                | "amd"
                | "intel"
                | "d3dscache"
                | "vulkan"
                | "cef"
                | "epicgameslauncher"
                | "unrealengine"
                | "programs"
        )
}

fn parse_unreal_crash_context(xml: &str) -> Option<ParsedCrash> {
    let p_stack = extract_tag(xml, "PCallStack").unwrap_or("");
    let c_stack = extract_tag(xml, "CallStack").unwrap_or("");
    if !stack_references_d3d12core(p_stack) && !stack_references_d3d12core(c_stack) {
        return None;
    }

    let error_kind = extract_tag(xml, "ErrorMessage")
        .and_then(classify_error_kind)
        .map(str::to_owned);
    let engine_version = extract_tag(xml, "EngineVersion").and_then(sanitize_engine_version);
    let time_of_crash = extract_tag(xml, "TimeOfCrash")
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(0);

    Some(ParsedCrash {
        time_of_crash,
        error_kind,
        engine_version,
    })
}

fn extract_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find(&close)?;
    Some(&rest[..end])
}

fn stack_references_d3d12core(stack: &str) -> bool {
    stack.lines().any(|line| {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        lower.starts_with("d3d12core ")
            || lower.starts_with("d3d12core!")
            || lower.starts_with("d3d12core+")
            || lower.starts_with("d3d12core.dll")
            || lower.contains("d3d12core.dll")
            || lower.contains("d3d12core!")
    })
}

fn classify_error_kind(raw: &str) -> Option<&'static str> {
    let upper = raw.to_ascii_uppercase();
    const KNOWN: &[(&str, &str)] = &[
        ("EXCEPTION_ACCESS_VIOLATION", "EXCEPTION_ACCESS_VIOLATION"),
        (
            "EXCEPTION_ILLEGAL_INSTRUCTION",
            "EXCEPTION_ILLEGAL_INSTRUCTION",
        ),
        ("DXGI_ERROR_DEVICE_REMOVED", "DXGI_ERROR_DEVICE_REMOVED"),
        ("DXGI_ERROR_DEVICE_HUNG", "DXGI_ERROR_DEVICE_HUNG"),
        ("DXGI_ERROR_DEVICE_RESET", "DXGI_ERROR_DEVICE_RESET"),
        ("VK_ERROR_DEVICE_LOST", "VK_ERROR_DEVICE_LOST"),
        ("FATAL ERROR", "Fatal error"),
    ];
    for &(needle, label) in KNOWN {
        if upper.contains(needle) {
            return Some(label);
        }
    }
    None
}

fn sanitize_engine_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let prefix: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let clean = prefix.trim_matches('.');
    if clean.len() >= 3 && clean.len() <= 32 && clean.contains('.') && !clean.contains("..") {
        Some(clean.to_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::ReadOnly;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn parses_d3d12core_crash_and_strips_private_addresses() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<FGenericCrashContext>
  <RuntimeProperties>
    <ErrorMessage>Unhandled Exception: EXCEPTION_ACCESS_VIOLATION writing address 0x00007f2ad651f140</ErrorMessage>
    <EngineVersion>5.5.4-0+UE5</EngineVersion>
    <PCallStack>
d3d12core 0x00006ffff8340000 + 479785
d3d12core 0x00006ffff8340000 + 48057c
Bodycam-Win64-Shipping 0x0000000140000000 + 2b1e895
</PCallStack>
    <TimeOfCrash>639325279907210000</TimeOfCrash>
  </RuntimeProperties>
</FGenericCrashContext>"#;
        let parsed = parse_unreal_crash_context(xml).expect("should detect d3d12core crash");
        assert_eq!(
            parsed.error_kind.as_deref(),
            Some("EXCEPTION_ACCESS_VIOLATION")
        );
        assert_eq!(parsed.engine_version.as_deref(), Some("5.5.4"));
        assert_eq!(parsed.time_of_crash, 639325279907210000);
    }

    #[test]
    fn ignores_non_d3d12core_unreal_crashes() {
        let xml = r#"<FGenericCrashContext><RuntimeProperties>
<ErrorMessage>Unhandled Exception: EXCEPTION_ACCESS_VIOLATION</ErrorMessage>
<PCallStack>
ntdll 0x00006ffffff10000 + eab4
Game-Win64-Shipping 0x0000000140000000 + 1234
</PCallStack>
</RuntimeProperties></FGenericCrashContext>"#;
        assert!(parse_unreal_crash_context(xml).is_none());
    }

    #[test]
    fn scans_prefix_and_picks_latest_crash_metadata() {
        let tmp = TempDir::new().unwrap();
        let crashes = tmp
            .path()
            .join("drive_c/users/steamuser/AppData/Local/Bodycam/Saved/Crashes");
        let older = crashes.join("UECC-Windows-OLD_0000");
        let newer = crashes.join("UECC-Windows-NEW_0000");
        fs::create_dir_all(&older).unwrap();
        fs::create_dir_all(&newer).unwrap();
        fs::write(
            older.join("CrashContext.runtime-xml"),
            "<FGenericCrashContext><RuntimeProperties>\
             <ErrorMessage>Fatal error</ErrorMessage>\
             <EngineVersion>5.4.1-0+UE5</EngineVersion>\
             <PCallStack>d3d12core 0x100 + 10</PCallStack>\
             <TimeOfCrash>100</TimeOfCrash>\
             </RuntimeProperties></FGenericCrashContext>",
        )
        .unwrap();
        fs::write(
            newer.join("CrashContext.runtime-xml"),
            "<FGenericCrashContext><RuntimeProperties>\
             <ErrorMessage>Unhandled Exception: EXCEPTION_ACCESS_VIOLATION writing address 0xdeadbeef</ErrorMessage>\
             <EngineVersion>5.5.4-0+UE5</EngineVersion>\
             <PCallStack>d3d12core 0x100 + 20</PCallStack>\
             <TimeOfCrash>200</TimeOfCrash>\
             </RuntimeProperties></FGenericCrashContext>",
        )
        .unwrap();

        let host = ReadOnly::new(None);
        let evidence = scan_prefix(&host, tmp.path(), None).expect("should find crashes");
        assert_eq!(evidence.d3d12core_crash_count, 2);
        assert_eq!(
            evidence.error_kind.as_deref(),
            Some("EXCEPTION_ACCESS_VIOLATION")
        );
        assert_eq!(evidence.engine_version.as_deref(), Some("5.5.4"));
        assert_eq!(evidence.source, "unreal_crash_context");
    }
}
