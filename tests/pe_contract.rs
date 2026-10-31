use gamesetupadvisor::inspection::{
    Architecture, EvidenceKind, FixedVersion, Library, PeFormat, Symbol, Unknown, pe,
};

const PE32: &[u8] = include_bytes!("fixtures/pe/pe32.bin");
const PE64: &[u8] = include_bytes!("fixtures/pe/pe64.bin");

#[test]
fn both_pe_formats_have_included_references_and_numeric_versions_only() {
    for (bytes, format, architecture) in [
        (PE32, PeFormat::Pe32, Architecture::X86),
        (PE64, PeFormat::Pe32Plus, Architecture::X86_64),
    ] {
        let result = pe::parse(bytes).unwrap();
        assert_eq!(
            (result.format, result.architecture, result.kind),
            (format, architecture, EvidenceKind::Included)
        );
        assert_eq!(result.import_count, 1);
        assert_eq!(result.export_count, 1);
        assert_eq!(result.imported_libraries, [Library::D3d12].into());
        assert_eq!(result.imported_symbols, [Symbol::D3d12CreateDevice].into());
        assert_eq!(
            result.exported_symbols,
            [Symbol::VkGetInstanceProcAddr].into()
        );
        assert_eq!(
            result.fixed_version,
            Some(FixedVersion {
                file: [1, 2, 3, 4],
                product: [5, 6, 7, 8]
            })
        );
        assert_eq!(result.runtime_use, Unknown::Unknown);
        assert!(!serde_json::to_string(&result).unwrap().contains("PRIVATE"));
    }
}

#[test]
fn truncations_and_bounded_mutation_corpus_never_panic_or_export_private_strings() {
    for original in [PE32, PE64] {
        for length in 0..original.len() {
            let _ = pe::parse(&original[..length]);
        }
        let mut random = 0x45af2391_u64;
        for _ in 0..4096 {
            let mut mutated = original.to_vec();
            for _ in 0..8 {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                let at = random as usize % mutated.len();
                mutated[at] ^= (random >> 32) as u8;
            }
            if let Ok(result) = pe::parse(&mutated) {
                let json = serde_json::to_string(&result).unwrap();
                assert!(json.len() < 4096 && !json.contains("PRIVATE"));
            }
        }
    }
}

#[test]
fn cyclic_resources_and_conflicting_structures_are_bounded() {
    let mut bytes = PE64.to_vec();
    bytes[0x514..0x518].copy_from_slice(&0x80000000u32.to_le_bytes());
    assert!(pe::parse(&bytes).is_err());
    let mut bytes = PE64.to_vec();
    bytes[0x5a8] = 0;
    assert!(pe::parse(&bytes).is_err());
}

#[test]
fn import_names_and_thunks_can_span_sections_with_iat_fallback_and_ordinals() {
    for (original, section, width, ordinal) in [
        (PE32, 0x178, 4, 0x8000_0000u64),
        (PE64, 0x188, 8, 0x8000_0000_0000_0000),
    ] {
        let mut bytes = original.to_vec();
        bytes.resize(0xc00, 0);
        bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        bytes[0xd0..0xd4].copy_from_slice(&0x3000u32.to_le_bytes());
        for (at, value) in [(8, 0x200u32), (12, 0x2000), (16, 0x200), (20, 0xa00)] {
            bytes[section + 40 + at..section + 44 + at].copy_from_slice(&value.to_le_bytes());
        }
        // First descriptor keeps its names in .rdata. The second has no original
        // lookup table and uses a different section for both its DLL and thunks.
        bytes[0x320..0x324].copy_from_slice(&0x2050u32.to_le_bytes());
        bytes[0x324..0x328].copy_from_slice(&0x2020u32.to_le_bytes());
        bytes[0xa20..0xa20 + width].copy_from_slice(&ordinal.to_le_bytes()[..width]);
        bytes[0xa20 + width..0xa20 + width * 2].copy_from_slice(&0x2080u64.to_le_bytes()[..width]);
        bytes[0xa50..0xa5a].copy_from_slice(b"d3d11.dll\0");
        bytes[0xa82..0xa94].copy_from_slice(b"D3D11CreateDevice\0");
        let result = pe::parse(&bytes).unwrap();
        assert_eq!(result.import_count, 3);
        assert_eq!(
            result.imported_libraries,
            [Library::D3d11, Library::D3d12].into()
        );
        assert_eq!(
            result.imported_symbols,
            [Symbol::D3d11CreateDevice, Symbol::D3d12CreateDevice].into()
        );
        assert_eq!(result.export_count, 1);

        if width == 8 {
            let mut reserved = bytes.clone();
            reserved[0x340..0x348].copy_from_slice(&((1u64 << 40) | 0x11a0).to_le_bytes());
            assert!(pe::parse(&reserved).is_err());
        }

        // Missing string terminator within its section must not read the next one.
        bytes[0xa50..0xc00].fill(b'x');
        assert!(pe::parse(&bytes).is_err());
    }
}

#[test]
fn delayed_import_directory_is_outside_the_declared_normal_import_scope() {
    for (original, directories) in [(PE32, 0xf8), (PE64, 0x108)] {
        let mut bytes = original.to_vec();
        let delay = directories + 13 * 8;
        bytes[delay..delay + 4].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
        bytes[delay + 4..delay + 8].copy_from_slice(&64u32.to_le_bytes());
        assert_eq!(pe::parse(&bytes).unwrap(), pe::parse(original).unwrap());
    }
}
