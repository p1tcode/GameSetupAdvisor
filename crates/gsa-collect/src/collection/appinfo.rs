//! Bounded Steam appinfo v28/v29 and sharded v42 container and binary KeyValues decoding.
//! Only requested records are decoded; access-token/header fields are discarded.
use super::{
    formats,
    io::{Data, Host, Kind},
    model::CollectionIssue as Issue,
};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    path::Path,
};

pub const PLAY_MANIFEST: u32 = 891390;
pub const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_APPS: usize = 262_144;
const MAX_SHARDS: usize = 4096;
const V42_HEADER_BYTES: usize = 44;
const V42_ENTRY_MIN_BYTES: usize = 80;

fn read_single_bytes(
    host: &(impl Host + ?Sized),
    path: &Path,
    max_bytes: u64,
) -> Result<Data, Issue> {
    let mut streamed = Vec::new();
    let mut overflow = false;
    match host.stream(path, &mut |chunk| {
        if streamed.len() as u64 + chunk.len() as u64 > max_bytes {
            overflow = true;
            return Err(Issue::TooLarge);
        }
        streamed.extend_from_slice(chunk);
        Ok(())
    }) {
        Ok(meta) => Ok(Data {
            bytes: streamed,
            hash: meta.hash,
        }),
        Err(Issue::TooLarge) if overflow => Err(Issue::TooLarge),
        // Fallback for Host mocks that only implement `read` and leave `stream` unimplemented.
        Err(Issue::UnsupportedFormat) => host.read(path, max_bytes),
        Err(issue) => Err(issue),
    }
}

