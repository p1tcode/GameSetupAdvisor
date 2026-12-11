//! Bounded Steam appinfo v28/v29 container and binary KeyValues decoding.
//! Only requested records are decoded; access-token/header fields are discarded.
use super::{
    formats,
    io::{Data, Host},
    model::CollectionIssue as Issue,
};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub const PLAY_MANIFEST: u32 = 891390;
pub const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_APPS: usize = 262_144;

pub fn read(
    host: &(impl Host + ?Sized),
    path: &Path,
    ids: &BTreeSet<u32>,
) -> Result<(BTreeMap<u32, Value>, Data), Issue> {
    let mut streamed = Vec::new();
    let mut overflow = false;
    match host.stream(path, &mut |chunk| {
        if streamed.len() as u64 + chunk.len() as u64 > MAX_BYTES {
            overflow = true;
            return Err(Issue::TooLarge);
        }
        streamed.extend_from_slice(chunk);
        Ok(())
    }) {
        Ok(meta) => {
            let values = decode(&streamed, ids)?;
            Ok((
                values,
                Data {
                    bytes: streamed,
                    hash: meta.hash,
                },
            ))
        }
        Err(Issue::TooLarge) if overflow => Err(Issue::TooLarge),
        // Fallback for Host mocks that only implement `read` and leave `stream` unimplemented.
        Err(Issue::UnsupportedFormat) => {
            let data = host.read(path, MAX_BYTES)?;
            let values = decode(&data.bytes, ids)?;
            Ok((values, data))
        }
        Err(issue) => Err(issue),
    }
}
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Issue> {
        let end = self.at.checked_add(n).ok_or(Issue::Limit)?;
        let value = self
            .data
            .get(self.at..end)
            .ok_or(Issue::UnsupportedFormat)?;
        self.at = end;
        Ok(value)
    }
    fn u32(&mut self) -> Result<u32, Issue> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| Issue::UnsupportedFormat)?;
        Ok(u32::from_le_bytes(bytes))
    }
    fn string(&mut self) -> Result<String, Issue> {
        let rest = self.data.get(self.at..).ok_or(Issue::UnsupportedFormat)?;
        let n = rest
            .iter()
            .take(65536)
            .position(|b| *b == 0)
            .ok_or(Issue::Limit)?;
        let s = String::from_utf8_lossy(self.take(n)?).into_owned();
        self.take(1)?;
        Ok(s)
    }
    fn object(
        &mut self,
        keys: Option<&[String]>,
        depth: usize,
        left: &mut usize,
        text_left: &mut usize,
    ) -> Result<Value, Issue> {
        if depth > 32 {
            return Err(Issue::Limit);
        }
        let mut map = Map::new();
        loop {
            let tag = self.take(1)?[0];
            if tag == 8 {
                return Ok(Value::Object(map));
            }
            *left = left.checked_sub(1).ok_or(Issue::Limit)?;
            let key = if let Some(keys) = keys {
                keys.get(self.u32()? as usize)
                    .ok_or(Issue::UnsupportedFormat)?
                    .clone()
            } else {
                self.string()?
            }
            .to_ascii_lowercase();
            *text_left = text_left.checked_sub(key.len()).ok_or(Issue::Limit)?;
            let value = match tag {
                0 => self.object(keys, depth + 1, left, text_left)?,
                1 => {
                    let value = self.string()?;
                    *text_left = text_left.checked_sub(value.len()).ok_or(Issue::Limit)?;
                    Value::String(value)
                }
                2 => {
                    let bytes: [u8; 4] = self
                        .take(4)?
                        .try_into()
                        .map_err(|_| Issue::UnsupportedFormat)?;
                    Value::from(i32::from_le_bytes(bytes))
                }
                3 | 4 | 6 => {
                    self.take(4)?;
                    Value::Null
                }
                7 => {
                    let bytes: [u8; 8] = self
                        .take(8)?
                        .try_into()
                        .map_err(|_| Issue::UnsupportedFormat)?;
                    Value::from(u64::from_le_bytes(bytes))
                }
                10 => {
                    let bytes: [u8; 8] = self
                        .take(8)?
                        .try_into()
                        .map_err(|_| Issue::UnsupportedFormat)?;
                    Value::from(i64::from_le_bytes(bytes))
                }
                _ => return Err(Issue::UnsupportedFormat),
            };
            if map.insert(key, value).is_some() {
                return Err(Issue::Ambiguous);
            }
        }
    }
}
pub fn decode(bytes: &[u8], ids: &BTreeSet<u32>) -> Result<BTreeMap<u32, Value>, Issue> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Issue::TooLarge);
    }
    let mut cursor = Cursor { data: bytes, at: 0 };
    let magic = cursor.u32()?;
    if !matches!(magic, 0x07564428 | 0x07564429) {
        return Err(Issue::UnknownVersion);
    }
    cursor.u32()?; // Universe; no account data is retained.
    let mut keys = None;
    let end = if magic == 0x07564429 {
        let offset_bytes: [u8; 8] = cursor
            .take(8)?
            .try_into()
            .map_err(|_| Issue::UnsupportedFormat)?;
        let offset = usize::try_from(u64::from_le_bytes(offset_bytes)).map_err(|_| Issue::Limit)?;
        if offset < 20 || offset > bytes.len() {
            return Err(Issue::UnsupportedFormat);
        }
        let mut table = Cursor {
            data: bytes,
            at: offset,
        };
        let count = table.u32()?;
        if count > 65536 {
            return Err(Issue::Limit);
        }
        let mut names = Vec::new();
        for _ in 0..count {
            names.push(table.string()?);
        }
        if table.at != bytes.len() {
            return Err(Issue::UnsupportedFormat);
        }
        keys = Some(names);
        offset
    } else {
        bytes.len()
    };
    cursor.data = &bytes[..end];
    let mut result = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut left = 262144;
    let mut text_left = 16 * 1024 * 1024usize;
    loop {
        let id = cursor.u32()?;
        if id == 0 {
            break;
        }
        if !seen.insert(id) {
            return Err(Issue::Ambiguous);
        }
        if seen.len() > MAX_APPS {
            return Err(Issue::Limit);
        }
        let size = cursor.u32()? as usize;
        // Size excludes the app ID and size fields; v28/v29 add a 60-byte header.
        if size < 60 {
            return Err(Issue::UnsupportedFormat);
        }
        let record = cursor.take(size)?;
        if ids.contains(&id) {
            if size > 2 * 1024 * 1024 {
                return Err(Issue::TooLarge);
            }
            let mut values = Cursor {
                data: &record[60..],
                at: 0,
            };
            let value = values.object(keys.as_deref(), 0, &mut left, &mut text_left)?;
            if values.at != values.data.len()
                || formats::at(&value, &["appinfo", "appid"]).and_then(Value::as_u64)
                    != Some(u64::from(id))
            {
                return Err(Issue::UnsupportedFormat);
            }
            result.insert(id, value);
        }
    }
    if cursor.at != end {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(result)
}

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(feature = "test-fixtures", allow(clippy::unwrap_used))]
pub fn fixture(version: u32, records: &[(u32, Value)]) -> Vec<u8> {
    fn names(value: &Value, keys: &mut BTreeSet<String>) {
        if let Some(map) = value.as_object() {
            for (key, value) in map {
                keys.insert(key.clone());
                names(value, keys);
            }
        }
    }
    fn encode(value: &Value, keys: Option<&[String]>, bytes: &mut Vec<u8>) {
        for (key, value) in value.as_object().unwrap() {
            bytes.push(if value.is_object() {
                0
            } else if value.is_string() {
                1
            } else {
                2
            });
            if let Some(keys) = keys {
                bytes.extend((keys.iter().position(|s| s == key).unwrap() as u32).to_le_bytes());
            } else {
                bytes.extend(key.as_bytes());
                bytes.push(0);
            }
            if value.is_object() {
                encode(value, keys, bytes);
            } else if let Some(s) = value.as_str() {
                bytes.extend(s.as_bytes());
                bytes.push(0);
            } else {
                bytes.extend((value.as_i64().unwrap() as i32).to_le_bytes());
            }
        }
        bytes.push(8);
    }
    let mut names_set = BTreeSet::new();
    for (_, value) in records {
        names(value, &mut names_set);
    }
    let keys: Vec<_> = names_set.into_iter().collect();
    let mut bytes = (0x07564400 | version).to_le_bytes().to_vec();
    bytes.extend(1u32.to_le_bytes());
    if version == 0x29 {
        bytes.extend(0u64.to_le_bytes());
    }
    for (id, value) in records {
        let mut data = vec![0; 60];
        encode(
            value,
            (version == 0x29).then_some(keys.as_slice()),
            &mut data,
        );
        bytes.extend(id.to_le_bytes());
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
    }
    bytes.extend(0u32.to_le_bytes());
    if version == 0x29 {
        let offset = bytes.len() as u64;
        bytes[8..16].copy_from_slice(&offset.to_le_bytes());
        bytes.extend((keys.len() as u32).to_le_bytes());
        for key in keys {
            bytes.extend(key.as_bytes());
            bytes.push(0);
        }
    }
    bytes
}
