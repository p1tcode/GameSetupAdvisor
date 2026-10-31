//! Demand-read PE data with bounds checked before the object cache allocates.
use super::{model::FileIssue, pe::MAX_FILE_BYTES};
use object::read::{ReadCache, ReadCacheOps, ReadRef};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom},
    ops::Range,
};

pub(super) const MAX_CACHE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REQUESTS: usize = 4096;
const MAX_STRING_BYTES: u64 = 4096;

pub(super) struct Reader<'a, R: Read + Seek> {
    cache: ReadCache<Source<'a, R>>,
    length: u64,
    remaining: Cell<u64>,
    requests: Cell<usize>,
    ranges: RefCell<BTreeSet<(u64, u64)>>,
    issue: &'a Cell<Option<FileIssue>>,
}

impl<'a, R: Read + Seek> Reader<'a, R> {
    pub(super) fn new(mut input: R, issue: &'a Cell<Option<FileIssue>>) -> Result<Self, FileIssue> {
        let length = input
            .seek(SeekFrom::End(0))
            .map_err(|_| FileIssue::Changed)?;
        if length > MAX_FILE_BYTES {
            return Err(FileIssue::TooLarge);
        }
        Ok(Self {
            cache: ReadCache::new(Source {
                input,
                length,
                issue,
            }),
            length,
            remaining: Cell::new(MAX_CACHE_BYTES),
            requests: Cell::new(0),
            ranges: RefCell::new(BTreeSet::new()),
            issue,
        })
    }

    fn limit(&self) -> Result<(), ()> {
        self.issue.set(Some(FileIssue::ParserLimit));
        Err(())
    }

    fn admit(&self, offset: u64, size: u64) -> Result<(), ()> {
        if self.issue.get().is_some() {
            return Err(());
        }
        if offset.checked_add(size).is_none_or(|end| end > self.length) {
            return Err(());
        }
        if self.requests.get() >= MAX_REQUESTS {
            return self.limit();
        }
        self.requests.set(self.requests.get() + 1);
        // ReadCache retains each exact (offset, size) once. Overlapping ranges
        // count separately; repeated exact reads consume no extra payload memory.
        let mut ranges = self.ranges.borrow_mut();
        if !ranges.contains(&(offset, size)) {
            let Some(left) = self.remaining.get().checked_sub(size) else {
                return self.limit();
            };
            self.remaining.set(left);
            ranges.insert((offset, size));
        }
        Ok(())
    }
}

impl<'data, R: Read + Seek> ReadRef<'data> for &'data Reader<'_, R> {
    fn len(self) -> Result<u64, ()> {
        Ok(self.length)
    }

    fn read_bytes_at(self, offset: u64, size: u64) -> Result<&'data [u8], ()> {
        self.admit(offset, size)?;
        (&self.cache).read_bytes_at(offset, size).inspect_err(|_| {
            // I/O failures are recorded by Source; the other cache failure is
            // allocation refusal. Do not let either become successful evidence
            // when object intentionally ignores an optional-table error.
            if self.issue.get().is_none() {
                self.issue.set(Some(FileIssue::ParserLimit));
            }
        })
    }

    fn read_bytes_at_until(self, range: Range<u64>, delimiter: u8) -> Result<&'data [u8], ()> {
        if range.start > range.end || range.end > self.length {
            return Err(());
        }
        let size = range.end - range.start;
        let bytes = self.read_bytes_at(range.start, size.min(MAX_STRING_BYTES))?;
        if let Some(end) = bytes.iter().position(|byte| *byte == delimiter) {
            return Ok(&bytes[..end]);
        }
        if size > MAX_STRING_BYTES {
            self.limit()?;
        }
        Err(())
    }
}

struct Source<'a, R> {
    input: R,
    length: u64,
    issue: &'a Cell<Option<FileIssue>>,
}

impl<R> Source<'_, R> {
    fn checked<T>(&self, result: std::io::Result<T>) -> Result<T, ()> {
        result.map_err(|_| self.issue.set(Some(FileIssue::Changed)))
    }
}

impl<R: Read + Seek> ReadCacheOps for Source<'_, R> {
    fn len(&mut self) -> Result<u64, ()> {
        Ok(self.length)
    }

    fn seek(&mut self, position: u64) -> Result<u64, ()> {
        let result = self.input.seek(SeekFrom::Start(position));
        self.checked(result)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
        let result = self.input.read(buffer);
        self.checked(result)
    }

    fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), ()> {
        let result = self.input.read_exact(buffer);
        self.checked(result)
    }
}

#[cfg(test)]
mod tests;
