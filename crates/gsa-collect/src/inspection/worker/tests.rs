use super::*;
use std::io::Write;

#[test]
fn in_process_inspection_hashes_small_dlls_and_skips_hash_for_large_binaries() {
    let pe64 = include_bytes!("../../../../../tests/fixtures/pe/pe64.bin");
    let mut small = tempfile::tempfile().unwrap();
    small.write_all(pe64).unwrap();
    let packet = collect(&mut small).unwrap();
    assert_eq!(
        packet.sha256,
        Some(Digest::finish(Sha256::new_with_prefix(pe64)))
    );
    assert_eq!(packet.evidence.unwrap().format, PeFormat::Pe32Plus);

    // 96 MiB sparse PE >= 64 MiB: parses metadata via demand-read without SHA-256 hashing.
    let mut header = pe64[..0x200].to_vec();
    let offset = 80 * 1024 * 1024u32;
    header[0x188 + 20..0x188 + 24].copy_from_slice(&offset.to_le_bytes());
    let mut large = tempfile::tempfile().unwrap();
    large.write_all(&header).unwrap();
    large.seek(SeekFrom::Start(offset.into())).unwrap();
    large.write_all(&pe64[0x200..]).unwrap();
    large.set_len(96 * 1024 * 1024).unwrap();
    let large_packet = collect(&mut large).unwrap();
    assert_eq!(large_packet.sha256, None);
    let evidence = large_packet.evidence.unwrap();
    assert_eq!(evidence.format, PeFormat::Pe32Plus);
    assert_eq!(
        evidence.imported_libraries,
        [Library::D3d12].into_iter().collect()
    );

    // Exceeding MAX_FILE_BYTES (1 GiB) still fails closed with TooLarge.
    large.set_len(pe::MAX_FILE_BYTES + 1).unwrap();
    assert!(matches!(collect(&mut large), Err(FileIssue::TooLarge)));

    let mut directory = File::open("/").unwrap();
    assert!(matches!(
        collect(&mut directory),
        Err(FileIssue::NotRegular)
    ));
}

#[test]
fn small_reader_detects_concurrent_length_changes() {
    let mut bytes = vec![0u8; 3 * 65_536 + 17];
    *bytes.last_mut().unwrap() = 91;
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&bytes).unwrap();
    assert_eq!(
        read_small_exact(&mut file, bytes.len() as u64).unwrap(),
        bytes
    );
    assert_eq!(
        read_small_exact(&mut file, bytes.len() as u64 - 1),
        Err(FileIssue::Changed)
    );
    assert_eq!(
        read_small_exact(&mut file, bytes.len() as u64 + 1),
        Err(FileIssue::Changed)
    );
}

#[test]
fn aborted_guard_cancels_in_process_inspection() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(include_bytes!("../../../../../tests/fixtures/pe/pe64.bin"))
        .unwrap();
    let expected = identity(&file.metadata().unwrap()).unwrap();
    let guard = crate::guard::test_guard(Some(std::time::Duration::ZERO));
    let Err(issue) = run(&mut file, &guard, &expected) else {
        panic!("expected FileIssue::Cancelled");
    };
    assert_eq!(issue, FileIssue::Cancelled);
}
