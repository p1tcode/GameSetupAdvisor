//! Small bounded data grammars; no includes, interpolation, tags or scripts.
use super::model::CollectionIssue as Issue;
use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

#[doc(hidden)]
pub fn json(bytes: &[u8]) -> Result<Value, Issue> {
    let bytes = strip_utf8_bom(bytes);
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

const MAX_VDF_TOKENS: usize = 1_048_576;

fn eval_vdf_condition_atom(atom: &str) -> Option<bool> {
    let atom = atom.trim();
    if atom.is_empty() {
        return None;
    }
    let (negate, tag) = if let Some(rest) = atom.strip_prefix('!') {
        (true, rest.trim())
    } else {
        (false, atom)
    };
    if !tag.starts_with('$') || tag.len() < 2 {
        return None;
    }
    let active = matches!(tag.to_ascii_uppercase().as_str(), "$LINUX" | "$POSIX");
    Some(if negate { !active } else { active })
}

fn eval_vdf_condition(raw: &str) -> Option<bool> {
    let inner = raw.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return None;
    }
    if inner.contains("||") {
        let mut any = false;
        for part in inner.split("||") {
            let part = part.trim();
            if part.contains("&&") {
                let mut all = true;
                for sub in part.split("&&") {
                    all &= eval_vdf_condition_atom(sub)?;
                }
                any |= all;
            } else {
                any |= eval_vdf_condition_atom(part)?;
            }
        }
        return Some(any);
    }
    let mut all = true;
    for part in inner.split("&&") {
        all &= eval_vdf_condition_atom(part)?;
    }
    Some(all)
}

fn merge_vdf_value(map: &mut Map<String, Value>, key: String, val: Value) {
    match (map.get_mut(&key), val) {
        (Some(Value::Object(existing)), Value::Object(incoming)) => {
            for (k, v) in incoming {
                merge_vdf_value(existing, k, v);
            }
        }
        (_, val) => {
            map.insert(key, val);
        }
    }
}

#[doc(hidden)]
pub fn vdf(bytes: &[u8]) -> Result<Value, Issue> {
    vdf_with_options(bytes, true)
}

#[doc(hidden)]
pub fn vdf_strict(bytes: &[u8]) -> Result<Value, Issue> {
    vdf_with_options(bytes, false)
}

fn vdf_with_options(bytes: &[u8], allow_duplicates: bool) -> Result<Value, Issue> {
    let bytes = strip_utf8_bom(bytes);
    let owned = String::from_utf8_lossy(bytes);
    let text = owned.strip_prefix('\u{FEFF}').unwrap_or(owned.as_ref());
    let mut words = Vec::<(String, bool)>::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if words.len() >= MAX_VDF_TOKENS {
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
                if c == '\\' {
                    match chars.peek().copied() {
                        Some('\\') => {
                            chars.next();
                            word.push('\\');
                        }
                        Some('"') => {
                            chars.next();
                            word.push('"');
                        }
                        Some('n') => {
                            chars.next();
                            word.push('\n');
                        }
                        Some('t') => {
                            chars.next();
                            word.push('\t');
                        }
                        Some('r') => {
                            chars.next();
                            word.push('\r');
                        }
                        _ => word.push('\\'),
                    }
                } else {
                    word.push(c);
                }
            }
            if !closed {
                return Err(Issue::UnsupportedFormat);
            }
        } else if ch == '[' {
            word.push(ch);
            let mut closed = false;
            for c in chars.by_ref() {
                word.push(c);
                if c == ']' {
                    closed = true;
                    break;
                }
                if c == '\n' || c == '\r' || c == '{' || c == '}' {
                    return Err(Issue::UnsupportedFormat);
                }
            }
            if !closed {
                return Err(Issue::UnsupportedFormat);
            }
        } else {
            word.push(ch);
            while let Some(next) = chars.next_if(|c| !c.is_whitespace() && !matches!(c, '{' | '}'))
            {
                word.push(next);
            }
        }
        words.push((word, ch == '"'));
    }

    fn object(
        words: &[(String, bool)],
        at: &mut usize,
        depth: usize,
        allow_duplicates: bool,
    ) -> Result<Value, Issue> {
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

            let mut include = true;
            let (first_word, first_quoted) = words.get(*at).ok_or(Issue::UnsupportedFormat)?;
            *at += 1;
            let mut word = first_word;
            let mut val_quoted = *first_quoted;

            // Optional conditional between key and `{` block: `"key" [$LINUX] { ... }`
            if !val_quoted && word.starts_with('[') {
                include = eval_vdf_condition(word).ok_or(Issue::UnsupportedFormat)?;
                let next = words.get(*at).ok_or(Issue::UnsupportedFormat)?;
                *at += 1;
                if next.1 || next.0 != "{" {
                    return Err(Issue::UnsupportedFormat);
                }
                word = &next.0;
                val_quoted = next.1;
            }

            let value = if !val_quoted && word == "{" {
                object(words, at, depth + 1, allow_duplicates)?
            } else if !val_quoted && (word == "}" || word.starts_with('[')) {
                return Err(Issue::UnsupportedFormat);
            } else {
                // Optional conditional after `"key" "value" [$LINUX]`
                if let Some((next_word, next_quoted)) = words.get(*at)
                    && !next_quoted
                    && next_word.starts_with('[')
                {
                    include = eval_vdf_condition(next_word).ok_or(Issue::UnsupportedFormat)?;
                    *at += 1;
                }
                Value::String(word.clone())
            };
            if include {
                let norm_key = key.to_ascii_lowercase();
                if allow_duplicates {
                    merge_vdf_value(&mut map, norm_key, value);
                } else if map.insert(norm_key, value).is_some() {
                    return Err(Issue::UnsupportedFormat);
                }
            }
        }
        if depth != 0 {
            return Err(Issue::UnsupportedFormat);
        }
        Ok(Value::Object(map))
    }
    object(&words, &mut 0, 0, allow_duplicates)
}