fn is_shard_filename(name: &str) -> bool {
    name.strip_prefix("appinfo_")
        .and_then(|rest| rest.strip_suffix(".vdf"))
        .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn read_sharded(
    host: &(impl Host + ?Sized),
    sharded_dir: &Path,
    shard_names: Vec<String>,
    ids: &BTreeSet<u32>,
) -> Result<(BTreeMap<u32, Value>, Data), Issue> {
    if shard_names.len() > MAX_SHARDS {
        return Err(Issue::Limit);
    }
    let mut sorted = shard_names;
    sorted.sort();
    let mut total_bytes: u64 = 0;
    let mut hasher = Sha256::new();
    let mut result = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut left = 262_144usize;
    let mut text_left = 16 * 1024 * 1024usize;
    for name in sorted {
        let remaining = MAX_BYTES.checked_sub(total_bytes).ok_or(Issue::TooLarge)?;
        let shard = read_single_bytes(host, &sharded_dir.join(&name), remaining)?;
        total_bytes = total_bytes
            .checked_add(shard.bytes.len() as u64)
            .ok_or(Issue::Limit)?;
        if total_bytes > MAX_BYTES {
            return Err(Issue::TooLarge);
        }
        hasher.update(name.as_bytes());
        hasher.update(b"\0");
        hasher.update(shard.hash.as_bytes());
        hasher.update(b"\n");
        decode_into(
            &shard.bytes,
            ids,
            &mut seen,
            &mut left,
            &mut text_left,
            &mut result,
        )?;
    }
    Ok((
        result,
        Data {
            bytes: Vec::new(),
            hash: format!("{:x}", hasher.finalize()),
        },
    ))
}

pub fn read(
    host: &(impl Host + ?Sized),
    path: &Path,
    ids: &BTreeSet<u32>,
) -> Result<(BTreeMap<u32, Value>, Data), Issue> {
    let mut deferred_dir_err = None;
    if path.file_name() == Some(OsStr::new("appinfo.vdf")) {
        let sharded_dir = path.with_file_name("appinfo");
        match host.list(&sharded_dir) {
            Ok(entries) => {
                let shard_names: Vec<String> = entries
                    .into_iter()
                    .filter(|entry| entry.kind == Kind::File)
                    .filter_map(|entry| entry.name.to_str().map(str::to_owned))
                    .filter(|name| is_shard_filename(name))
                    .collect();
                if !shard_names.is_empty() {
                    return read_sharded(host, &sharded_dir, shard_names, ids);
                }
            }
            Err(Issue::Missing) => {}
            Err(Issue::Cancelled) => return Err(Issue::Cancelled),
            Err(err) => deferred_dir_err = Some(err),
        }
    }
    match read_single_bytes(host, path, MAX_BYTES) {
        Ok(data) => {
            let values = decode(&data.bytes, ids)?;
            Ok((values, data))
        }
        Err(Issue::Missing) => Err(deferred_dir_err.unwrap_or(Issue::Missing)),
        Err(err) => Err(err),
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
fn read_le_u32(slice: &[u8], offset: usize) -> Result<u32, Issue> {
    let end = offset.checked_add(4).ok_or(Issue::Limit)?;
    let bytes: [u8; 4] = slice
        .get(offset..end)
        .ok_or(Issue::UnsupportedFormat)?
        .try_into()
        .map_err(|_| Issue::UnsupportedFormat)?;
    Ok(u32::from_le_bytes(bytes))
}

fn decode_kv_record(
    id: u32,
    kv_bytes: &[u8],
    keys: Option<&[String]>,
    left: &mut usize,
    text_left: &mut usize,
    result: &mut BTreeMap<u32, Value>,
) -> Result<(), Issue> {
    let mut values = Cursor {
        data: kv_bytes,
        at: 0,
    };
    let value = values.object(keys, 0, left, text_left)?;
    if values.at != values.data.len()
        || formats::at(&value, &["appinfo", "appid"]).and_then(Value::as_u64) != Some(u64::from(id))
    {
        return Err(Issue::UnsupportedFormat);
    }
    result.insert(id, value);
    Ok(())
}

fn decode_v42_shard(
    bytes: &[u8],
    mut cursor: Cursor<'_>,
    ids: &BTreeSet<u32>,
    seen: &mut BTreeSet<u32>,
    left: &mut usize,
    text_left: &mut usize,
    result: &mut BTreeMap<u32, Value>,
) -> Result<(), Issue> {
    let _universe = cursor.u32()?;
    let shard_index = cursor.u32()?;
    let shard_count = cursor.u32()?;
    if shard_count as usize > MAX_SHARDS {
        return Err(Issue::Limit);
    }
    if shard_count == 0 || shard_index >= shard_count {
        return Err(Issue::UnsupportedFormat);
    }
    let entry_count = cursor.u32()? as usize;
    if entry_count > MAX_APPS {
        return Err(Issue::Limit);
    }
    let index_bytes = cursor.u32()? as usize;
    let string_count = cursor.u32()? as usize;
    if string_count > 65536 {
        return Err(Issue::Limit);
    }
    let string_bytes = cursor.u32()? as usize;
    let payload_bytes = cursor.u32()? as usize;
    let _header_tail = cursor.take(8)?;

    let index_start = V42_HEADER_BYTES;
    let string_start = index_start.checked_add(index_bytes).ok_or(Issue::Limit)?;
    let payload_start = string_start.checked_add(string_bytes).ok_or(Issue::Limit)?;
    let total_len = payload_start
        .checked_add(payload_bytes)
        .ok_or(Issue::Limit)?;
    if total_len != bytes.len() {
        return Err(Issue::UnsupportedFormat);
    }
    if string_bytes < string_count || (string_count == 0 && string_bytes != 0) {
        return Err(Issue::UnsupportedFormat);
    }

    let index_slice = bytes
        .get(index_start..string_start)
        .ok_or(Issue::UnsupportedFormat)?;
    let mut ipos = 0usize;
    let mut matches: Vec<(u32, usize, usize)> = Vec::new();
    for _ in 0..entry_count {
        let head_end = ipos.checked_add(V42_ENTRY_MIN_BYTES).ok_or(Issue::Limit)?;
        let entry = index_slice
            .get(ipos..head_end)
            .ok_or(Issue::UnsupportedFormat)?;
        let id = read_le_u32(entry, 0)?;
        if id == 0 {
            return Err(Issue::UnsupportedFormat);
        }
        if !seen.insert(id) {
            return Err(Issue::Ambiguous);
        }
        if seen.len() > MAX_APPS {
            return Err(Issue::Limit);
        }
        let data_offset = read_le_u32(entry, 4)? as usize;
        let data_size = read_le_u32(entry, 8)? as usize;
        if data_size < 20 {
            return Err(Issue::UnsupportedFormat);
        }
        let data_end = data_offset.checked_add(data_size).ok_or(Issue::Limit)?;
        if data_end > payload_bytes {
            return Err(Issue::UnsupportedFormat);
        }
        let dep_count = read_le_u32(entry, 62)? as usize;
        if dep_count > 65536 {
            return Err(Issue::Limit);
        }
        let extra = dep_count.checked_mul(4).ok_or(Issue::Limit)?;
        let entry_len = V42_ENTRY_MIN_BYTES.checked_add(extra).ok_or(Issue::Limit)?;
        let next_ipos = ipos.checked_add(entry_len).ok_or(Issue::Limit)?;
        if next_ipos > index_slice.len() {
            return Err(Issue::UnsupportedFormat);
        }
        ipos = next_ipos;
        if ids.contains(&id) {
            if data_size > 2 * 1024 * 1024 {
                return Err(Issue::TooLarge);
            }
            matches.push((id, data_offset, data_size));
        }
    }
    if ipos != index_slice.len() {
        return Err(Issue::UnsupportedFormat);
    }
    if matches.is_empty() {
        return Ok(());
    }

    let mut table = Cursor {
        data: bytes
            .get(string_start..payload_start)
            .ok_or(Issue::UnsupportedFormat)?,
        at: 0,
    };
    let mut names = Vec::with_capacity(string_count);
    for _ in 0..string_count {
        names.push(table.string()?);
    }
    if table.at != table.data.len() {
        return Err(Issue::UnsupportedFormat);
    }

    let payload = bytes
        .get(payload_start..total_len)
        .ok_or(Issue::UnsupportedFormat)?;
    for (id, data_offset, data_size) in matches {
        let data_end = data_offset.checked_add(data_size).ok_or(Issue::Limit)?;
        let record = payload
            .get(data_offset..data_end)
            .ok_or(Issue::UnsupportedFormat)?;
        let kv_bytes = record.get(20..).ok_or(Issue::UnsupportedFormat)?;
        decode_kv_record(id, kv_bytes, Some(&names), left, text_left, result)?;
    }
    Ok(())
}

fn decode_into(
    bytes: &[u8],
    ids: &BTreeSet<u32>,
    seen: &mut BTreeSet<u32>,
    left: &mut usize,
    text_left: &mut usize,
    result: &mut BTreeMap<u32, Value>,
) -> Result<(), Issue> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Issue::TooLarge);
    }
    let mut cursor = Cursor { data: bytes, at: 0 };
    let magic = cursor.u32()?;
    if magic == 0x0756_442A {
        return decode_v42_shard(bytes, cursor, ids, seen, left, text_left, result);
    }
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
            decode_kv_record(id, &record[60..], keys.as_deref(), left, text_left, result)?;
        }
    }
    if cursor.at != end {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(())
}

