//! Shared safe executable path validation and host binary lookup.
//!
//! Used across `gsa-launch`, `gsa-collect`, and `gsa-run` so binary resolution
//! (`vulkaninfo`, `curl`, `gsa-run`, `gamescope`, `gamemoderun`, `game-performance`)
//! enforces one consistent path-safety contract.

use crate::physical_syntax;
use rustix::fs::{Access, access};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Maximum accepted byte length for an executable path.
pub const MAX_EXEC_PATH_BYTES: usize = 4096;

/// Standard fallback binary directories searched when a binary is not on `$PATH`.
pub const STANDARD_FALLBACK_BIN_DIRS: &[&str] = &[
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
    "/var/usrlocal/bin",
    "/app/bin",
    "/var/lib/flatpak/exports/bin",
    "/snap/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/default/bin",
    "/home/linuxbrew/.linuxbrew/bin",
];

fn has_shell_metachar(ch: char, reject_whitespace_and_bang: bool) -> bool {
    ch.is_control()
        || (reject_whitespace_and_bang && (ch.is_whitespace() || ch == '!'))
        || matches!(
            ch,
            '\'' | '"'
                | '\\'
                | '$'
                | '`'
                | ';'
                | '|'
                | '&'
                | '<'
                | '>'
                | '('
                | ')'
                | '*'
                | '?'
                | '['
                | ']'
                | '{'
                | '}'
                | '~'
                | '#'
        )
}

/// Return `true` when `path` is a clean absolute path with no control chars,
/// whitespace, `!`, or shell metacharacters—safe to embed unquoted in launcher
/// launch option strings (such as Steam `LaunchOptions`).
pub fn is_safe_command_path(path: &Path) -> bool {
    if !physical_syntax(path) {
        return false;
    }
    let Some(s) = path.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.len() <= MAX_EXEC_PATH_BYTES
        && !s.chars().any(|ch| has_shell_metachar(ch, true))
}

/// Return `true` when `path` is a clean absolute path with no control chars or
/// shell metacharacters—safe for direct `execvp` / `Command::new` invocation
/// (without passing through a shell).
pub fn is_safe_exec_path_syntax(path: &Path) -> bool {
    if !physical_syntax(path) {
        return false;
    }
    let Some(s) = path.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.len() <= MAX_EXEC_PATH_BYTES
        && !s.chars().any(|ch| has_shell_metachar(ch, false))
}

/// Return `true` when `path` is a regular file executable by the current user,
/// and both `path` and its canonicalized target satisfy [`is_safe_exec_path_syntax`].
pub fn is_safe_executable(path: &Path) -> bool {
    if !is_safe_exec_path_syntax(path) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || access(path, Access::EXEC_OK).is_err() {
        return false;
    }
    let Ok(resolved) = std::fs::canonicalize(path) else {
        return false;
    };
    is_safe_exec_path_syntax(&resolved)
}

/// Resolve a bare executable `binary_name` (must not contain path separators)
/// across `path_env` followed by `fallback_dirs`, returning the first candidate
/// that satisfies [`is_safe_executable`].
pub fn resolve_host_binary(
    binary_name: &str,
    path_env: Option<&OsStr>,
    fallback_dirs: &[&str],
) -> Option<PathBuf> {
    if binary_name.is_empty()
        || binary_name.contains('/')
        || binary_name.contains('\0')
        || matches!(binary_name, "." | "..")
    {
        return None;
    }
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join(binary_name);
            if is_safe_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    for dir in fallback_dirs {
        let candidate = Path::new(dir).join(binary_name);
        if is_safe_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn command_and_exec_path_validators_enforce_syntax_and_exec_bits() {
        let tmp = tempfile::tempdir().unwrap();
        let ok_bin = tmp.path().join("tool");
        std::fs::write(&ok_bin, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&ok_bin, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!is_safe_executable(&ok_bin), "non-executable must fail");

        std::fs::set_permissions(&ok_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_safe_executable(&ok_bin));
        assert!(is_safe_command_path(&ok_bin));

        assert!(!is_safe_command_path(Path::new("/tmp/has space/tool")));
        assert!(!is_safe_command_path(Path::new("/tmp/bang!/tool")));
        assert!(!is_safe_exec_path_syntax(Path::new("/tmp/bad;cmd/tool")));
        assert!(!is_safe_exec_path_syntax(Path::new("relative/tool")));
        assert!(!is_safe_exec_path_syntax(Path::new("/tmp/../etc/tool")));

        // Symlink to a valid target succeeds; symlink to an unsafe target fails.
        let link_ok = tmp.path().join("link-tool");
        symlink(&ok_bin, &link_ok).unwrap();
        assert!(is_safe_executable(&link_ok));

        let bad_dir = tmp.path().join("bad;dir");
        std::fs::create_dir_all(&bad_dir).unwrap();
        let bad_target = bad_dir.join("real");
        std::fs::write(&bad_target, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bad_target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link_bad = tmp.path().join("link-bad");
        symlink(&bad_target, &link_bad).unwrap();
        assert!(!is_safe_executable(&link_bad));
    }

    #[test]
    fn resolve_host_binary_searches_path_then_fallbacks_and_rejects_separators() {
        let tmp = tempfile::tempdir().unwrap();
        let first = tmp.path().join("first");
        let second = tmp.path().join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let tool = second.join("mytool");
        std::fs::write(&tool, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();

        let path_env = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(
            resolve_host_binary("mytool", Some(&path_env), &[]),
            Some(tool.clone())
        );
        assert_eq!(
            resolve_host_binary("mytool", None, &[second.to_str().unwrap()]),
            Some(tool)
        );
        assert_eq!(resolve_host_binary("../mytool", Some(&path_env), &[]), None);
        assert_eq!(resolve_host_binary("a/b", Some(&path_env), &[]), None);
    }
}