const MAX_YAML_DEPTH: usize = 32;
const MAX_YAML_LINES: usize = 32_768;
const MAX_YAML_NODES: usize = 65_536;

fn strip_yaml_inline_comment(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        if b == b'\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = true;
            i += 1;
            continue;
        }
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return s[..i].trim_end();
        }
        i += 1;
    }
    s
}

fn parse_yaml_quoted_double(raw: &str) -> Result<String, Issue> {
    let Value::String(s) =
        serde_json::from_str::<Value>(raw).map_err(|_| Issue::UnsupportedFormat)?
    else {
        return Err(Issue::UnsupportedFormat);
    };
    Ok(s)
}

fn parse_yaml_quoted_single(raw: &str) -> Result<String, Issue> {
    let inner = raw
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .ok_or(Issue::UnsupportedFormat)?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
            } else {
                return Err(Issue::UnsupportedFormat);
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_yaml_key(raw_key: &str) -> Result<String, Issue> {
    let raw_key = raw_key.trim();
    if raw_key.is_empty() {
        return Err(Issue::UnsupportedFormat);
    }
    let key = if raw_key.starts_with('\'') {
        parse_yaml_quoted_single(raw_key)?
    } else if raw_key.starts_with('"') {
        parse_yaml_quoted_double(raw_key)?
    } else {
        if raw_key.starts_with(['&', '*', '!', '|', '>', '[', '{', '?', '%', '@', '`', '-']) {
            return Err(Issue::UnsupportedFormat);
        }
        raw_key.to_owned()
    };
    if key.is_empty() || key.chars().any(char::is_control) {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(key)
}

/// Split a YAML mapping line (`key: value` or `key:`) at the first `:` followed by
/// whitespace or end-of-line, preserving colons inside unquoted values/titles.
fn split_yaml_mapping(trimmed: &str) -> Option<(&str, &str)> {
    let bytes = trimmed.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        if b == b'\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = true;
            i += 1;
            continue;
        }
        if b == b':' && (i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace()) {
            return Some((&trimmed[..i], trimmed[i + 1..].trim_start()));
        }
        i += 1;
    }
    None
}

