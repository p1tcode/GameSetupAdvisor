//! Bounded ELF data decoding for native Linux binaries (`DT_NEEDED`). Never loads or executes the image.

use super::model::{Architecture, FileIssue};
use object::{
    Object,
    read::{
        ReadRef,
        elf::{ElfFile, FileHeader},
    },
};
use std::{
    cell::Cell,
    collections::BTreeSet,
    io::{Cursor, Read, Seek},
};

const MAX_ENTRIES: usize = 16_384;
const MAX_LIB_NAME_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElfLibrary {
    OpenGl,
    Vulkan,
    Sdl,
    OpenVr,
    OpenXr,
    AntiCheat,
    Wayland,
    X11,
    PipeWire,
    PulseAudio,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElfEvidence {
    pub is_64_bit: bool,
    pub architecture: Architecture,
    pub needed_libraries: BTreeSet<String>,
    pub recognized_libraries: BTreeSet<ElfLibrary>,
}

pub fn parse(bytes: &[u8]) -> Result<ElfEvidence, FileIssue> {
    parse_reader(Cursor::new(bytes))
}

pub fn parse_reader<R: Read + Seek>(source: R) -> Result<ElfEvidence, FileIssue> {
    let issue = Cell::new(None);
    let reader = super::reader::Reader::new(source, &issue)?;
    let result = parse_read(&reader);
    issue.get().map_or(result, Err)
}

fn parse_read<'a, R: ReadRef<'a>>(bytes: R) -> Result<ElfEvidence, FileIssue> {
    match object::FileKind::parse(bytes).map_err(|_| FileIssue::UnsupportedFormat)? {
        object::FileKind::Elf32 => inspect(
            ElfFile::<object::elf::FileHeader32<object::Endianness>, R>::parse(bytes)
                .map_err(|_| FileIssue::MalformedPe)?,
            false,
        ),
        object::FileKind::Elf64 => inspect(
            ElfFile::<object::elf::FileHeader64<object::Endianness>, R>::parse(bytes)
                .map_err(|_| FileIssue::MalformedPe)?,
            true,
        ),
        _ => Err(FileIssue::UnsupportedFormat),
    }
}

fn inspect<'a, Elf: FileHeader, R: ReadRef<'a>>(
    elf: ElfFile<'a, Elf, R>,
    is_64_bit: bool,
) -> Result<ElfEvidence, FileIssue> {
    let mut result = ElfEvidence {
        is_64_bit,
        architecture: match elf.architecture() {
            object::Architecture::I386 => Architecture::X86,
            object::Architecture::X86_64 => Architecture::X86_64,
            object::Architecture::Arm => Architecture::Arm,
            object::Architecture::Aarch64 => Architecture::Aarch64,
            _ => Architecture::Unknown,
        },
        needed_libraries: BTreeSet::new(),
        recognized_libraries: BTreeSet::new(),
    };

    let libraries = elf.import_libraries().map_err(|_| FileIssue::MalformedPe)?;
    for (index, lib) in libraries.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(FileIssue::ParserLimit);
        }
        let lib = lib.map_err(|_| FileIssue::MalformedPe)?;
        let Some(name) = sanitize_soname(lib.name()) else {
            continue;
        };
        if let Some(kind) = classify_library(&name) {
            result.recognized_libraries.insert(kind);
        }
        result.needed_libraries.insert(name);
    }
    Ok(result)
}

fn sanitize_soname(raw: &[u8]) -> Option<String> {
    // Keep only the basename if a DT_NEEDED entry carries a directory path so private paths never leak.
    let base = raw.rsplit(|b| *b == b'/').next()?;
    if base.is_empty() || base.len() > MAX_LIB_NAME_BYTES {
        return None;
    }
    if !base
        .iter()
        .all(|b| b.is_ascii_graphic() && *b != b'\\' && *b != b'\0')
    {
        return None;
    }
    std::str::from_utf8(base).ok().map(str::to_owned)
}

