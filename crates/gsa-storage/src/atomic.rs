//! Atomic publication of bounded, private application files.
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, FileType, Mode, OFlags, RenameFlags, fchmod, openat, renameat, renameat_with,
        statat, unlinkat,
    },
    io::Errno,
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

pub fn random_name() -> Result<String, &'static str> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "cannot generate local file identifier")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn sync_directory(directory: &OwnedFd) -> Result<(), &'static str> {
    File::from(
        directory
            .try_clone()
            .map_err(|_| "cannot sync local directory")?,
    )
    .sync_all()
    .map_err(|_| "cannot sync local directory")
}

fn publish_inner(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
    preserve_mode: bool,
    sync_dir: bool,
) -> Result<bool, &'static str> {
    let preserved_mode = if replace && preserve_mode {
        statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)
            .ok()
            .filter(|st| FileType::from_raw_mode(st.st_mode) == FileType::RegularFile)
            .map(|st| Mode::from_raw_mode(st.st_mode & 0o777))
    } else {
        None
    };
    let temporary = format!(".pending-{}.tmp", random_name()?);
    let fd = openat(
        directory,
        &temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "cannot create local file write")?;
    let result = (|| {
        if let Some(mode) = preserved_mode {
            fchmod(&fd, mode).map_err(|_| "cannot preserve local file permissions")?;
        } else if !preserve_mode {
            fchmod(&fd, Mode::RUSR | Mode::WUSR)
                .map_err(|_| "cannot enforce private file permissions")?;
        }
        let mut file = File::from(fd);
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "cannot finish local file write")?;
        let result = if replace {
            renameat(directory, &temporary, directory, name)
        } else {
            renameat_with(
                directory,
                &temporary,
                directory,
                name,
                RenameFlags::NOREPLACE,
            )
        };
        match result {
            Ok(()) => Ok(true),
            Err(Errno::EXIST) if !replace => Ok(false),
            Err(_) => Err("cannot publish local file"),
        }
    })();
    let _ = unlinkat(directory, &temporary, AtFlags::empty());
    if result.is_ok() && sync_dir {
        sync_directory(directory)?;
    }
    result
}

/// Complete write + fsync + atomic publication. Create-only publication uses
/// no-replace rename, so races never truncate an existing snapshot or instance ID.
///
/// When `replace` is `true` and `name` already exists as a regular file, its
/// existing file mode (`0o777` bits) is preserved via `fchmod`; newly created
/// files default to private `0o600`.
pub fn publish(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<bool, &'static str> {
    publish_inner(directory, name, bytes, replace, replace, true)
}

/// Atomic publication without a trailing directory `fsync`, suitable for
/// best-effort metadata like game launch receipts where minimizing launch-path
/// latency matters more than surviving an immediate power loss.
pub fn publish_without_dir_sync(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<bool, &'static str> {
    publish_inner(directory, name, bytes, replace, replace, false)
}

/// Atomically publish a private (`0o600`) file at `path`.
///
/// Opens the parent directory via [`crate::open_user_dir_pinned`] so ancestor
/// user/distro symlinks are permitted while the immediate parent directory is
/// created (`0o700`) and opened with `O_NOFOLLOW`. Refuses to overwrite symlinks
/// or non-regular files and always enforces `0o600` without widening modes.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Private file path must be absolute.".to_owned());
    }
    let Some(parent) = path.parent() else {
        return Err("Invalid private file path.".to_owned());
    };
    if parent == Path::new("/") {
        return Err("Refusing to write private file directly in `/`.".to_owned());
    }
    let Some(grandparent) = parent.parent() else {
        return Err("Invalid private file parent directory.".to_owned());
    };
    let Some(dir_name) = parent.file_name().and_then(|n| n.to_str()) else {
        return Err("Invalid private file directory name.".to_owned());
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err("Invalid private file name.".to_owned());
    };
    if name.is_empty() || matches!(name, "." | "..") || name.contains('/') || name.contains('\0') {
        return Err("Invalid private file name.".to_owned());
    }
    let dir_fd = crate::open_user_dir_pinned(grandparent, &[dir_name], true).map_err(|err| {
        if matches!(err, Errno::LOOP | Errno::NOTDIR) {
            "Refusing to write into symlinked config directory.".to_owned()
        } else {
            format!("Could not open config directory: {err}")
        }
    })?;
    match statat(&dir_fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to overwrite symlink or non-regular file.".to_owned());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => return Err(format!("Could not inspect target file: {err}")),
    }
    publish_inner(&dir_fd, name, bytes, true, false, true)
        .map_err(|err| format!("Could not write {}: {err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_user_dir_pinned;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn publish_handles_create_only_replace_and_temp_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let dir_fd = open_user_dir_pinned(tmp.path(), &[], false).unwrap();

        assert!(publish(&dir_fd, "item.json", b"v1", false).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v1");
        assert_eq!(
            fs::metadata(tmp.path().join("item.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        // Create-only refuses overwrite and cleans up temporary file.
        assert!(!publish(&dir_fd, "item.json", b"v2", false).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v1");

        // Replace=true atomically replaces existing file and preserves existing mode.
        fs::set_permissions(
            tmp.path().join("item.json"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        assert!(publish(&dir_fd, "item.json", b"v2", true).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v2");
        assert_eq!(
            fs::metadata(tmp.path().join("item.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o644
        );

        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".pending-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn write_private_file_enforces_0600_and_rejects_symlinks() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join("gamesetupadvisor");
        let target = cfg_dir.join("prefs.json");

        write_private_file(&target, b"{\"a\":1}").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"{\"a\":1}");
        assert_eq!(
            fs::metadata(&cfg_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // Overwriting a wider-mode file must enforce 0o600 (never preserve 0o644).
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        write_private_file(&target, b"{\"a\":2}").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"{\"a\":2}");
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // Symlinked target file must be rejected without mutating outside target.
        let outside = tmp.path().join("outside.json");
        fs::write(&outside, b"keep").unwrap();
        let sym_target = cfg_dir.join("link.json");
        symlink(&outside, &sym_target).unwrap();
        assert!(write_private_file(&sym_target, b"pwn").is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"keep");

        // Symlinked parent directory must be rejected.
        let decoy_dir = tmp.path().join("decoy");
        fs::create_dir_all(&decoy_dir).unwrap();
        let sym_parent = tmp.path().join("sym_parent");
        symlink(&decoy_dir, &sym_parent).unwrap();
        assert!(write_private_file(&sym_parent.join("file.json"), b"pwn").is_err());
        assert!(!decoy_dir.join("file.json").exists());

        // Relative or root-level paths must be rejected.
        assert!(write_private_file(Path::new("rel/file.json"), b"x").is_err());
        assert!(write_private_file(Path::new("/file.json"), b"x").is_err());

        let leftovers: Vec<_> = fs::read_dir(&cfg_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".pending-"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