fn check_yaml_plain_scalar_safety(raw: &str) -> Result<(), Issue> {
    if raw.starts_with(['&', '*', '!', '?', '%', '@', '`']) || raw == "---" || raw == "..." {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(())
}

fn parse_yaml_scalar(raw: &str, nodes: &mut usize) -> Result<Value, Issue> {
    *nodes = nodes.checked_add(1).ok_or(Issue::Limit)?;
    if *nodes > MAX_YAML_NODES {
        return Err(Issue::Limit);
    }
    let raw = strip_yaml_inline_comment(raw).trim();
    if raw.is_empty() || matches!(raw, "null" | "Null" | "NULL" | "~") {
        return Ok(Value::Null);
    }
    if raw.starts_with('"') {
        return Ok(Value::String(parse_yaml_quoted_double(raw)?));
    }
    if raw.starts_with('\'') {
        return Ok(Value::String(parse_yaml_quoted_single(raw)?));
    }
    if raw.starts_with('{') || raw.starts_with('[') {
        return parse_yaml_flow(raw, 0, nodes);
    }
    check_yaml_plain_scalar_safety(raw)?;
    if matches!(raw, "true" | "True" | "TRUE") {
        return Ok(Value::Bool(true));
    }
    if matches!(raw, "false" | "False" | "FALSE") {
        return Ok(Value::Bool(false));
    }
    Ok(Value::String(raw.to_owned()))
}

fn parse_yaml_flow(input: &str, depth: usize, nodes: &mut usize) -> Result<Value, Issue> {
    if depth > MAX_YAML_DEPTH {
        return Err(Issue::Limit);
    }
    struct Flow<'a> {
        s: &'a str,
        pos: usize,
    }
    impl<'a> Flow<'a> {
        fn skip_ws(&mut self) {
            while let Some(b) = self.s.as_bytes().get(self.pos) {
                if b.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        fn peek(&self) -> Option<u8> {
            self.s.as_bytes().get(self.pos).copied()
        }
        fn parse_quoted_double(&mut self) -> Result<String, Issue> {
            let start = self.pos;
            self.pos += 1;
            let bytes = self.s.as_bytes();
            while self.pos < bytes.len() {
                if bytes[self.pos] == b'\\' {
                    self.pos += 2;
                    continue;
                }
                if bytes[self.pos] == b'"' {
                    self.pos += 1;
                    return parse_yaml_quoted_double(&self.s[start..self.pos]);
                }
                self.pos += 1;
            }
            Err(Issue::UnsupportedFormat)
        }
        fn parse_quoted_single(&mut self) -> Result<String, Issue> {
            let start = self.pos;
            self.pos += 1;
            let bytes = self.s.as_bytes();
            while self.pos < bytes.len() {
                if bytes[self.pos] == b'\'' {
                    if bytes.get(self.pos + 1) == Some(&b'\'') {
                        self.pos += 2;
                        continue;
                    }
                    self.pos += 1;
                    return parse_yaml_quoted_single(&self.s[start..self.pos]);
                }
                self.pos += 1;
            }
            Err(Issue::UnsupportedFormat)
        }
        fn parse_value(&mut self, depth: usize, nodes: &mut usize) -> Result<Value, Issue> {
            if depth > MAX_YAML_DEPTH {
                return Err(Issue::Limit);
            }
            *nodes = nodes.checked_add(1).ok_or(Issue::Limit)?;
            if *nodes > MAX_YAML_NODES {
                return Err(Issue::Limit);
            }
            self.skip_ws();
            match self.peek() {
                Some(b'{') => self.parse_map(depth, nodes),
                Some(b'[') => self.parse_seq(depth, nodes),
                Some(b'"') => Ok(Value::String(self.parse_quoted_double()?)),
                Some(b'\'') => Ok(Value::String(self.parse_quoted_single()?)),
                Some(_) => {
                    let start = self.pos;
                    while let Some(b) = self.peek() {
                        if matches!(b, b',' | b'}' | b']') {
                            break;
                        }
                        self.pos += 1;
                    }
                    let raw = self.s[start..self.pos].trim();
                    if raw.is_empty() || matches!(raw, "null" | "Null" | "NULL" | "~") {
                        return Ok(Value::Null);
                    }
                    check_yaml_plain_scalar_safety(raw)?;
                    if matches!(raw, "true" | "True" | "TRUE") {
                        return Ok(Value::Bool(true));
                    }
                    if matches!(raw, "false" | "False" | "FALSE") {
                        return Ok(Value::Bool(false));
                    }
                    Ok(Value::String(raw.to_owned()))
                }
                None => Err(Issue::UnsupportedFormat),
            }
        }
        fn parse_seq(&mut self, depth: usize, nodes: &mut usize) -> Result<Value, Issue> {
            self.pos += 1; // '['
            let mut items = Vec::new();
            loop {
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                let val = self.parse_value(depth + 1, nodes)?;
                items.push(val);
                self.skip_ws();
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                        self.skip_ws();
                        if self.peek() == Some(b']') {
                            self.pos += 1;
                            return Ok(Value::Array(items));
                        }
                    }
                    Some(b']') => {
                        self.pos += 1;
                        return Ok(Value::Array(items));
                    }
                    _ => return Err(Issue::UnsupportedFormat),
                }
            }
        }
        fn parse_map(&mut self, depth: usize, nodes: &mut usize) -> Result<Value, Issue> {
            self.pos += 1; // '{'
            let mut map = Map::new();
            loop {
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(Value::Object(map));
                }
                let key = match self.peek() {
                    Some(b'"') => self.parse_quoted_double()?,
                    Some(b'\'') => self.parse_quoted_single()?,
                    Some(_) => {
                        let start = self.pos;
                        while let Some(b) = self.peek() {
                            if b == b':' || matches!(b, b',' | b'}' | b']') {
                                break;
                            }
                            self.pos += 1;
                        }
                        parse_yaml_key(self.s[start..self.pos].trim())?
                    }
                    None => return Err(Issue::UnsupportedFormat),
                };
                self.skip_ws();
                if self.peek() != Some(b':') {
                    return Err(Issue::UnsupportedFormat);
                }
                self.pos += 1;
                self.skip_ws();
                let val = if matches!(self.peek(), Some(b',' | b'}')) {
                    Value::Null
                } else {
                    self.parse_value(depth + 1, nodes)?
                };
                if map.insert(key, val).is_some() {
                    return Err(Issue::UnsupportedFormat);
                }
                self.skip_ws();
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                        self.skip_ws();
                        if self.peek() == Some(b'}') {
                            self.pos += 1;
                            return Ok(Value::Object(map));
                        }
                    }
                    Some(b'}') => {
                        self.pos += 1;
                        return Ok(Value::Object(map));
                    }
                    _ => return Err(Issue::UnsupportedFormat),
                }
            }
        }
    }

    let mut flow = Flow {
        s: input.trim(),
        pos: 0,
    };
    let val = flow.parse_value(depth, nodes)?;
    flow.skip_ws();
    if flow.pos != flow.s.len() {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(val)
}

