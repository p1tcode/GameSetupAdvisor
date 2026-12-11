use super::appinfo::*;
use super::model::CollectionIssue as Issue;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn cache_versions_project_requested_records_and_reject_every_truncation() {
    let record = json!({"appinfo":{"appid":42,"common":{"type":"Game","oslist":"windows"}}});
    for version in [0x28, 0x29] {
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
    for version in [0x28, 0x29] {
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
    let bytes = fixture(
        0x28,
        &[(
            42,
            json!({"appinfo":{"appid":42,"large":"a".repeat(2*1024*1024)}}),
        )],
    );
    assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::TooLarge));
    // v29 reuses string-table keys: decoded text must have its own budget.
    let huge_key = "k".repeat(65535);
    let repeated: serde_json::Map<String, serde_json::Value> = (0..300)
        .map(|i| (i.to_string(), json!({huge_key.clone():"v"})))
        .collect();
    let bytes = fixture(
        0x29,
        &[(42, json!({"appinfo":{"appid":42,"repeated":repeated}}))],
    );
    assert_eq!(decode(&bytes, &BTreeSet::from([42])), Err(Issue::Limit));
}
