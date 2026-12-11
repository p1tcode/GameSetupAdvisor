use gamesetupadvisor::{
    inspection, launch,
    model::{AnalysisStatus, GameId, Registration},
    privacy::PrivatePath,
};

#[test]
fn blocked_envelope_schema_and_privacy_are_separate_from_phase_one() {
    let registration = Registration {
        id: GameId::try_from("synthetic".to_owned()).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new("/".into()).unwrap(),
        profile: launch::parse("", &[]),
    };
    let report = inspection::inspect(&registration, &["PRIVATE.dll".into()]).unwrap();
    assert_eq!(report.status, AnalysisStatus::Blocked);
    assert!(report.files.is_empty());
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/inspection-v1.json")).unwrap();
    assert_eq!(serde_json::to_value(inspection::schema()).unwrap(), schema);
    let validator = jsonschema::validator_for(&schema).unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert!(validator.is_valid(&json));
    assert!(!json.to_string().contains("PRIVATE"));
    assert_eq!(
        inspection::text(&report),
        include_str!("golden/inspection-blocked.txt")
    );
    for (key, value) in [
        ("schema_version", "v2"),
        ("envelope", "other"),
        ("level1_while_running", "allow"),
    ] {
        let mut invalid = json.clone();
        invalid[key] = value.into();
        assert!(!validator.is_valid(&invalid));
        assert!(serde_json::from_value::<inspection::InspectionReport>(invalid).is_err());
    }
    let mut invalid = json;
    invalid["command_line"] = "private".into();
    assert!(!validator.is_valid(&invalid));
    assert!(serde_json::from_value::<inspection::InspectionReport>(invalid).is_err());
}

#[test]
fn in_process_delay_load_and_component_dlls_are_parsed_without_schema_drift() {
    use gamesetupadvisor::inspection::pe::{self, ComponentLibrary};
    // Build a PE64 fixture with an RVA-based IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT pointing to
    // amd_fidelityfx_dx12.dll (FSR), libxess.dll (XeSS), openvr_api.dll (VR), and
    // EasyAntiCheat_x64.dll (AntiCheat), plus d3d11.dll!D3D11CreateDevice.
    let mut bytes = include_bytes!("fixtures/pe/pe64.bin").to_vec();
    bytes.resize(0x1000, 0);
    // Expand .rdata VirtualSize & SizeOfRawData to 0xE00
    let sec = 0x188;
    bytes[sec + 8..sec + 12].copy_from_slice(&0xE00u32.to_le_bytes());
    bytes[sec + 16..sec + 20].copy_from_slice(&0xE00u32.to_le_bytes());
    // Set directory[13] (IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT) at opt+112+13*8 = 0x108+104 = 0x170
    // RVA 0x1800 -> file offset 0xA00
    bytes[0x170..0x174].copy_from_slice(&0x1800u32.to_le_bytes());
    bytes[0x174..0x178].copy_from_slice(&64u32.to_le_bytes());

    let put_u32 = |buf: &mut [u8], at: usize, v: u32| {
        buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put_u64 = |buf: &mut [u8], at: usize, v: u64| {
        buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
    };

    // 5 delay descriptors (32 bytes each) at offset 0xA00..0xAA0, followed by 32-byte null descriptor
    let entries: [(&[u8], Option<&[u8]>); 5] = [
        (b"d3d11.dll\0", Some(b"D3D11CreateDevice\0")),
        (b"amd_fidelityfx_dx12.dll\0", None),
        (b"libxess.dll\0", None),
        (b"openvr_api.dll\0", None),
        (b"EasyAntiCheat_x64.dll\0", None),
    ];
    let mut str_off = 0xC00usize;
    let mut thunk_off = 0xB00usize;
    for (i, (dll_name, sym_name)) in entries.iter().enumerate() {
        let desc = 0xA00 + i * 32;
        put_u32(&mut bytes, desc, 1); // grAttrs = RVA-based (IMAGE_DELAYLOAD_RVA_BASED)
        put_u32(&mut bytes, desc + 4, 0x1000 + (str_off - 0x200) as u32);
        bytes[str_off..str_off + dll_name.len()].copy_from_slice(dll_name);
        str_off += dll_name.len();

        if let Some(sym) = sym_name {
            let hint_off = str_off;
            str_off += 2; // u16 hint
            bytes[str_off..str_off + sym.len()].copy_from_slice(sym);
            str_off += sym.len();

            put_u32(&mut bytes, desc + 16, 0x1000 + (thunk_off - 0x200) as u32); // pINT
            put_u64(&mut bytes, thunk_off, (0x1000 + (hint_off - 0x200)) as u64);
            thunk_off += 16; // entry + null terminator
        }
    }

    let detailed = pe::parse_detailed(&bytes).unwrap();
    assert_eq!(detailed.delay_import_count, 1);
    assert!(
        detailed
            .evidence
            .imported_libraries
            .contains(&inspection::Library::D3d11)
    );
    assert!(
        detailed
            .evidence
            .imported_symbols
            .contains(&inspection::Symbol::D3d11CreateDevice)
    );
    assert!(
        detailed
            .component_libraries
            .contains(&ComponentLibrary::Fsr)
    );
    assert!(
        detailed
            .component_libraries
            .contains(&ComponentLibrary::Xess)
    );
    assert!(detailed.component_libraries.contains(&ComponentLibrary::Vr));
    assert!(
        detailed
            .component_libraries
            .contains(&ComponentLibrary::AntiCheat)
    );
}