#[derive(Clone, Copy)]
struct YamlLine<'a> {
    indent: usize,
    raw: &'a str,
    trimmed: &'a str,
    is_blank_or_comment: bool,
}

fn next_significant<'a>(lines: &[YamlLine<'a>], mut at: usize) -> Option<(usize, YamlLine<'a>)> {
    while let Some(line) = lines.get(at) {
        if !line.is_blank_or_comment {
            return Some((at, *line));
        }
        at += 1;
    }
    None
}

fn parse_block_scalar(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    parent_indent: usize,
    spec: &str,
) -> Result<Value, Issue> {
    let folded = spec.starts_with('>');
    let rest = &spec[1..];
    let mut chomp = '\0';
    let mut explicit_indent: Option<usize> = None;
    for ch in rest.chars() {
        match ch {
            '-' | '+' if chomp == '\0' => chomp = ch,
            '1'..='9' if explicit_indent.is_none() => {
                explicit_indent = Some((ch as u8 - b'0') as usize);
            }
            c if c.is_ascii_whitespace() => break,
            '#' => break,
            _ => return Err(Issue::UnsupportedFormat),
        }
    }

    // Determine content indentation
    let mut content_indent = explicit_indent.map(|d| parent_indent + d);
    if content_indent.is_none() {
        let mut scan = *at;
        while let Some(line) = lines.get(scan) {
            if line.raw.trim().is_empty() {
                scan += 1;
                continue;
            }
            if line.indent > parent_indent {
                content_indent = Some(line.indent);
            }
            break;
        }
    }

    let Some(base_indent) = content_indent else {
        return Ok(Value::String(String::new()));
    };

    let mut collected: Vec<String> = Vec::new();
    while let Some(line) = lines.get(*at) {
        if line.raw.trim().is_empty() {
            let ascii_spaces = line.raw.bytes().take_while(|&b| b == b' ').count();
            if ascii_spaces >= base_indent && line.raw.is_char_boundary(base_indent) {
                collected.push(line.raw[base_indent..].to_owned());
            } else {
                collected.push(String::new());
            }
            *at += 1;
            continue;
        }
        if line.indent < base_indent {
            break;
        }
        if !line.raw.is_char_boundary(base_indent) {
            return Err(Issue::UnsupportedFormat);
        }
        collected.push(line.raw[base_indent..].to_owned());
        *at += 1;
    }

    let mut trailing_blanks = 0;
    while collected.last().is_some_and(String::is_empty) {
        collected.pop();
        trailing_blanks += 1;
    }

    if collected.is_empty() && trailing_blanks == 0 {
        return Ok(Value::String(String::new()));
    }

    let mut out = if folded {
        let mut s = String::new();
        for (i, line) in collected.iter().enumerate() {
            if i > 0 {
                if line.is_empty() || collected[i - 1].is_empty() {
                    s.push('\n');
                } else {
                    s.push(' ');
                }
            }
            s.push_str(line);
        }
        s
    } else {
        collected.join("\n")
    };

    match chomp {
        '-' => {}
        '+' => {
            if !out.is_empty() || trailing_blanks > 0 {
                out.push('\n');
            }
            for _ in 0..trailing_blanks {
                out.push('\n');
            }
        }
        _ => {
            if !out.is_empty() {
                out.push('\n');
            }
        }
    }
    Ok(Value::String(out))
}

fn is_seq_item(trimmed: &str) -> bool {
    trimmed == "-" || trimmed.starts_with("- ")
}

fn scan_yaml_flow_segment(
    segment: &str,
    buf: &mut String,
    stack: &mut Vec<u8>,
    in_single: &mut bool,
    in_double: &mut bool,
    escaped: &mut bool,
) -> Result<bool, Issue> {
    let bytes = segment.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if *in_single {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                *in_single = false;
            }
            i += 1;
            continue;
        }
        if *in_double {
            if *escaped {
                *escaped = false;
            } else if b == b'\\' {
                *escaped = true;
            } else if b == b'"' {
                *in_double = false;
            }
            i += 1;
            continue;
        }
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            buf.push_str(segment[..i].trim_end());
            return Ok(false);
        }
        match b {
            b'\'' => *in_single = true,
            b'"' => *in_double = true,
            b'{' | b'[' => {
                if stack.len() >= MAX_YAML_DEPTH {
                    return Err(Issue::Limit);
                }
                stack.push(b);
            }
            b'}' => {
                if stack.pop() != Some(b'{') {
                    return Err(Issue::UnsupportedFormat);
                }
                if stack.is_empty() {
                    if !strip_yaml_inline_comment(&segment[i + 1..])
                        .trim()
                        .is_empty()
                    {
                        return Err(Issue::UnsupportedFormat);
                    }
                    buf.push_str(&segment[..=i]);
                    return Ok(true);
                }
            }
            b']' => {
                if stack.pop() != Some(b'[') {
                    return Err(Issue::UnsupportedFormat);
                }
                if stack.is_empty() {
                    if !strip_yaml_inline_comment(&segment[i + 1..])
                        .trim()
                        .is_empty()
                    {
                        return Err(Issue::UnsupportedFormat);
                    }
                    buf.push_str(&segment[..=i]);
                    return Ok(true);
                }
            }
            _ => {}
        }
        i += 1;
    }
    if *in_single || *in_double {
        buf.push_str(segment);
    } else {
        buf.push_str(segment.trim_end());
    }
    Ok(false)
}