fn classify_library(name: &str) -> Option<ElfLibrary> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("libvulkan.so") {
        Some(ElfLibrary::Vulkan)
    } else if lower.starts_with("libgl.so") || lower.starts_with("libopengl.so") {
        Some(ElfLibrary::OpenGl)
    } else if lower.starts_with("libsdl2") || lower.starts_with("libsdl3") {
        Some(ElfLibrary::Sdl)
    } else if lower.starts_with("libopenvr_api.so") {
        Some(ElfLibrary::OpenVr)
    } else if lower.starts_with("libopenxr_loader.so") {
        Some(ElfLibrary::OpenXr)
    } else if lower.contains("easyanticheat") || lower.contains("battleye") {
        Some(ElfLibrary::AntiCheat)
    } else if lower.starts_with("libwayland-client.so") {
        Some(ElfLibrary::Wayland)
    } else if lower.starts_with("libx11.so") {
        Some(ElfLibrary::X11)
    } else if lower.starts_with("libpipewire") {
        Some(ElfLibrary::PipeWire)
    } else if lower.starts_with("libpulse") {
        Some(ElfLibrary::PulseAudio)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_elf64_with_dt_needed(sonames: &[&str]) -> Vec<u8> {
        let mut dynstr = Vec::from(b"\0".as_slice());
        let mut offsets = Vec::new();
        for name in sonames {
            offsets.push(dynstr.len() as u64);
            dynstr.extend_from_slice(name.as_bytes());
            dynstr.push(0);
        }

        // Layout:
        // 0x000..0x040: ELF64 header
        // 0x200..0x200+dyn_size: .dynamic
        // 0x400..0x400+dynstr.len(): .dynstr
        // 0x600..: .shstrtab
        // 0x800..: section headers (4 sections: NULL, .dynamic, .dynstr, .shstrtab)
        let dyn_entries = sonames.len() + 1;
        let dyn_size = (dyn_entries * 16) as u64;
        let shstrtab = b"\0.dynamic\0.dynstr\0.shstrtab\0";
        let mut data = vec![0u8; 0x900];

        let put_u16 = |buf: &mut [u8], at: usize, v: u16| {
            buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
        };
        let put_u32 = |buf: &mut [u8], at: usize, v: u32| {
            buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
        };
        let put_u64 = |buf: &mut [u8], at: usize, v: u64| {
            buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
        };

        // e_ident
        data[0..4].copy_from_slice(b"\x7fELF");
        data[4] = 2; // ELFCLASS64
        data[5] = 1; // ELFDATA2LSB
        data[6] = 1; // EV_CURRENT
        put_u16(&mut data, 16, 3); // ET_DYN
        put_u16(&mut data, 18, 62); // EM_X86_64
        put_u32(&mut data, 20, 1); // EV_CURRENT
        put_u64(&mut data, 40, 0x800); // e_shoff
        put_u16(&mut data, 52, 64); // e_ehsize
        put_u16(&mut data, 58, 64); // e_shentsize
        put_u16(&mut data, 60, 4); // e_shnum
        put_u16(&mut data, 62, 3); // e_shstrndx

        for (i, off) in offsets.iter().enumerate() {
            let at = 0x200 + i * 16;
            put_u64(&mut data, at, 1); // DT_NEEDED
            put_u64(&mut data, at + 8, *off);
        }
        // DT_NULL at end is already zeros.

        data[0x400..0x400 + dynstr.len()].copy_from_slice(&dynstr);
        data[0x600..0x600 + shstrtab.len()].copy_from_slice(shstrtab);

        // Section 1: .dynamic (SHT_DYNAMIC = 6, sh_link = 2 (.dynstr))
        let sh1 = 0x800 + 64;
        put_u32(&mut data, sh1, 1); // ".dynamic"
        put_u32(&mut data, sh1 + 4, 6); // SHT_DYNAMIC
        put_u64(&mut data, sh1 + 16, 0x200); // sh_addr
        put_u64(&mut data, sh1 + 24, 0x200); // sh_offset
        put_u64(&mut data, sh1 + 32, dyn_size); // sh_size
        put_u32(&mut data, sh1 + 40, 2); // sh_link -> .dynstr
        put_u64(&mut data, sh1 + 48, 8); // sh_addralign
        put_u64(&mut data, sh1 + 56, 16); // sh_entsize

        // Section 2: .dynstr (SHT_STRTAB = 3)
        let sh2 = 0x800 + 128;
        put_u32(&mut data, sh2, 10); // ".dynstr"
        put_u32(&mut data, sh2 + 4, 3); // SHT_STRTAB
        put_u64(&mut data, sh2 + 16, 0x400);
        put_u64(&mut data, sh2 + 24, 0x400);
        put_u64(&mut data, sh2 + 32, dynstr.len() as u64);
        put_u64(&mut data, sh2 + 48, 1);

        // Section 3: .shstrtab (SHT_STRTAB = 3)
        let sh3 = 0x800 + 192;
        put_u32(&mut data, sh3, 18); // ".shstrtab"
        put_u32(&mut data, sh3 + 4, 3); // SHT_STRTAB
        put_u64(&mut data, sh3 + 24, 0x600);
        put_u64(&mut data, sh3 + 32, shstrtab.len() as u64);
        put_u64(&mut data, sh3 + 48, 1);

        data
    }

    #[test]
    fn elf64_dt_needed_parses_and_strips_private_directory_prefixes() {
        let bytes = build_elf64_with_dt_needed(&[
            "libvulkan.so.1",
            "libSDL2-2.0.so.0",
            "/PRIVATE/secret/libopenxr_loader.so.1",
            "libeasyanticheat.so",
        ]);
        let ev = parse(&bytes).unwrap();
        assert!(ev.is_64_bit);
        assert_eq!(ev.architecture, Architecture::X86_64);
        assert_eq!(
            ev.needed_libraries,
            [
                "libSDL2-2.0.so.0".to_owned(),
                "libeasyanticheat.so".to_owned(),
                "libopenxr_loader.so.1".to_owned(),
                "libvulkan.so.1".to_owned(),
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(
            ev.recognized_libraries,
            [
                ElfLibrary::Vulkan,
                ElfLibrary::Sdl,
                ElfLibrary::OpenXr,
                ElfLibrary::AntiCheat,
            ]
            .into_iter()
            .collect()
        );
        assert!(!ev.needed_libraries.iter().any(|s| s.contains("PRIVATE")));
    }

    #[test]
    fn elf_truncations_and_non_elf_reject_cleanly_without_panics() {
        let bytes = build_elf64_with_dt_needed(&["libGL.so.1"]);
        for len in 0..bytes.len() {
            let _ = parse(&bytes[..len]);
        }
        assert_eq!(parse(b"MZ\x90\x00"), Err(FileIssue::UnsupportedFormat));
    }

    #[test]
    fn real_host_elf_binary_parses_in_process() {
        let Ok(file) = std::fs::File::open("/bin/sh") else {
            return;
        };
        let ev = parse_reader(file).unwrap();
        assert!(!ev.needed_libraries.is_empty());
    }
}