pub fn decode(bytes: &[u8], ids: &BTreeSet<u32>) -> Result<BTreeMap<u32, Value>, Issue> {
    let mut result = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut left = 262_144;
    let mut text_left = 16 * 1024 * 1024usize;
    decode_into(
        bytes,
        ids,
        &mut seen,
        &mut left,
        &mut text_left,
        &mut result,
    )?;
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
    if version == 0x2a {
        let mut str_table = Vec::new();
        for key in &keys {
            str_table.extend(key.as_bytes());
            str_table.push(0);
        }
        let mut index = Vec::with_capacity(records.len() * V42_ENTRY_MIN_BYTES);
        let mut payload = Vec::new();
        for (id, value) in records {
            let offset = payload.len() as u32;
            let start = payload.len();
            payload.extend([0u8; 20]);
            encode(value, Some(keys.as_slice()), &mut payload);
            let data_size = (payload.len() - start) as u32;
            let mut entry = [0u8; V42_ENTRY_MIN_BYTES];
            entry[0..4].copy_from_slice(&id.to_le_bytes());
            entry[4..8].copy_from_slice(&offset.to_le_bytes());
            entry[8..12].copy_from_slice(&data_size.to_le_bytes());
            index.extend_from_slice(&entry);
        }
        let mut bytes = (0x0756_442Au32).to_le_bytes().to_vec();
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend((records.len() as u32).to_le_bytes());
        bytes.extend((index.len() as u32).to_le_bytes());
        bytes.extend((keys.len() as u32).to_le_bytes());
        bytes.extend((str_table.len() as u32).to_le_bytes());
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(index);
        bytes.extend(str_table);
        bytes.extend(payload);
        return bytes;
    }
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
