//! Normal and delay-load imports, resolving each RVA independently (names may span sections).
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

fn resolve_delay_rva(raw: u32, rva_based: bool, image_base: u64) -> Option<u32> {
    if raw == 0 {
        return None;
    }
    if rva_based {
        return Some(raw);
    }
    let raw_u64 = u64::from(raw);
    if raw_u64 >= image_base {
        u32::try_from(raw_u64 - image_base).ok()
    } else {
        Some(raw)
    }
}

fn inspect_thunk_list<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    mut thunk_address: u32,
    library: Option<Library>,
    component: Option<ComponentLibrary>,
    result: &mut DetailedPeEvidence,
    is_delay: bool,
) -> Result<(), FileIssue> {
    loop {
        let thunk = *record::<Pe::ImageThunkData, _, _>(pe, thunk_address)?;
        if thunk.raw() == 0 {
            break;
        }
        if result.evidence.import_count as usize >= MAX_ENTRIES {
            return Err(FileIssue::ParserLimit);
        }
        result.evidence.import_count += 1;
        if is_delay {
            result.delay_import_count += 1;
        }
        if let Some(library) = library {
            result.evidence.imported_libraries.insert(library);
        }
        if let Some(component) = component {
            result.component_libraries.insert(component);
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
                result.evidence.imported_symbols.insert(symbol);
            }
        }
        thunk_address = thunk_address
            .checked_add(size_of::<Pe::ImageThunkData>() as u32)
            .ok_or(FileIssue::MalformedPe)?;
    }
    Ok(())
}

pub(super) fn inspect<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    result: &mut DetailedPeEvidence,
) -> Result<(), FileIssue> {
    if let Some(directory) = pe.data_directory(object::pe::IMAGE_DIRECTORY_ENTRY_IMPORT) {
        let mut address = directory.virtual_address.get(LE);
        // Descriptors terminate with a zero record; the directory size is not a
        // reliable descriptor count. Both loops have independent structural bounds.
        let mut terminated = false;
        for index in 0..=MAX_ENTRIES {
            let descriptor = record::<object::pe::ImageImportDescriptor, _, _>(pe, address)?;
            if descriptor.is_null() {
                terminated = true;
                break;
            }
            if index == MAX_ENTRIES {
                return Err(FileIssue::ParserLimit);
            }
            let dll_bytes = name(pe, descriptor.name.get(LE))?;
            let lib = library(dll_bytes);
            let comp = component_library(dll_bytes);
            let original = descriptor.original_first_thunk.get(LE);
            let thunk_address = if original == 0 {
                descriptor.first_thunk.get(LE)
            } else {
                original
            };
            inspect_thunk_list(pe, thunk_address, lib, comp, result, false)?;
            address = address
                .checked_add(size_of::<object::pe::ImageImportDescriptor>() as u32)
                .ok_or(FileIssue::MalformedPe)?;
        }
        if !terminated {
            return Err(FileIssue::ParserLimit);
        }
    }

    inspect_delay_imports(pe, result)
}

fn inspect_delay_imports<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    result: &mut DetailedPeEvidence,
) -> Result<(), FileIssue> {
    use object::read::pe::ImageOptionalHeader;
    let Some(directory) = pe.data_directory(object::pe::IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT) else {
        return Ok(());
    };
    let mut address = directory.virtual_address.get(LE);
    if address == 0 || file_range(pe, address).is_err() {
        // An unmapped delay-import directory (e.g., synthetic/relocated stubs) is ignored
        // rather than invalidating normal PE imports.
        return Ok(());
    }
    let image_base = pe.nt_headers().optional_header().image_base();
    for index in 0..=MAX_ENTRIES {
        let descriptor = record::<object::pe::ImageDelayloadDescriptor, _, _>(pe, address)?;
        if descriptor.is_null() {
            return Ok(());
        }
        if index == MAX_ENTRIES {
            return Err(FileIssue::ParserLimit);
        }
        let rva_based = descriptor.attributes.get(LE) & object::pe::IMAGE_DELAYLOAD_RVA_BASED != 0;
        let Some(dll_rva) =
            resolve_delay_rva(descriptor.dll_name_rva.get(LE), rva_based, image_base)
        else {
            return Err(FileIssue::MalformedPe);
        };
        let dll_bytes = name(pe, dll_rva)?;
        let lib = library(dll_bytes);
        let comp = component_library(dll_bytes);
        if let Some(int_rva) = resolve_delay_rva(
            descriptor.import_name_table_rva.get(LE),
            rva_based,
            image_base,
        ) {
            inspect_thunk_list(pe, int_rva, lib, comp, result, true)?;
        } else if let Some(comp) = comp {
            if let Some(lib) = lib {
                result.evidence.imported_libraries.insert(lib);
            }
            result.component_libraries.insert(comp);
        }
        address = address
            .checked_add(size_of::<object::pe::ImageDelayloadDescriptor>() as u32)
            .ok_or(FileIssue::MalformedPe)?;
    }
    Err(FileIssue::ParserLimit)
}
