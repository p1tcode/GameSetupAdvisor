//! Bounded PE data decoding. Never loads or executes the inspected image.
mod imports;

use super::model::*;
use object::{
    LittleEndian as LE, Object,
    read::{
        NameOrOrdinal, ReadRef,
        pe::{
            ImageNtHeaders, PeFile, ResourceDirectory, ResourceDirectoryEntryData, ResourceNameOrId,
        },
    },
};
use std::{
    cell::Cell,
    collections::BTreeSet,
    io::{Cursor, Read, Seek},
};

const MAX_ENTRIES: usize = 16_384;
pub const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComponentLibrary {
    Standard(Library),
    Fsr,
    Xess,
    Vr,
    AntiCheat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailedPeEvidence {
    pub evidence: PeEvidence,
    pub component_libraries: BTreeSet<ComponentLibrary>,
    pub delay_import_count: u32,
}

/// Public for the standalone fuzz target and in-process inspection.
pub fn parse(bytes: &[u8]) -> Result<PeEvidence, FileIssue> {
    parse_detailed(bytes).map(|d| d.evidence)
}

pub fn parse_detailed(bytes: &[u8]) -> Result<DetailedPeEvidence, FileIssue> {
    parse_reader_detailed(Cursor::new(bytes))
}

pub(super) fn parse_reader<R: Read + Seek>(source: R) -> Result<PeEvidence, FileIssue> {
    parse_reader_detailed(source).map(|d| d.evidence)
}

pub(super) fn parse_reader_detailed<R: Read + Seek>(
    source: R,
) -> Result<DetailedPeEvidence, FileIssue> {
    let issue = Cell::new(None);
    let reader = super::reader::Reader::new(source, &issue)?;
    let result = parse_read(&reader);
    // Optional COFF and name-table errors can be ignored by object. An exhausted
    // budget or failed I/O must still invalidate the entire result.
    issue.get().map_or(result, Err)
}

fn parse_read<'a, R: ReadRef<'a>>(bytes: R) -> Result<DetailedPeEvidence, FileIssue> {
    match object::FileKind::parse(bytes).map_err(|_| FileIssue::UnsupportedFormat)? {
        object::FileKind::Pe32 => inspect(
            PeFile::<object::pe::ImageNtHeaders32, R>::parse(bytes).map_err(malformed)?,
            PeFormat::Pe32,
        ),
        object::FileKind::Pe64 => inspect(
            PeFile::<object::pe::ImageNtHeaders64, R>::parse(bytes).map_err(malformed)?,
            PeFormat::Pe32Plus,
        ),
        _ => Err(FileIssue::UnsupportedFormat),
    }
}
fn malformed(_: object::Error) -> FileIssue {
    FileIssue::MalformedPe
}

fn inspect<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: PeFile<'a, Pe, R>,
    format: PeFormat,
) -> Result<DetailedPeEvidence, FileIssue> {
    let mut detailed = DetailedPeEvidence {
        evidence: PeEvidence {
            format,
            architecture: match pe.architecture() {
                object::Architecture::I386 => Architecture::X86,
                object::Architecture::X86_64 => Architecture::X86_64,
                object::Architecture::Arm => Architecture::Arm,
                object::Architecture::Aarch64 => Architecture::Aarch64,
                _ => Architecture::Unknown,
            },
            kind: EvidenceKind::Included,
            import_count: 0,
            export_count: 0,
            imported_libraries: BTreeSet::new(),
            imported_symbols: BTreeSet::new(),
            exported_symbols: BTreeSet::new(),
            fixed_version: None,
            configured_use: Unknown::Unknown,
            runtime_use: Unknown::Unknown,
            component_identity: Unknown::Unknown,
        },
        component_libraries: BTreeSet::new(),
        delay_import_count: 0,
    };
    imports::inspect(&pe, &mut detailed)?;
    for (index, export) in pe.exports().map_err(malformed)?.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(FileIssue::ParserLimit);
        }
        let export = export.map_err(malformed)?;
        detailed.evidence.export_count += 1;
        if let NameOrOrdinal::Name(name) = export.name()
            && let Some(symbol) = symbol(name)
        {
            detailed.evidence.exported_symbols.insert(symbol);
        }
    }
    if let Some(directory) = pe
        .data_directories()
        .resource_directory(pe.data(), &pe.section_table())
        .map_err(malformed)?
    {
        let mut budget = 256usize;
        for entry in directory.root().map_err(malformed)?.entries {
            spend(&mut budget)?;
            if matches!(entry.name_or_id(), ResourceNameOrId::Id(16)) {
                versions(
                    &pe,
                    directory,
                    entry,
                    0,
                    &mut budget,
                    &mut detailed.evidence.fixed_version,
                )?;
            }
        }
    }
    Ok(detailed)
}

