//! Small bounded data grammars; no includes, interpolation, tags or scripts.
use super::model::CollectionIssue as Issue;
use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

pub(crate) fn json(bytes: &[u8]) -> Result<Value, Issue> {
    struct Node<'a> {
        depth: usize,
        remaining: &'a mut usize,
    }
    impl<'de> DeserializeSeed<'de> for Node<'_> {
        type Value = Value;
        fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
            if self.depth > 32 || *self.remaining == 0 {
                return Err(D::Error::custom("structure limit"));
            }
            *self.remaining -= 1;
            d.deserialize_any(self)
        }
    }
    impl<'de> Visitor<'de> for Node<'_> {
        type Value = Value;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded JSON with unique keys")
        }
        fn visit_bool<E: Error>(self, v: bool) -> Result<Value, E> {
            Ok(Value::Bool(v))
        }
        fn visit_i64<E: Error>(self, v: i64) -> Result<Value, E> {
            Ok(Value::Number(v.into()))
        }
        fn visit_u64<E: Error>(self, v: u64) -> Result<Value, E> {
            Ok(Value::Number(v.into()))
        }
        fn visit_f64<E: Error>(self, v: f64) -> Result<Value, E> {
            serde_json::Number::from_f64(v)
                .map(Value::Number)
                .ok_or_else(|| E::custom("number"))
        }
        fn visit_str<E: Error>(self, v: &str) -> Result<Value, E> {
            Ok(Value::String(v.into()))
        }
        fn visit_unit<E: Error>(self) -> Result<Value, E> {
            Ok(Value::Null)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
            let mut values = Vec::new();
            while let Some(v) = a.next_element_seed(Node {
                depth: self.depth + 1,
                remaining: self.remaining,
            })? {
                values.push(v);
            }
            Ok(Value::Array(values))
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
            let mut values = Map::new();
            while let Some(key) = a.next_key::<String>()? {
                if values.contains_key(&key) {
                    return Err(A::Error::custom("duplicate key"));
                }
                let value = a.next_value_seed(Node {
                    depth: self.depth + 1,
                    remaining: self.remaining,
                })?;
                values.insert(key, value);
            }
            Ok(Value::Object(values))
        }
    }
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let value = Node {
        depth: 0,
        remaining: &mut 65_536,
    }
    .deserialize(&mut d)
    .map_err(|_| Issue::UnsupportedFormat)?;
    d.end().map_err(|_| Issue::UnsupportedFormat)?;
    Ok(value)
}

pub(crate) fn vdf(bytes: &[u8]) -> Result<Value, Issue> {
    let text = std::str::from_utf8(bytes).map_err(|_| Issue::UnsupportedFormat)?;
    let mut words = Vec::<(String, bool)>::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if words.len() >= 65_536 {
            return Err(Issue::Limit);
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '{' || ch == '}' {
            words.push((ch.to_string(), false));
            continue;
        }
        let mut word = String::new();
        if ch == '"' {
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '"' {
                    closed = true;
                    break;
                }
                if c == '\\' && chars.peek().is_some_and(|c| matches!(c, '\\' | '"')) {
                    word.push(chars.next().unwrap());
                } else {
                    word.push(c);
                }
            }
            if !closed {
                return Err(Issue::UnsupportedFormat);
            }
        } else {
            word.push(ch);
            while chars
                .peek()
                .is_some_and(|c| !c.is_whitespace() && !matches!(c, '{' | '}'))
            {
                word.push(chars.next().unwrap());
            }
        }
        words.push((word, ch == '"'));
    }
    fn object(words: &[(String, bool)], at: &mut usize, depth: usize) -> Result<Value, Issue> {
        if depth > 32 {
            return Err(Issue::Limit);
        }
        let mut map = Map::new();
        while *at < words.len() {
            let (key, quoted) = &words[*at];
            *at += 1;
            if !quoted && key == "}" {
                if depth == 0 {
                    return Err(Issue::UnsupportedFormat);
                }
                return Ok(Value::Object(map));
            }
            if !quoted && (key == "{" || key.starts_with('[')) {
                return Err(Issue::UnsupportedFormat);
            }
            let (word, quoted) = words.get(*at).ok_or(Issue::UnsupportedFormat)?;
            *at += 1;
            let value = if !quoted && word == "{" {
                object(words, at, depth + 1)?
            } else if !quoted && (word == "}" || word.starts_with('[')) {
                return Err(Issue::UnsupportedFormat);
            } else {
                Value::String(word.clone())
            };
            if map.insert(key.to_ascii_lowercase(), value).is_some() {
                return Err(Issue::UnsupportedFormat);
            }
        }
        if depth != 0 {
            return Err(Issue::UnsupportedFormat);
        }
        Ok(Value::Object(map))
    }
    object(&words, &mut 0, 0)
}

