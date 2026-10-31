use super::{
    model::{FileIdentity, FileIssue},
    pe::MAX_FILE_BYTES,
};
use crate::guard::{CollectionLevel, Guard, PermitError};
use rustix::{
    fd::OwnedFd,
    fs::{Mode, OFlags, open, openat},
};
use std::{
    fs::{File, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};

#[cfg(test)]
mod tests;

pub(super) fn selection(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.as_os_str().len() <= 4096
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && !path
            .as_os_str()
            .as_encoded_bytes()
            .split(|b| *b == b'/')
            .any(|part| part == b"." || part == b"..")
}

pub(super) fn identity(metadata: &Metadata) -> Result<FileIdentity, FileIssue> {
    if !metadata.is_file() {
        return Err(FileIssue::NotRegular);
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(FileIssue::TooLarge);
    }
    Ok(FileIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
        size: metadata.len(),
        modified_seconds: metadata.mtime(),
        modified_nanoseconds: metadata.mtime_nsec(),
        changed_seconds: metadata.ctime(),
        changed_nanoseconds: metadata.ctime_nsec(),
    })
}

fn admitted<T>(guard: &Guard, action: impl FnOnce() -> io::Result<T>) -> Result<T, FileIssue> {
    guard
        .permit(CollectionLevel::Files, action)
        .map_err(|error| match error {
            PermitError::Guard(reason) => {
                let _ = reason;
                FileIssue::Cancelled
            }
            PermitError::Io => FileIssue::UnreadableOrUnsafePath,
        })
}

/// Each individual open is serialized with abort publication. Never follows links.
pub(super) fn open_selected(
    guard: &Guard,
    root: &Path,
    relative: &Path,
) -> Result<File, FileIssue> {
    if !crate::guard::physical_syntax(root) || !selection(relative) {
        return Err(FileIssue::UnreadableOrUnsafePath);
    }
    let directory_flags =
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let mut directory: OwnedFd = admitted(guard, || {
        open("/", directory_flags, Mode::empty()).map_err(Into::into)
    })?;
    for component in root
        .components()
        .chain(relative.parent().into_iter().flat_map(Path::components))
    {
        if let Component::Normal(name) = component {
            directory = admitted(guard, || {
                openat(&directory, name, directory_flags, Mode::empty()).map_err(Into::into)
            })?;
        }
    }
    let file = admitted(guard, || {
        openat(
            &directory,
            relative.file_name().ok_or(io::ErrorKind::InvalidInput)?,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(Into::into)
    })?;
    identity(
        &file
            .metadata()
            .map_err(|_| FileIssue::UnreadableOrUnsafePath)?,
    )?;
    Ok(file)
}
