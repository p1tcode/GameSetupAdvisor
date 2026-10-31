use super::*;
use std::{fs, os::unix::fs::symlink};

#[test]
fn traversal_symlinks_nonregular_and_size_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let guard = crate::guard::test_guard(None);
    fs::write(temp.path().join("data.exe"), b"MZ").unwrap();
    symlink("data.exe", temp.path().join("link.exe")).unwrap();
    symlink(temp.path(), temp.path().join("linked-dir")).unwrap();
    assert!(open_selected(&guard, temp.path(), Path::new("data.exe")).is_ok());
    for path in [
        "../data.exe",
        "/data.exe",
        "link.exe",
        "linked-dir/data.exe",
    ] {
        assert!(
            open_selected(&guard, temp.path(), Path::new(path)).is_err(),
            "{path}"
        );
    }
    let large = File::create(temp.path().join("large.exe")).unwrap();
    large.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert!(matches!(
        open_selected(&guard, temp.path(), Path::new("large.exe")),
        Err(FileIssue::TooLarge)
    ));
    fs::create_dir(temp.path().join("folder.exe")).unwrap();
    assert!(matches!(
        open_selected(&guard, temp.path(), Path::new("folder.exe")),
        Err(FileIssue::NotRegular)
    ));
}