fn spend(budget: &mut usize) -> Result<(), FileIssue> {
    *budget = budget.checked_sub(1).ok_or(FileIssue::ParserLimit)?;
    Ok(())
}
fn versions<'a, Pe: ImageNtHeaders, R: ReadRef<'a>>(
    pe: &PeFile<'a, Pe, R>,
    directory: ResourceDirectory<'a>,
    entry: &object::pe::ImageResourceDirectoryEntry,
    depth: u8,
    budget: &mut usize,
    version: &mut Option<FixedVersion>,
) -> Result<(), FileIssue> {
    spend(budget)?;
    if depth > 2 {
        return Err(FileIssue::ParserLimit);
    }
    match entry.data(directory).map_err(malformed)? {
        ResourceDirectoryEntryData::Table(table) => {
            for child in table.entries {
                versions(pe, directory, child, depth + 1, budget, version)?;
            }
        }
        ResourceDirectoryEntryData::Data(data) => {
            if depth != 2 || data.size.get(LE) > 65_536 {
                return Err(FileIssue::MalformedPe);
            }
            let bytes = pe
                .section_table()
                .pe_data_at(pe.data(), data.offset_to_data.get(LE))
                .and_then(|bytes| bytes.get(..data.size.get(LE) as usize))
                .ok_or(FileIssue::MalformedPe)?;
            let value = fixed_version(bytes)?;
            if version.as_ref().is_some_and(|old| old != &value) {
                return Err(FileIssue::MalformedPe);
            }
            *version = Some(value);
        }
    }
    Ok(())
}

fn fixed_version(bytes: &[u8]) -> Result<FixedVersion, FileIssue> {
    let word = |at: usize| {
        bytes
            .get(at..at + 2)
            .and_then(|v| v.try_into().ok())
            .map(u16::from_le_bytes)
            .ok_or(FileIssue::MalformedPe)
    };
    let length = word(0)? as usize;
    if length > bytes.len() || length < 92 || word(2)? != 52 || word(4)? != 0 {
        return Err(FileIssue::MalformedPe);
    }
    for (index, expected) in "VS_VERSION_INFO\0".encode_utf16().enumerate() {
        if word(6 + index * 2)? != expected {
            return Err(FileIssue::MalformedPe);
        }
    }
    let dword = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|v| v.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or(FileIssue::MalformedPe)
    };
    if dword(40)? != 0xfeef04bd || dword(44)? != 0x00010000 {
        return Err(FileIssue::MalformedPe);
    }
    let version = |at| -> Result<[u16; 4], FileIssue> {
        let high = dword(at)?;
        let low = dword(at + 4)?;
        Ok([
            (high >> 16) as u16,
            high as u16,
            (low >> 16) as u16,
            low as u16,
        ])
    };
    Ok(FixedVersion {
        file: version(48)?,
        product: version(56)?,
    })
}

