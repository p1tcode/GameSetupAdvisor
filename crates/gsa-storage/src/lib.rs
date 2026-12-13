//! Low-level XDG path validation, pinned directory opens, flock, and atomic file publication.

pub mod atomic;
pub mod exec;

use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, FileType, FlockOperation, Mode, OFlags, flock, mkdirat, open, openat, statat},
    io::Errno,
};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Component, Path, PathBuf},
};

/// Stable identifier for serialized data and application-owned directories.
pub const TOOL_ID: &str = "gamesetupadvisor";

/// Human-readable project name.
pub const DISPLAY_NAME: &str = "GameSetupAdvisor";

/// Return `true` if `path` is an absolute path composed solely of normal segments (no `.` / `..`).
pub fn physical_syntax(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
}

/// Resolve `$XDG_CONFIG_HOME` or fallback `$HOME/.config`, ensuring an absolute path.
pub fn xdg_config_home() -> Result<PathBuf, &'static str> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            PathBuf::from(std::env::var_os("HOME").ok_or("HOME or XDG_CONFIG_HOME is required")?)
                .join(".config")
        }
    };
    if !base.is_absolute() {
        return Err("XDG_CONFIG_HOME/HOME must be absolute");
    }
    Ok(base)
}

/// Open `base` without ancestor `O_NOFOLLOW` (allowing distribution symlinks such as
/// Bazzite/Silverblue `/home -> var/home` or symlinked `~/.config` and game drives),
/// then traverse `app_owned_tail` strictly with `O_NOFOLLOW`.
pub fn open_user_dir_pinned(
    base: &Path,
    app_owned_tail: &[&str],
    create: bool,
) -> Result<OwnedFd, Errno> {
    if !physical_syntax(base) {
        return Err(Errno::INVAL);
    }
    if create {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base)
            .map_err(|err| {
                err.raw_os_error()
                    .map(Errno::from_raw_os_error)
                    .unwrap_or(Errno::IO)
            })?;
    }
    let mut directory = open(
        base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for &segment in app_owned_tail {
        if segment.is_empty()
            || matches!(segment, "." | "..")
            || segment.contains('/')
            || segment.contains('\0')
        {
            return Err(Errno::INVAL);
        }
        if create
            && let Err(error) = mkdirat(&directory, segment, Mode::RWXU)
            && error != Errno::EXIST
        {
            return Err(error);
        }
        directory = openat(
            &directory,
            segment,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
    }
    Ok(directory)
}

/// Resolve a directory entry's `FileType`, falling back to `statat(..., SYMLINK_NOFOLLOW)`
/// when the filesystem (e.g. FUSE, NTFS-3G, exFAT, overlayfs) yields `FileType::Unknown`.
pub fn dir_entry_kind(dir_fd: &OwnedFd, entry: &rustix::fs::DirEntry) -> Option<FileType> {
    let ftype = entry.file_type();
    if ftype != FileType::Unknown {
        return Some(ftype);
    }
    let st = statat(dir_fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW).ok()?;
    Some(FileType::from_raw_mode(st.st_mode))
}

/// Acquire a non-blocking exclusive advisory lock on `directory`.
pub fn lock_dir(directory: &OwnedFd) -> Result<(), &'static str> {
    flock(directory, FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| "Another profile change is in progress. Try again.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::Dir;

    #[test]
    fn open_user_dir_pinned_allows_symlinked_user_base_and_rejects_tail_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let real_home = temp.path().join("var_home/user");
        fs::create_dir_all(&real_home).unwrap();
        let sym_home = temp.path().join("home");
        symlink(temp.path().join("var_home"), &sym_home).unwrap();

        let real_cfg = temp.path().join("real_config");
        fs::create_dir_all(&real_cfg).unwrap();
        let sym_cfg = sym_home.join("user/.config");
        symlink(&real_cfg, &sym_cfg).unwrap();

        // Symlinked user base (/home -> var_home and ~/.config -> real_config) succeeds.
        let fd = open_user_dir_pinned(&sym_cfg, &[TOOL_ID, "registrations"], true).unwrap();
        drop(fd);
        assert!(real_cfg.join("gamesetupadvisor/registrations").is_dir());

        // Symlinked app-owned tail is strictly rejected with ELOOP or ENOTDIR.
        let decoy = temp.path().join("decoy");
        fs::create_dir_all(&decoy).unwrap();
        fs::remove_dir_all(real_cfg.join("gamesetupadvisor/registrations")).unwrap();
        symlink(&decoy, real_cfg.join("gamesetupadvisor/registrations")).unwrap();
        let err = open_user_dir_pinned(&sym_cfg, &[TOOL_ID, "registrations"], true).unwrap_err();
        assert!(matches!(err, Errno::LOOP | Errno::NOTDIR), "got {err:?}");
    }

    #[test]
    fn dir_entry_kind_identifies_regular_dir_and_symlink_entries() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("file.txt"), b"x").unwrap();
        fs::create_dir(temp.path().join("subdir")).unwrap();
        symlink("file.txt", temp.path().join("link")).unwrap();

        let dir_fd = open_user_dir_pinned(temp.path(), &[], false).unwrap();
        let mut seen = std::collections::BTreeMap::new();
        for entry in Dir::read_from(&dir_fd).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_str().unwrap().to_owned();
            if name == "." || name == ".." {
                continue;
            }
            seen.insert(name, dir_entry_kind(&dir_fd, &entry));
        }
        assert_eq!(seen.get("file.txt"), Some(&Some(FileType::RegularFile)));
        assert_eq!(seen.get("subdir"), Some(&Some(FileType::Directory)));
        assert_eq!(seen.get("link"), Some(&Some(FileType::Symlink)));
    }
}
