use super::*;
use std::io::{self, Cursor, Write};

struct VirtualFile<'a> {
    position: u64,
    read_bytes: &'a Cell<u64>,
}
impl Read for VirtualFile<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_bytes
            .set(self.read_bytes.get() + buffer.len() as u64);
        buffer.fill(0);
        self.position += buffer.len() as u64;
        Ok(buffer.len())
    }
}
impl Seek for VirtualFile<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.position = match from {
            SeekFrom::Start(at) => at,
            SeekFrom::End(offset) => MAX_FILE_BYTES.checked_add_signed(offset).unwrap(),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset).unwrap(),
        };
        Ok(self.position)
    }
}

#[test]
fn hostile_ranges_are_refused_before_allocation_or_io() {
    let count = Cell::new(0);
    let issue = Cell::new(None);
    let reader = Reader::new(
        VirtualFile {
            position: 0,
            read_bytes: &count,
        },
        &issue,
    )
    .unwrap();
    assert!(reader.read_bytes_at(u64::MAX, 2).is_err());
    assert!(reader.read_bytes_at(MAX_FILE_BYTES, 1).is_err());
    assert!(reader.read_bytes_at(0, MAX_CACHE_BYTES + 1).is_err());
    assert_eq!(count.get(), 0);
    assert_eq!(issue.get(), Some(FileIssue::ParserLimit));
}

#[test]
fn overlapping_cache_entries_and_repeated_requests_are_bounded() {
    let count = Cell::new(0);
    let issue = Cell::new(None);
    let reader = Reader::new(
        VirtualFile {
            position: 0,
            read_bytes: &count,
        },
        &issue,
    )
    .unwrap();
    reader.remaining.set(8);
    assert_eq!(reader.read_bytes_at(0, 5).unwrap(), &[0; 5]);
    assert_eq!(reader.read_bytes_at(0, 5).unwrap(), &[0; 5]);
    assert_eq!(count.get(), 5);
    // Overlap still needs another allocation in object's exact-range cache.
    assert!(reader.read_bytes_at(1, 4).is_err());
    assert_eq!(count.get(), 5);
    assert_eq!(issue.get(), Some(FileIssue::ParserLimit));

    let issue = Cell::new(None);
    let reader = Reader::new(Cursor::new(b"x"), &issue).unwrap();
    for _ in 0..MAX_REQUESTS {
        assert_eq!(reader.read_bytes_at(0, 1).unwrap(), b"x");
    }
    assert!(reader.read_bytes_at(0, 1).is_err());
    assert_eq!(issue.get(), Some(FileIssue::ParserLimit));
}

#[test]
fn strings_respect_each_requested_range_and_the_scan_budget() {
    let issue = Cell::new(None);
    let reader = Reader::new(Cursor::new(b"abc\0"), &issue).unwrap();
    assert_eq!(reader.read_bytes_at_until(0..4, 0).unwrap(), b"abc");
    assert!(reader.read_bytes_at_until(0..3, 0).is_err());
    assert_eq!(issue.get(), None);
    let bytes = vec![b'x'; MAX_STRING_BYTES as usize + 1];
    let reader = Reader::new(Cursor::new(&bytes), &issue).unwrap();
    assert!(
        reader
            .read_bytes_at_until(0..bytes.len() as u64, 0)
            .is_err()
    );
    assert_eq!(issue.get(), Some(FileIssue::ParserLimit));
}

#[test]
fn large_sparse_pe_relocates_metadata_beyond_old_file_limit() {
    for (original, section) in [
        (
            include_bytes!("../../../../../tests/fixtures/pe/pe32.bin"),
            0x178,
        ),
        (
            include_bytes!("../../../../../tests/fixtures/pe/pe64.bin"),
            0x188,
        ),
    ] {
        let mut header = original[..0x200].to_vec();
        let offset = 80 * 1024 * 1024u32;
        header[section + 20..section + 24].copy_from_slice(&offset.to_le_bytes());
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&header).unwrap();
        Seek::seek(&mut file, SeekFrom::Start(offset.into())).unwrap();
        file.write_all(&original[0x200..]).unwrap();
        file.set_len(MAX_FILE_BYTES).unwrap();
        assert_eq!(
            super::super::pe::parse_reader(&mut file),
            super::super::pe::parse(original)
        );
    }
}

#[test]
fn ignored_optional_table_errors_cannot_hide_budget_exhaustion() {
    let mut bytes = include_bytes!("../../../../../tests/fixtures/pe/pe64.bin").to_vec();
    // A deprecated COFF symbol table with a huge declared size. PeFile normally
    // ignores failure to decode it, but our read budget must invalidate output.
    bytes[0x8c..0x90].copy_from_slice(&0xa00u32.to_le_bytes());
    bytes[0x90..0x94].copy_from_slice(&4_000_000u32.to_le_bytes());
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&bytes).unwrap();
    file.set_len(MAX_FILE_BYTES).unwrap();
    assert_eq!(
        super::super::pe::parse_reader(file),
        Err(FileIssue::ParserLimit)
    );
}

#[test]
fn truncated_source_is_not_reported_as_successful_partial_data() {
    let issue = Cell::new(None);
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"original").unwrap();
    let reader = Reader::new(&file, &issue).unwrap();
    file.set_len(0).unwrap();
    assert!(reader.read_bytes_at(0, 8).is_err());
    assert_eq!(issue.get(), Some(FileIssue::Changed));
}
