//! Normal imports, resolving each RVA independently (names may span sections).
use super::*;
use object::{pod::Pod, read::pe::ImageThunkData};

fn file_range<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    rva: u32,
) -> Result<(u64, u64), FileIssue> {
    let (offset, size) = pe
        .section_table()
        .pe_file_range_at(rva)
        .ok_or(FileIssue::MalformedPe)?;
    Ok((offset.into(), size.into()))
}

fn record<'a, T: Pod, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    rva: u32,
) -> Result<&'a T, FileIssue> {
    let (offset, remaining) = file_range(pe, rva)?;
    if size_of::<T>() as u64 > remaining {
        return Err(FileIssue::MalformedPe);
    }
    pe.data()
        .read_at(offset)
        .map_err(|_| FileIssue::MalformedPe)
}

fn name<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    rva: u32,
) -> Result<&'a [u8], FileIssue> {
    let (offset, remaining) = file_range(pe, rva)?;
    let end = offset
        .checked_add(remaining)
        .ok_or(FileIssue::MalformedPe)?;
    let bytes = pe
        .data()
        .read_bytes_at_until(offset..end, 0)
        .map_err(|_| FileIssue::MalformedPe)?;
    if bytes.is_empty() {
        return Err(FileIssue::MalformedPe);
    }
    Ok(bytes)
}

pub(super) fn inspect<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    result: &mut PeEvidence,
) -> Result<(), FileIssue> {
    let Some(directory) = pe.data_directory(object::pe::IMAGE_DIRECTORY_ENTRY_IMPORT) else {
        return Ok(());
    };
    let mut address = directory.virtual_address.get(LE);
    // Descriptors terminate with a zero record; the directory size is not a
    // reliable descriptor count. Both loops have independent structural bounds.
    for index in 0..=MAX_ENTRIES {
        let descriptor = record::<object::pe::ImageImportDescriptor, _, _>(pe, address)?;
        if descriptor.is_null() {
            return Ok(());
        }
        if index == MAX_ENTRIES {
            return Err(FileIssue::ParserLimit);
        }
        let library = library(name(pe, descriptor.name.get(LE))?);
        let original = descriptor.original_first_thunk.get(LE);
        let mut thunk_address = if original == 0 {
            descriptor.first_thunk.get(LE)
        } else {
            original
        };
        loop {
            let thunk = *record::<Pe::ImageThunkData, _, _>(pe, thunk_address)?;
            if thunk.raw() == 0 {
                break;
            }
            if result.import_count as usize >= MAX_ENTRIES {
                return Err(FileIssue::ParserLimit);
            }
            result.import_count += 1;
            if let Some(library) = library {
                result.imported_libraries.insert(library);
            }
            if !thunk.is_ordinal() {
                // PE32+ name RVAs use only the low 31 bits. Reject reserved
                // high bits instead of silently narrowing a malformed value.
                let rva = u32::try_from(thunk.raw())
                    .ok()
                    .filter(|rva| rva & 0x8000_0000 == 0)
                    .ok_or(FileIssue::MalformedPe)?;
                let _hint = record::<object::endian::U16<LE>, _, _>(pe, rva)?;
                let bytes = name(pe, rva.checked_add(2).ok_or(FileIssue::MalformedPe)?)?;
                if let Some(symbol) = symbol(bytes) {
                    result.imported_symbols.insert(symbol);
                }
            }
            thunk_address = thunk_address
                .checked_add(size_of::<Pe::ImageThunkData>() as u32)
                .ok_or(FileIssue::MalformedPe)?;
        }
        address = address
            .checked_add(size_of::<object::pe::ImageImportDescriptor>() as u32)
            .ok_or(FileIssue::MalformedPe)?;
    }
    Err(FileIssue::ParserLimit)
}