pub(crate) fn component_library(bytes: &[u8]) -> Option<ComponentLibrary> {
    if let Some(standard) = library(bytes) {
        return Some(ComponentLibrary::Standard(standard));
    }
    [
        (b"amd_fidelityfx_dx12.dll".as_slice(), ComponentLibrary::Fsr),
        (b"amd_fidelityfx_vk.dll", ComponentLibrary::Fsr),
        (b"amd_fidelityfx_upscaler_dx12.dll", ComponentLibrary::Fsr),
        (
            b"amd_fidelityfx_framegeneration_dx12.dll",
            ComponentLibrary::Fsr,
        ),
        (b"amd_fidelityfx_dx12_x64.dll", ComponentLibrary::Fsr),
        (b"ffx_fsr2_api_dx12_x64.dll", ComponentLibrary::Fsr),
        (b"ffx_fsr2_api_vk_x64.dll", ComponentLibrary::Fsr),
        (b"ffx_fsr3upscaler_x64.dll", ComponentLibrary::Fsr),
        (b"ffx_fsr3_x64.dll", ComponentLibrary::Fsr),
        (b"libxess.dll", ComponentLibrary::Xess),
        (b"libxess_fg.dll", ComponentLibrary::Xess),
        (b"libxess_dx11.dll", ComponentLibrary::Xess),
        (b"openvr_api.dll", ComponentLibrary::Vr),
        (b"openxr_loader.dll", ComponentLibrary::Vr),
        (b"libovrrt64_1.dll", ComponentLibrary::Vr),
        (b"libovrrt32_1.dll", ComponentLibrary::Vr),
        (b"easyanticheat_x64.dll", ComponentLibrary::AntiCheat),
        (b"easyanticheat_x86.dll", ComponentLibrary::AntiCheat),
        (b"easyanticheat_eos_x64.dll", ComponentLibrary::AntiCheat),
        (b"beclient_x64.dll", ComponentLibrary::AntiCheat),
        (b"beclient.dll", ComponentLibrary::AntiCheat),
        (b"ace_loader.dll", ComponentLibrary::AntiCheat),
        (b"vac.dll", ComponentLibrary::AntiCheat),
        (b"vac64.dll", ComponentLibrary::AntiCheat),
    ]
    .into_iter()
    .find(|(name, _)| bytes.eq_ignore_ascii_case(name))
    .map(|(_, component)| component)
}

fn library(bytes: &[u8]) -> Option<Library> {
    [
        (b"d3d8.dll".as_slice(), Library::D3d8),
        (b"d3d9.dll", Library::D3d9),
        (b"d3d10.dll", Library::D3d10),
        (b"d3d10core.dll", Library::D3d10),
        (b"d3d11.dll", Library::D3d11),
        (b"d3d12.dll", Library::D3d12),
        (b"dxgi.dll", Library::Dxgi),
        (b"opengl32.dll", Library::OpenGl),
        (b"vulkan-1.dll", Library::Vulkan),
        (b"nvapi64.dll", Library::Nvapi),
        (b"nvapi.dll", Library::Nvapi),
        (b"nvngx.dll", Library::Nvngx),
        (b"sl.interposer.dll", Library::Streamline),
    ]
    .into_iter()
    .find(|(name, _)| bytes.eq_ignore_ascii_case(name))
    .map(|(_, library)| library)
}
fn symbol(bytes: &[u8]) -> Option<Symbol> {
    Some(match bytes {
        b"D3D11CreateDevice" => Symbol::D3d11CreateDevice,
        b"D3D12CreateDevice" => Symbol::D3d12CreateDevice,
        b"CreateDXGIFactory" | b"CreateDXGIFactory1" | b"CreateDXGIFactory2" => {
            Symbol::CreateDxgiFactory
        }
        b"vkGetInstanceProcAddr" => Symbol::VkGetInstanceProcAddr,
        b"nvapi_QueryInterface" => Symbol::NvApiQueryInterface,
        b"NVSDK_NGX_D3D12_Init" => Symbol::NvngxD3d12Init,
        b"slInit" => Symbol::SlInit,
        _ => return None,
    })
}