pub(crate) fn yaml(bytes: &[u8]) -> Result<Value, Issue> {
    let text = std::str::from_utf8(bytes).map_err(|_| Issue::UnsupportedFormat)?;
    let lines: Vec<_> = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .collect();
    let lines = if lines.first() == Some(&"---") {
        &lines[1..]
    } else {
        &lines[..]
    };
    if lines.len() > 16_384 {
        return Err(Issue::Limit);
    }
    fn block(
        lines: &[&str],
        at: &mut usize,
        indent: usize,
        depth: usize,
        section: &str,
    ) -> Result<Value, Issue> {
        if depth > 16 {
            return Err(Issue::Limit);
        }
        let mut map = Map::new();
        while let Some(line) = lines.get(*at) {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            if spaces < indent {
                break;
            }
            if spaces != indent || line.contains('\t') {
                return Err(Issue::UnsupportedFormat);
            }
            let (raw_key, raw) = line
                .trim_start()
                .split_once(':')
                .ok_or(Issue::UnsupportedFormat)?;
            let key = if raw_key.starts_with('\'') && raw_key.ends_with('\'') && raw_key.len() >= 2
            {
                let inner = &raw_key[1..raw_key.len() - 1];
                if inner.contains('\'') {
                    return Err(Issue::UnsupportedFormat);
                }
                inner
            } else if raw_key.starts_with('"') && raw_key.ends_with('"') && raw_key.len() >= 2 {
                let inner = &raw_key[1..raw_key.len() - 1];
                if inner.contains(['"', '\\']) {
                    return Err(Issue::UnsupportedFormat);
                }
                inner
            } else {
                raw_key
            };
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.*".contains(&b))
            {
                return Err(Issue::UnsupportedFormat);
            }
            *at += 1;
            let raw = raw.trim();
            let value = if raw.is_empty() {
                if let Some(next) = lines.get(*at) {
                    let next_indent = next.len() - next.trim_start_matches(' ').len();
                    if next_indent > indent {
                        block(lines, at, next_indent, depth + 1, key)?
                    } else {
                        Value::Null
                    }
                } else {
                    Value::Null
                }
            } else if section == "wine"
                && matches!(key, "dxvk" | "vkd3d")
                && matches!(raw, "true" | "True" | "TRUE" | "false" | "False" | "FALSE")
            {
                // Quoted strings stay strings. Only a typed checkbox can support a renderer decision.
                Value::Bool(raw.eq_ignore_ascii_case("true"))
            } else if matches!(raw, "null" | "Null" | "NULL" | "~") {
                Value::Null
            } else if raw == "{}" {
                Value::Object(Map::new())
            } else if raw == "[]" {
                Value::Array(Vec::new())
            } else if raw.starts_with('"') {
                serde_json::from_str(raw).map_err(|_| Issue::UnsupportedFormat)?
            } else if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
                let inner = &raw[1..raw.len() - 1];
                if inner.replace("''", "").contains('\'') {
                    return Err(Issue::UnsupportedFormat);
                }
                Value::String(inner.replace("''", "'"))
            } else if raw.starts_with(['&', '*', '!', '|', '>', '[', '{', '\'', '?', '%', '@', '`'])
                || raw == "-"
                || raw.starts_with("- ")
                || raw == "---"
                || raw.contains(" #")
                || raw.contains(": ")
            {
                return Err(Issue::UnsupportedFormat);
            } else {
                Value::String(raw.into())
            };
            if map.insert(key.into(), value).is_some() {
                return Err(Issue::UnsupportedFormat);
            }
        }
        Ok(Value::Object(map))
    }
    let mut at = 0;
    let value = block(lines, &mut at, 0, 0, "")?;
    if at != lines.len() {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(value)
}

pub(crate) fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |value, key| value.get(key))
}
pub(crate) fn string<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    at(value, keys)?.as_str()
}
