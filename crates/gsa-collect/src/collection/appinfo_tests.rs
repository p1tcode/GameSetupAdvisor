use super::appinfo::*;
use super::model::CollectionIssue as Issue;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn cache_versions_project_requested_records_and_reject_every_truncation() {
    let record = json!({"appinfo":{"appid":42,"common":{"type":"Game","oslist":"windows"}}});
    for version in [0x28, 0x29, 0x2a] {
        let bytes = fixture(
            version,
            &[(42, record.clone()), (43, json!({"appinfo":{"appid":43}}))],
        );
        let decoded = decode(&bytes, &BTreeSet::from([42])).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[&42], record);
        for length in 0..bytes.len() {
            assert!(
                decode(&bytes[..length], &BTreeSet::from([42])).is_err(),
                "accepted truncated v{version:x} at {length}"
            );
        }
        assert!(decode(&bytes, &BTreeSet::from([99])).unwrap().is_empty());
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode(&trailing, &BTreeSet::from([42])).is_err());
        let mut unsupported = bytes;
        unsupported[0] = 0x27;
        assert_eq!(
            decode(&unsupported, &BTreeSet::new()),
            Err(Issue::UnknownVersion)
        );
    }
}

#[test]
fn cache_rejects_duplicates_bad_identity_offsets_indices_and_limits() {
    let record = json!({"appinfo":{"appid":42}});
    for version in [0x28, 0x29, 0x2a] {
        let bytes = fixture(version, &[(42, record.clone()), (42, record.clone())]);
        assert_eq!(decode(&bytes, &BTreeSet::new()), Err(Issue::Ambiguous));
        let bytes = fixture(version, &[(42, json!({"appinfo":{"appid":43}}))]);
        assert_eq!(
            decode(&bytes, &BTreeSet::from([42])),
            Err(Issue::UnsupportedFormat)
        );
        let bytes = fixture(
            version,
            &[(42, json!({"appinfo":{"appid":42,"x":1,"X":2}}))],
        );
        assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::Ambiguous));
        let mut deep = json!(1);
        for _ in 0..34 {
            deep = json!({"nested":deep});
        }
        let bytes = fixture(
            version,
            &[(42, json!({"appinfo":{"appid":42,"deep":deep}}))],
        );
        assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::Limit));
        let bytes = fixture(
            version,
            &[(42, json!({"appinfo":{"appid":42,"long":"a".repeat(65536)}}))],
        );
        assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::Limit));
    }
    let bytes = fixture(0x29, &[(42, record)]);
    for offset in [0, 16, u64::MAX, bytes.len() as u64] {
        let mut bad = bytes.clone();
        bad[8..16].copy_from_slice(&offset.to_le_bytes());
        assert!(decode(&bad, &BTreeSet::from([42])).is_err());
    }
    let mut bad = bytes.clone();
    bad[85..89].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        decode(&bad, &BTreeSet::from([42])),
        Err(Issue::UnsupportedFormat)
    );
    let mut bad = bytes.clone();
    let offset = u64::from_le_bytes(bad[8..16].try_into().unwrap()) as usize;
    bad[offset..offset + 4].copy_from_slice(&65537u32.to_le_bytes());
    assert_eq!(decode(&bad, &BTreeSet::new()), Err(Issue::Limit));
    let mut bad = bytes;
    bad[20..24].copy_from_slice(&59u32.to_le_bytes());
    assert_eq!(
        decode(&bad, &BTreeSet::new()),
        Err(Issue::UnsupportedFormat)
    );
    assert_eq!(
        decode(&vec![0; MAX_BYTES as usize + 1], &BTreeSet::new()),
        Err(Issue::TooLarge)
    );
    for version in [0x28, 0x2a] {
        let bytes = fixture(
            version,
            &[(
                42,
                json!({"appinfo":{"appid":42,"large":"a".repeat(2*1024*1024)}}),
            )],
        );
        assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::TooLarge));
    }
    // v29 and v42 reuse string-table keys: decoded text must have its own budget.
    let huge_key = "k".repeat(65535);
    let repeated: serde_json::Map<String, serde_json::Value> = (0..300)
        .map(|i| (i.to_string(), json!({huge_key.clone():"v"})))
        .collect();
    for version in [0x29, 0x2a] {
        let bytes = fixture(
            version,
            &[(42, json!({"appinfo":{"appid":42,"repeated":repeated}}))],
        );
        assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::Limit));
    }
}

#[test]
fn v42_shards_handle_variable_dep_entries_empty_shards_and_directory_fallback() {
    use super::test_fixtures::Memory;
    use std::path::Path;

    let rec1 = json!({"appinfo":{"appid":100,"common":{"type":"Tool","name":"Proton 11.0"}}});
    let rec2 = json!({"appinfo":{"appid":200,"common":{"type":"Game","name":"Bodycam"}}});

    // Splice dep_count = 2 (8 extra bytes) into entry 0 so entry 1 starts at byte +88.
    let mut shard = fixture(0x2a, &[(100, rec1.clone()), (200, rec2.clone())]);
    shard[20..24].copy_from_slice(&168u32.to_le_bytes()); // index_bytes: 2*80 + 8
    shard[44 + 62..44 + 66].copy_from_slice(&2u32.to_le_bytes()); // dep_count = 2
    let tail = shard.split_off(44 + 80);
    shard.extend_from_slice(&[0xAA; 8]);
    shard.extend_from_slice(&tail);

    let decoded = decode(&shard, &BTreeSet::from([100, 200])).unwrap();
    assert_eq!(decoded[&100], rec1);
    assert_eq!(decoded[&200], rec2);

    let mut host = Memory::default();
    host.put("/steam/appcache/appinfo/appinfo_00.vdf", fixture(0x2a, &[]));
    host.put(
        "/steam/appcache/appinfo/appinfo_1a.vdf",
        fixture(0x2a, &[(100, rec1.clone())]),
    );
    host.put(
        "/steam/appcache/appinfo/appinfo_f3.vdf",
        fixture(0x2a, &[(200, rec2.clone())]),
    );

    let wanted = BTreeSet::from([100, 200, 999]);
    let (map_a, data_a) = read(&host, Path::new("/steam/appcache/appinfo.vdf"), &wanted).unwrap();
    assert_eq!(map_a.len(), 2);
    assert_eq!(map_a[&100], rec1);
    assert_eq!(map_a[&200], rec2);
    assert!(!data_a.hash.is_empty());

    // Stale monolithic appinfo.vdf must not shadow modern sharded appcache/appinfo/.
    host.put(
        "/steam/appcache/appinfo.vdf",
        fixture(0x28, &[(999, json!({"appinfo":{"appid":999}}))]),
    );
    let (map_b, data_b) = read(&host, Path::new("/steam/appcache/appinfo.vdf"), &wanted).unwrap();
    assert_eq!(map_b, map_a);
    assert_eq!(data_b.hash, data_a.hash);

    // Duplicate appid across shards must fail loudly as ambiguous.
    host.put(
        "/steam/appcache/appinfo/appinfo_ff.vdf",
        fixture(0x2a, &[(100, rec1)]),
    );
    assert_eq!(
        read(&host, Path::new("/steam/appcache/appinfo.vdf"), &wanted).err(),
        Some(Issue::Ambiguous)
    );
}