fn collect_yaml_flow(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    first_raw: &str,
) -> Result<String, Issue> {
    let mut buf = String::new();
    let mut stack = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    if scan_yaml_flow_segment(
        first_raw.trim_start(),
        &mut buf,
        &mut stack,
        &mut in_single,
        &mut in_double,
        &mut escaped,
    )? {
        return Ok(buf);
    }

    while let Some(line) = lines.get(*at) {
        *at += 1;
        if !in_single && !in_double && line.is_blank_or_comment {
            continue;
        }
        if !buf.is_empty() {
            buf.push(' ');
        }
        let seg = if in_single || in_double {
            line.raw.trim_end()
        } else {
            line.trimmed
        };
        if scan_yaml_flow_segment(
            seg,
            &mut buf,
            &mut stack,
            &mut in_single,
            &mut in_double,
            &mut escaped,
        )? {
            return Ok(buf);
        }
    }

    Err(Issue::UnsupportedFormat)
}

fn parse_yaml_node(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    indent: usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<Value, Issue> {
    if depth > MAX_YAML_DEPTH {
        return Err(Issue::Limit);
    }
    let Some((next_idx, next)) = next_significant(lines, *at) else {
        return Ok(Value::Null);
    };
    *at = next_idx;
    if next.indent != indent {
        return Err(Issue::UnsupportedFormat);
    }
    if is_seq_item(next.trimmed) {
        parse_yaml_seq(lines, at, indent, depth, nodes)
    } else if next.trimmed.starts_with(['{', '[']) {
        *at = next_idx + 1;
        let flow = collect_yaml_flow(lines, at, next.trimmed)?;
        parse_yaml_flow(&flow, depth, nodes)
    } else {
        parse_yaml_map(lines, at, indent, depth, nodes)
    }
}

fn parse_yaml_seq(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    indent: usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<Value, Issue> {
    if depth > MAX_YAML_DEPTH {
        return Err(Issue::Limit);
    }
    let mut items = Vec::new();
    while let Some((next_idx, line)) = next_significant(lines, *at) {
        if line.indent < indent {
            break;
        }
        if line.indent != indent {
            return Err(Issue::UnsupportedFormat);
        }
        if !is_seq_item(line.trimmed) {
            break;
        }
        *at = next_idx + 1;
        *nodes = nodes.checked_add(1).ok_or(Issue::Limit)?;
        if *nodes > MAX_YAML_NODES {
            return Err(Issue::Limit);
        }

        let after_dash = line
            .trimmed
            .strip_prefix('-')
            .ok_or(Issue::UnsupportedFormat)?
            .trim_start();
        let after_dash_clean = strip_yaml_inline_comment(after_dash).trim();
        let val = if after_dash_clean.is_empty() {
            if let Some((child_idx, child)) = next_significant(lines, *at)
                && child.indent > indent
            {
                *at = child_idx;
                parse_yaml_node(lines, at, child.indent, depth + 1, nodes)?
            } else {
                Value::Null
            }
        } else if after_dash_clean.starts_with('|') || after_dash_clean.starts_with('>') {
            parse_block_scalar(lines, at, indent, after_dash_clean)?
        } else if is_seq_item(after_dash_clean) {
            // Nested inline sequence item `- - a`
            let mut inner_map = Vec::new();
            let sub_indent = indent + (line.trimmed.len() - after_dash.len());
            // Parse the inline element directly
            let sub_rest = after_dash_clean
                .strip_prefix('-')
                .ok_or(Issue::UnsupportedFormat)?
                .trim_start();
            let sub_clean = strip_yaml_inline_comment(sub_rest).trim();
            inner_map.push(if sub_clean.is_empty() {
                Value::Null
            } else {
                parse_yaml_scalar(sub_clean, nodes)?
            });
            while let Some((sub_idx, sub_line)) = next_significant(lines, *at) {
                if sub_line.indent < sub_indent || !is_seq_item(sub_line.trimmed) {
                    break;
                }
                if sub_line.indent != sub_indent {
                    break;
                }
                *at = sub_idx + 1;
                let rest = sub_line
                    .trimmed
                    .strip_prefix('-')
                    .ok_or(Issue::UnsupportedFormat)?
                    .trim_start();
                let item_rest = strip_yaml_inline_comment(rest).trim();
                inner_map.push(if item_rest.is_empty() {
                    Value::Null
                } else {
                    parse_yaml_scalar(item_rest, nodes)?
                });
            }
            Value::Array(inner_map)
        } else if let Some((raw_key, raw_val)) = split_yaml_mapping(after_dash)
            && !after_dash_clean.starts_with(['"', '\'', '{', '['])
        {
            // Sequence of mappings: `- key: value` followed by indented sibling keys
            let entry_indent = indent + (line.trimmed.len() - after_dash.len());
            let mut map = Map::new();
            let key = parse_yaml_key(raw_key)?;
            let value =
                parse_yaml_mapping_value(lines, at, entry_indent, depth + 1, raw_val, nodes)?;
            map.insert(key, value);
            while let Some((sub_idx, sub_line)) = next_significant(lines, *at) {
                if sub_line.indent < entry_indent {
                    break;
                }
                if sub_line.indent != entry_indent || is_seq_item(sub_line.trimmed) {
                    break;
                }
                *at = sub_idx + 1;
                let (sk, sv) =
                    split_yaml_mapping(sub_line.trimmed).ok_or(Issue::UnsupportedFormat)?;
                let sk = parse_yaml_key(sk)?;
                let sv_parsed =
                    parse_yaml_mapping_value(lines, at, entry_indent, depth + 1, sv, nodes)?;
                if map.insert(sk, sv_parsed).is_some() {
                    return Err(Issue::UnsupportedFormat);
                }
            }
            Value::Object(map)
        } else if after_dash_clean.starts_with(['{', '[']) {
            let flow = collect_yaml_flow(lines, at, after_dash)?;
            parse_yaml_flow(&flow, depth + 1, nodes)?
        } else {
            parse_yaml_scalar(after_dash, nodes)?
        };
        items.push(val);
    }
    Ok(Value::Array(items))
}

fn parse_yaml_mapping_value(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    indent: usize,
    depth: usize,
    raw_val: &str,
    nodes: &mut usize,
) -> Result<Value, Issue> {
    let clean = strip_yaml_inline_comment(raw_val).trim();
    if clean.is_empty() {
        if let Some((child_idx, child)) = next_significant(lines, *at) {
            if child.indent > indent {
                *at = child_idx;
                return parse_yaml_node(lines, at, child.indent, depth + 1, nodes);
            }
            // PyYAML sequence indented at the same column as its parent key:
            // `key:\n- item`
            if child.indent == indent && is_seq_item(child.trimmed) {
                *at = child_idx;
                return parse_yaml_seq(lines, at, child.indent, depth + 1, nodes);
            }
        }
        Ok(Value::Null)
    } else if clean.starts_with('|') || clean.starts_with('>') {
        let spec = strip_yaml_inline_comment(raw_val).trim();
        parse_block_scalar(lines, at, indent, spec)
    } else if clean.starts_with(['{', '[']) {
        let flow = collect_yaml_flow(lines, at, raw_val)?;
        parse_yaml_flow(&flow, depth + 1, nodes)
    } else {
        parse_yaml_scalar(raw_val, nodes)
    }
}

fn parse_yaml_map(
    lines: &[YamlLine<'_>],
    at: &mut usize,
    indent: usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<Value, Issue> {
    if depth > MAX_YAML_DEPTH {
        return Err(Issue::Limit);
    }
    let mut map = Map::new();
    while let Some((next_idx, line)) = next_significant(lines, *at) {
        if line.indent < indent {
            break;
        }
        if line.indent != indent {
            return Err(Issue::UnsupportedFormat);
        }
        if is_seq_item(line.trimmed) {
            break;
        }
        *at = next_idx + 1;
        *nodes = nodes.checked_add(1).ok_or(Issue::Limit)?;
        if *nodes > MAX_YAML_NODES {
            return Err(Issue::Limit);
        }
        let (raw_key, raw_val) =
            split_yaml_mapping(line.trimmed).ok_or(Issue::UnsupportedFormat)?;
        let key = parse_yaml_key(raw_key)?;
        let value = parse_yaml_mapping_value(lines, at, indent, depth, raw_val, nodes)?;
        if map.insert(key, value).is_some() {
            return Err(Issue::UnsupportedFormat);
        }
    }
    Ok(Value::Object(map))
}

#[doc(hidden)]
pub fn yaml(bytes: &[u8]) -> Result<Value, Issue> {
    let bytes = strip_utf8_bom(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| Issue::UnsupportedFormat)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);

    let raw_lines: Vec<&str> = text.lines().collect();
    if raw_lines.len() > MAX_YAML_LINES {
        return Err(Issue::Limit);
    }

    // Trim leading/trailing blank & comment lines via subslice (O(N), no quadratic shifts).
    let mut lines = raw_lines.as_slice();
    while lines
        .first()
        .is_some_and(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    {
        lines = &lines[1..];
    }
    if lines.first().is_some_and(|l| l.trim() == "---") {
        lines = &lines[1..];
    }
    while lines
        .last()
        .is_some_and(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    {
        lines = &lines[..lines.len() - 1];
    }
    if lines.last().is_some_and(|l| l.trim() == "...") {
        lines = &lines[..lines.len() - 1];
    }

    let mut parsed_lines = Vec::with_capacity(lines.len());
    for &raw in lines {
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let after_spaces = &raw[indent..];
        if after_spaces.starts_with('\t') {
            return Err(Issue::UnsupportedFormat);
        }
        let trimmed = after_spaces.trim_end();
        let is_blank_or_comment = trimmed.is_empty() || trimmed.starts_with('#');
        if !is_blank_or_comment && (trimmed == "---" || trimmed == "...") {
            return Err(Issue::UnsupportedFormat);
        }
        parsed_lines.push(YamlLine {
            indent,
            raw,
            trimmed,
            is_blank_or_comment,
        });
    }

    let mut at = 0;
    let mut nodes = 0;
    let Some((first_idx, first)) = next_significant(&parsed_lines, at) else {
        return Ok(Value::Object(Map::new()));
    };
    at = first_idx;
    let value = parse_yaml_node(&parsed_lines, &mut at, first.indent, 0, &mut nodes)?;
    if next_significant(&parsed_lines, at).is_some() {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(value)
}

#[doc(hidden)]
pub fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |value, key| value.get(key))
}
#[doc(hidden)]
pub fn string<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    at(value, keys)?.as_str()
}

const MAX_BINARY_VDF_BYTES: usize = 4 * 1024 * 1024;
const MAX_BINARY_VDF_NODES: usize = 65_536;
const MAX_BINARY_VDF_DEPTH: usize = 16;

fn read_cstr(bytes: &[u8], offset: &mut usize) -> Result<String, Issue> {
    let tail = bytes.get(*offset..).ok_or(Issue::UnsupportedFormat)?;
    let nul = tail
        .iter()
        .position(|&b| b == 0)
        .ok_or(Issue::UnsupportedFormat)?;
    let slice = &tail[..nul];
    *offset += nul + 1;
    Ok(String::from_utf8_lossy(slice).into_owned())
}

fn read_wide_cstr(bytes: &[u8], offset: &mut usize) -> Result<String, Issue> {
    let mut units = Vec::new();
    while let Some(pair) = bytes.get(*offset..*offset + 2) {
        *offset += 2;
        let code = u16::from_le_bytes([pair[0], pair[1]]);
        if code == 0 {
            return Ok(String::from_utf16_lossy(&units));
        }
        units.push(code);
        if units.len() > 32_768 {
            return Err(Issue::Limit);
        }
    }
    Err(Issue::UnsupportedFormat)
}

fn parse_binary_vdf_map(
    bytes: &[u8],
    offset: &mut usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<Value, Issue> {
    if depth > MAX_BINARY_VDF_DEPTH {
        return Err(Issue::Limit);
    }
    let mut map = Map::new();
    while let Some(&tag) = bytes.get(*offset) {
        *offset += 1;
        if tag == 0x08 {
            return Ok(Value::Object(map));
        }
        *nodes = nodes.checked_add(1).ok_or(Issue::Limit)?;
        if *nodes > MAX_BINARY_VDF_NODES {
            return Err(Issue::Limit);
        }
        let key = read_cstr(bytes, offset)?.to_ascii_lowercase();
        let value = match tag {
            0x00 => parse_binary_vdf_map(bytes, offset, depth + 1, nodes)?,
            0x01 => Value::String(read_cstr(bytes, offset)?),
            0x02 => {
                let raw = bytes
                    .get(*offset..*offset + 4)
                    .ok_or(Issue::UnsupportedFormat)?;
                *offset += 4;
                let v = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                Value::Number(i64::from(v).into())
            }
            0x03 => {
                let raw = bytes
                    .get(*offset..*offset + 4)
                    .ok_or(Issue::UnsupportedFormat)?;
                *offset += 4;
                let f = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                serde_json::Number::from_f64(f64::from(f))
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            }
            0x04 | 0x06 => {
                let raw = bytes
                    .get(*offset..*offset + 4)
                    .ok_or(Issue::UnsupportedFormat)?;
                *offset += 4;
                let v = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                Value::Number(u64::from(v).into())
            }
            0x05 => Value::String(read_wide_cstr(bytes, offset)?),
            0x07 => {
                let raw = bytes
                    .get(*offset..*offset + 8)
                    .ok_or(Issue::UnsupportedFormat)?;
                *offset += 8;
                let v = i64::from_le_bytes([
                    raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                ]);
                Value::Number(v.into())
            }
            _ => return Err(Issue::UnsupportedFormat),
        };
        map.insert(key, value);
    }
    if depth == 0 {
        Ok(Value::Object(map))
    } else {
        Err(Issue::UnsupportedFormat)
    }
}

/// Bounded parser for Valve binary KeyValues (`shortcuts.vdf`).
#[doc(hidden)]
pub fn binary_vdf(bytes: &[u8]) -> Result<Value, Issue> {
    if bytes.len() > MAX_BINARY_VDF_BYTES {
        return Err(Issue::TooLarge);
    }
    if bytes.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let mut offset = 0usize;
    let mut nodes = 0usize;
    let val = parse_binary_vdf_map(bytes, &mut offset, 0, &mut nodes)?;
    if offset < bytes.len() {
        return Err(Issue::UnsupportedFormat);
    }
    Ok(val)
}

#[cfg(test)]
mod binary_vdf_tests {
    use super::*;

    #[test]
    fn parses_shortcuts_binary_vdf_and_rejects_truncation() {
        let mut buf = Vec::new();
        buf.push(0x00);
        buf.extend_from_slice(b"shortcuts\0");
        buf.push(0x00);
        buf.extend_from_slice(b"0\0");
        buf.push(0x02);
        buf.extend_from_slice(b"appid\0");
        buf.extend_from_slice(&(-12345i32).to_le_bytes());
        buf.push(0x01);
        buf.extend_from_slice(b"AppName\0");
        buf.extend_from_slice(b"Non-Steam Demo\0");
        buf.push(0x01);
        buf.extend_from_slice(b"Exe\0");
        buf.extend_from_slice(b"\"/games/demo/run.exe\"\0");
        buf.push(0x01);
        buf.extend_from_slice(b"StartDir\0");
        buf.extend_from_slice(b"\"/games/demo\"\0");
        buf.push(0x01);
        buf.extend_from_slice(b"LaunchOptions\0");
        buf.extend_from_slice(b"PROTON_USE_NTSYNC=1 %command%\0");
        buf.push(0x08);
        buf.push(0x08);
        buf.push(0x08);

        let val = binary_vdf(&buf).unwrap();
        let entry = at(&val, &["shortcuts", "0"]).unwrap();
        assert_eq!(string(entry, &["appname"]), Some("Non-Steam Demo"));
        assert_eq!(
            string(entry, &["launchoptions"]),
            Some("PROTON_USE_NTSYNC=1 %command%")
        );
        assert_eq!(entry["appid"].as_i64(), Some(-12345));

        // Truncated binary VDF fails cleanly
        assert!(binary_vdf(&buf[..buf.len() - 4]).is_err());
    }
}

#[cfg(test)]
mod yaml_flow_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_multiline_yaml_flow_mappings_and_sequences() {
        let lutris_yaml = concat!(
            "game:\n",
            "  exe: /games/demo/game.exe\n",
            "wine: { # opening comment\n",
            "  # full line comment inside flow mapping\n",
            "  esync: true,\n",
            "  fsync: false, # inline comment\n",
            "  note: \"{kept: # literal}\",\n",
            "  single: 'it''s [ok] # literal',\n",
            "  utf8: \"Café\"\n",
            "} # closing comment\n",
            "flags: [\n",
            "  \"-novid\",\n",
            "  # comment in seq\n",
            "  '-fullscreen'\n",
            "]\n",
        );
        let parsed_lutris = yaml(lutris_yaml.as_bytes()).unwrap();
        assert_eq!(
            parsed_lutris,
            json!({
                "game": { "exe": "/games/demo/game.exe" },
                "wine": {
                    "esync": true,
                    "fsync": false,
                    "note": "{kept: # literal}",
                    "single": "it's [ok] # literal",
                    "utf8": "Café"
                },
                "flags": ["-novid", "-fullscreen"]
            })
        );

        let bottles_yaml = concat!(
            "Name: Gaming\n",
            "Parameters: {\n",
            "  dxvk: true,\n",
            "  sync: fsync,\n",
            "  nested: {\n",
            "    items: [\n",
            "      one,\n",
            "      two\n",
            "    ]\n",
            "  }\n",
            "}\n",
            "Runner: soda-9.0-1\n",
        );
        let parsed_bottles = yaml(bottles_yaml.as_bytes()).unwrap();
        assert_eq!(
            parsed_bottles,
            json!({
                "Name": "Gaming",
                "Parameters": {
                    "dxvk": true,
                    "sync": "fsync",
                    "nested": { "items": ["one", "two"] }
                },
                "Runner": "soda-9.0-1"
            })
        );

        // Indented flow mapping on next line and sequence items with multiline flow values.
        let seq_and_indented = concat!(
            "indented:\n",
            "  {\n",
            "    a: true\n",
            "  }\n",
            "list:\n",
            "  - {\n",
            "      k: v\n",
            "    }\n",
            "  - [\n",
            "      x,\n",
            "      y\n",
            "    ]\n",
        );
        assert_eq!(
            yaml(seq_and_indented.as_bytes()).unwrap(),
            json!({
                "indented": { "a": true },
                "list": [
                    { "k": "v" },
                    ["x", "y"]
                ]
            })
        );

        // Malformed multiline flow cases still fail cleanly.
        for bad in [
            "wine: {\n  esync: true\n",
            "wine: {\n  esync: true\n]",
            "wine: {\n  esync: true\n} trailing\n",
            "wine: {\n  note: \"unclosed\n}\n",
        ] {
            assert!(yaml(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn yaml_block_scalar_handles_unicode_whitespace_lines_without_panicking() {
        let doc = concat!(
            "script: |\n",
            "    line1\n",
            "  \u{3000}\n",
            "  \u{00A0}\u{00A0}\n",
            "    \u{3000}\n",
            "    line2\n",
        );
        let parsed = yaml(doc.as_bytes()).unwrap();
        assert_eq!(
            parsed,
            json!({
                "script": "line1\n\n\n\u{3000}\nline2\n"
            })
        );
    }
}
