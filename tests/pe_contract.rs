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
