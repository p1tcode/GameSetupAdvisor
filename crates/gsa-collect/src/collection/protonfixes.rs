//! Bounded, read-only static inspection of local `umu-protonfixes` gamefix scripts.
//! Never executes Python, never follows symlinks (`Host`), and never exports raw paths.
use super::{
    adapters::{Collector, Configuration},
    discovery::Paths,
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::FactKind;
use std::{collections::BTreeSet, path::PathBuf};

pub(crate) const MAX_PROTONFIX_BYTES: u64 = 64 * 1024;
const MAX_PROTONFIX_LINES: usize = 2048;
const MAX_COMPAT_TOOLS_PER_ROOT: usize = 32;
const MAX_LOCAL_PROTONFIXES: usize = 16;
const MAX_ENV_VARS: usize = 64;
const MAX_LIST_ITEMS: usize = 64;

pub const SOURCE_SELECTED_RUNNER: &str = "Selected runner";
pub const SOURCE_INSTALLED_UMU: &str = "Installed umu-protonfixes";
pub const SOURCE_INSTALLED_GE: &str = "Installed GE-Proton";
pub const SOURCE_INSTALLED_CACHYOS: &str = "Installed CachyOS Proton";
pub const SOURCE_INSTALLED_COMPAT: &str = "Installed compatibility tool";

#[doc(hidden)]
pub fn is_allowed_source_kind(kind: &str) -> bool {
    matches!(
        kind,
        SOURCE_SELECTED_RUNNER
            | SOURCE_INSTALLED_UMU
            | SOURCE_INSTALLED_GE
            | SOURCE_INSTALLED_CACHYOS
            | SOURCE_INSTALLED_COMPAT
    )
}

pub(crate) fn is_valid_env_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && !key.as_bytes()[0].is_ascii_digit()
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) fn is_valid_env_value(value: &str) -> bool {
    value.len() <= 128
        && value.is_ascii()
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '$' | '@' | '<' | '>'))
}

pub(crate) fn is_valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 64
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'*'))
}

pub(crate) fn is_valid_winedll_override(entry: &str) -> bool {
    let Some((dll, mode)) = entry.split_once('=') else {
        return false;
    };
    is_valid_token(dll)
        && !mode.is_empty()
        && mode.len() <= 32
        && mode
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b',' | b'_' | b'-'))
}

pub(crate) fn is_allowed_flag(flag: &str) -> bool {
    matches!(
        flag,
        "disable_nvapi"
            | "disable_esync"
            | "disable_fsync"
            | "disable_ntsync"
            | "use_win32_opengl"
            | "set_dxvk_option"
            | "set_vkd3d_option"
            | "replace_command"
            | "append_argument"
            | "regedit_add"
            | "install_dotnet"
    )
}

/// Revalidate a `ProtonfixSummary` so tampered persisted reports cannot leak arbitrary text.
pub fn sanitize_summary(summary: &ProtonfixSummary) -> ProtonfixSummary {
    let vkd3d_config_tokens: Vec<String> = summary
        .vkd3d_config_tokens
        .iter()
        .filter(|t| super::graphics_config::is_vkd3d_token(t))
        .take(MAX_LIST_ITEMS)
        .cloned()
        .collect();
    let env_vars: Vec<ProtonfixEnvVar> = summary
        .env_vars
        .iter()
        .filter(|ev| is_valid_env_key(&ev.key) && is_valid_env_value(&ev.value))
        .take(MAX_ENV_VARS)
        .cloned()
        .collect();
    let protontricks: Vec<String> = summary
        .protontricks
        .iter()
        .filter(|t| is_valid_token(t))
        .take(MAX_LIST_ITEMS)
        .cloned()
        .collect();
    let winedll_overrides: Vec<String> = summary
        .winedll_overrides
        .iter()
        .filter(|o| is_valid_winedll_override(o))
        .take(MAX_LIST_ITEMS)
        .cloned()
        .collect();
    let flags: Vec<String> = summary
        .flags
        .iter()
        .filter(|f| is_allowed_flag(f))
        .take(MAX_LIST_ITEMS)
        .cloned()
        .collect();
    let has_fix = summary.has_fix
        || !vkd3d_config_tokens.is_empty()
        || !env_vars.is_empty()
        || !protontricks.is_empty()
        || !winedll_overrides.is_empty()
        || !flags.is_empty();
    ProtonfixSummary {
        has_fix,
        vkd3d_config_tokens,
        env_vars,
        protontricks,
        winedll_overrides,
        flags,
    }
}

fn strip_multiline_strings_and_comments(line: &str, in_triple: &mut Option<u8>) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_single_quote: Option<u8> = None;
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(tq) = *in_triple {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                if let Some(ch) = line[i..].chars().next() {
                    i += ch.len_utf8();
                }
                continue;
            }
            if bytes[i..].starts_with(&[tq, tq, tq]) {
                *in_triple = None;
                out.push(' ');
                i += 3;
                continue;
            }
            if let Some(ch) = line[i..].chars().next() {
                i += ch.len_utf8();
            } else {
                i += 1;
            }
            continue;
        }

        if let Some(sq) = in_single_quote {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = line[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len()
                    && let Some(ch) = line[i..].chars().next()
                {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                continue;
            }
            if b == sq {
                in_single_quote = None;
            }
            if let Some(ch) = line[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                i += 1;
            }
            continue;
        }

        if b == b'#' {
            break;
        }
        if bytes[i..].starts_with(b"\"\"\"") {
            *in_triple = Some(b'"');
            out.push(' ');
            i += 3;
            continue;
        }
        if bytes[i..].starts_with(b"'''") {
            *in_triple = Some(b'\'');
            out.push(' ');
            i += 3;
            continue;
        }
        if b == b'\'' || b == b'"' {
            in_single_quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if let Some(ch) = line[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }

    out.trim().to_owned()
}

fn has_ident_boundary_before(haystack: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let prev = haystack.as_bytes()[pos - 1];
    !(prev.is_ascii_alphanumeric() || prev == b'_')
}

fn contains_bracket_map(line: &str, map_name: &str) -> bool {
    let mut offset = 0;
    while let Some(rel) = line[offset..].find(map_name) {
        let abs = offset + rel;
        if has_ident_boundary_before(line, abs)
            && line[abs + map_name.len()..].trim_start().starts_with('[')
        {
            return true;
        }
        offset = abs + map_name.len();
    }
    false
}

fn extract_quoted_literals(input: &str) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\'' || b == b'"' {
            let quote = b;
            i += 1;
            let start = i;
            let mut has_escape = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    has_escape = true;
                    i += 1;
                    if let Some(ch) = input[i..].chars().next() {
                        i += ch.len_utf8();
                    }
                    continue;
                }
                if bytes[i] == quote {
                    break;
                }
                if let Some(ch) = input[i..].chars().next() {
                    i += ch.len_utf8();
                } else {
                    i += 1;
                }
            }
            if i < bytes.len() && bytes[i] == quote {
                let raw = &input[start..i];
                if !has_escape {
                    found.push(raw.to_owned());
                } else {
                    let mut unescaped = String::with_capacity(raw.len());
                    let mut chars = raw.chars();
                    while let Some(ch) = chars.next() {
                        if ch == '\\' {
                            if let Some(next) = chars.next() {
                                match next {
                                    '\\' => unescaped.push('\\'),
                                    '\'' => unescaped.push('\''),
                                    '"' => unescaped.push('"'),
                                    'n' => unescaped.push('\n'),
                                    'r' => unescaped.push('\r'),
                                    't' => unescaped.push('\t'),
                                    other => {
                                        unescaped.push('\\');
                                        unescaped.push(other);
                                    }
                                }
                            }
                        } else {
                            unescaped.push(ch);
                        }
                    }
                    found.push(unescaped);
                }
                i += 1;
                continue;
            } else {
                break;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    found
}

fn extract_call_args_literals(line: &str, fn_name: &str) -> Vec<Vec<String>> {
    let mut calls = Vec::new();
    let mut rest = line;
    while let Some(pos) = rest.find(fn_name) {
        let after_name = &rest[pos + fn_name.len()..];
        if !has_ident_boundary_before(rest, pos) {
            rest = after_name;
            continue;
        }
        let after_ws = after_name.trim_start();
        if let Some(inside) = after_ws.strip_prefix('(') {
            // Find matching closing paren (respecting quotes)
            let mut in_quote: Option<u8> = None;
            let mut depth = 1usize;
            let bytes = inside.as_bytes();
            let mut i = 0;
            while i < bytes.len() && depth > 0 {
                let b = bytes[i];
                if let Some(q) = in_quote {
                    if b == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                        if let Some(ch) = inside[i..].chars().next() {
                            i += ch.len_utf8();
                        }
                        continue;
                    }
                    if b == q {
                        in_quote = None;
                    }
                } else {
                    match b {
                        b'\'' | b'"' => in_quote = Some(b),
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                }
                if let Some(ch) = inside[i..].chars().next() {
                    i += ch.len_utf8();
                } else {
                    i += 1;
                }
            }
            let arg_slice = if depth == 0 { &inside[..i - 1] } else { inside };
            calls.push(extract_quoted_literals(arg_slice));
            rest = &inside[i.min(inside.len())..];
        } else {
            rest = after_name;
        }
    }
    calls
}

fn extract_bracket_assignments(line: &str, map_name: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(rel) = line[offset..].find(map_name) {
        let abs = offset + rel;
        let after_offset = abs + map_name.len();
        if !has_ident_boundary_before(line, abs) {
            offset = after_offset;
            continue;
        }
        let trimmed = line[after_offset..].trim_start();
        if let Some(after_open) = trimmed.strip_prefix('[')
            && let Some(close_idx) = after_open.find(']')
        {
            let key_part = &after_open[..close_idx];
            let after_close = after_open[close_idx + 1..].trim_start();
            if let Some(rhs) = after_close.strip_prefix('=')
                && !rhs.starts_with('=')
            {
                let rhs_trimmed = rhs.trim_start();
                if rhs_trimmed.starts_with(['\'', '"']) {
                    let keys = extract_quoted_literals(key_part);
                    let vals = extract_quoted_literals(rhs_trimmed);
                    if let (Some(k), Some(v)) = (keys.first(), vals.first()) {
                        out.push((k.clone(), v.clone()));
                    }
                }
            }
        }
        offset = after_offset;
    }
    out
}

/// Parse a bounded `umu-protonfixes` Python script statically without executing Python.
pub fn parse_protonfix_script(script: &str) -> ProtonfixSummary {
    let bounded = if script.len() > MAX_PROTONFIX_BYTES as usize {
        let mut end = MAX_PROTONFIX_BYTES as usize;
        while end > 0 && !script.is_char_boundary(end) {
            end -= 1;
        }
        &script[..end]
    } else {
        script
    };

    let mut vkd3d_tokens = BTreeSet::new();
    let mut env_vars = BTreeSet::new();
    let mut protontricks = BTreeSet::new();
    let mut winedll_overrides = BTreeSet::new();
    let mut flags = BTreeSet::new();
    let mut saw_main = false;
    let mut in_triple: Option<u8> = None;

    // Join multi-line ruff/black-formatted calls across open `(` / `[` delimiters.
    let mut logical_lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut paren_depth: usize = 0;
    for raw_line in bounded.lines().take(MAX_PROTONFIX_LINES) {
        let code = strip_multiline_strings_and_comments(raw_line, &mut in_triple);
        if code.is_empty() {
            continue;
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(&code);

        // Track parens/brackets outside quotes on this piece.
        let mut quote: Option<u8> = None;
        let bytes = code.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
            } else {
                match b {
                    b'\'' | b'"' => quote = Some(b),
                    b'(' | b'[' => paren_depth = paren_depth.saturating_add(1),
                    b')' | b']' => paren_depth = paren_depth.saturating_sub(1),
                    _ => {}
                }
            }
            i += 1;
        }
        if paren_depth == 0 || current.len() > 8192 {
            logical_lines.push(std::mem::take(&mut current));
            paren_depth = 0;
        }
    }
    if !current.is_empty() {
        logical_lines.push(current);
    }

    for code in logical_lines {
        if code.starts_with("def main(") || code.starts_with("def main (") {
            saw_main = true;
        }

        let is_deletion = code.contains("del ") || code.contains(".pop(");

        // 1. VKD3D_CONFIG tokens (matches runner::parse_protonfix_vkd3d_tokens semantics)
        if !is_deletion
            && code.contains("VKD3D_CONFIG")
            && (code.contains("set_environment")
                || code.contains("append_argument")
                || code.contains("os.environ")
                || contains_bracket_map(&code, "env"))
        {
            for literal in extract_quoted_literals(&code) {
                if literal == "VKD3D_CONFIG" {
                    continue;
                }
                for part in literal.split(',') {
                    let part = part.trim();
                    if super::graphics_config::is_vkd3d_token(part) {
                        vkd3d_tokens.insert(part.to_owned());
                    }
                }
            }
        }

        // 2. Environment variables
        if !is_deletion {
            for args in extract_call_args_literals(&code, "util.set_environment") {
                if args.len() >= 2
                    && is_valid_env_key(&args[0])
                    && is_valid_env_value(&args[1])
                    && env_vars.len() < MAX_ENV_VARS
                {
                    env_vars.insert(ProtonfixEnvVar {
                        key: args[0].clone(),
                        value: args[1].clone(),
                    });
                }
            }
            for args in extract_call_args_literals(&code, "os.environ.setdefault") {
                if args.len() >= 2
                    && is_valid_env_key(&args[0])
                    && is_valid_env_value(&args[1])
                    && env_vars.len() < MAX_ENV_VARS
                {
                    env_vars.insert(ProtonfixEnvVar {
                        key: args[0].clone(),
                        value: args[1].clone(),
                    });
                }
            }
            for (k, v) in extract_bracket_assignments(&code, "os.environ")
                .into_iter()
                .chain(extract_bracket_assignments(&code, "env"))
            {
                if is_valid_env_key(&k) && is_valid_env_value(&v) && env_vars.len() < MAX_ENV_VARS {
                    env_vars.insert(ProtonfixEnvVar { key: k, value: v });
                }
            }
        }

        // 3. Protontricks verbs
        for args in extract_call_args_literals(&code, "util.protontricks") {
            for arg in args {
                for token in arg.split_whitespace() {
                    if is_valid_token(token) && protontricks.len() < MAX_LIST_ITEMS {
                        protontricks.insert(token.to_owned());
                    }
                }
            }
        }

        // 4. Wine DLL overrides
        for args in extract_call_args_literals(&code, "util.winedll_override") {
            if args.len() >= 2 {
                let candidate = format!("{}={}", args[0].trim(), args[1].trim());
                if is_valid_winedll_override(&candidate) && winedll_overrides.len() < MAX_LIST_ITEMS
                {
                    winedll_overrides.insert(candidate);
                }
            }
        }

        // 5. Static flag labels
        for (pattern, label) in [
            ("util.disable_nvapi(", "disable_nvapi"),
            ("util.disable_esync(", "disable_esync"),
            ("util.disable_fsync(", "disable_fsync"),
            ("util.disable_ntsync(", "disable_ntsync"),
            ("util.use_win32_opengl(", "use_win32_opengl"),
            ("util.set_dxvk_option(", "set_dxvk_option"),
            ("util.set_vkd3d_option(", "set_vkd3d_option"),
            ("util.replace_command(", "replace_command"),
            ("util.append_argument(", "append_argument"),
            ("util.regedit_add(", "regedit_add"),
            ("util.install_dotnet(", "install_dotnet"),
        ] {
            if let Some(pos) = code.find(pattern)
                && has_ident_boundary_before(&code, pos)
            {
                flags.insert(label.to_owned());
            }
        }
    }

    let has_fix = saw_main
        || !vkd3d_tokens.is_empty()
        || !env_vars.is_empty()
        || !protontricks.is_empty()
        || !winedll_overrides.is_empty()
        || !flags.is_empty();

    ProtonfixSummary {
        has_fix,
        vkd3d_config_tokens: vkd3d_tokens.into_iter().take(MAX_LIST_ITEMS).collect(),
        env_vars: env_vars.into_iter().take(MAX_ENV_VARS).collect(),
        protontricks: protontricks.into_iter().take(MAX_LIST_ITEMS).collect(),
        winedll_overrides: winedll_overrides.into_iter().take(MAX_LIST_ITEMS).collect(),
        flags: flags.into_iter().take(MAX_LIST_ITEMS).collect(),
    }
}

fn classify_compat_tool(dir_name: &str) -> &'static str {
    let lower = dir_name.to_ascii_lowercase();
    if lower.contains("ge-proton") || lower.contains("proton-ge") {
        SOURCE_INSTALLED_GE
    } else if lower.contains("cachyos") {
        SOURCE_INSTALLED_CACHYOS
    } else {
        SOURCE_INSTALLED_COMPAT
    }
}

fn probe_tool_root_for<H: Host>(
    c: &mut Collector<'_, H>,
    tool_root: &std::path::Path,
    relatives: &[String],
    app_id: u32,
    source_kind: &'static str,
) -> Option<LocalProtonfix> {
    for relative in relatives {
        let path = tool_root.join(relative);
        match c.host.read(&path, MAX_PROTONFIX_BYTES) {
            Ok(data) => {
                if !c.observations.iter().any(|o| {
                    o.source == "runner.protonfixes"
                        && o.sha256.as_deref() == Some(data.hash.as_str())
                }) {
                    c.observations.push(Observation {
                        source: "runner.protonfixes".into(),
                        method: Method::Configuration,
                        kind: FactKind::Included,
                        sha256: Some(data.hash),
                    });
                }
                if let Ok(text) = std::str::from_utf8(&data.bytes) {
                    let workarounds = parse_protonfix_script(text);
                    if workarounds.has_fix {
                        return Some(LocalProtonfix {
                            source_kind: source_kind.to_owned(),
                            app_id,
                            workarounds,
                        });
                    }
                }
                return None;
            }
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(&mut c.gaps, Area::Runner, "runner.protonfixes", issue);
                return None;
            }
        }
    }
    None
}

fn probe_tool_root<H: Host>(
    c: &mut Collector<'_, H>,
    tool_root: &std::path::Path,
    steam_app_id: u32,
    source_kind: &'static str,
) -> Option<LocalProtonfix> {
    let relatives = [
        format!("protonfixes/gamefixes-steam/{steam_app_id}.py"),
        format!("files/share/protonfixes/gamefixes-steam/{steam_app_id}.py"),
        format!("protonfixes/gamefixes/{steam_app_id}.py"),
        format!("files/share/protonfixes/gamefixes/{steam_app_id}.py"),
    ];
    probe_tool_root_for(c, tool_root, &relatives, steam_app_id, source_kind)
}

fn probe_umu_root<H: Host>(
    c: &mut Collector<'_, H>,
    umu_root: &std::path::Path,
    steam_app_id: u32,
) -> Option<LocalProtonfix> {
    let relatives = [
        format!("gamefixes-steam/{steam_app_id}.py"),
        format!("gamefixes/{steam_app_id}.py"),
    ];
    probe_tool_root_for(c, umu_root, &relatives, steam_app_id, SOURCE_INSTALLED_UMU)
}

fn non_steam_store_dir(game: &Game) -> &'static str {
    match game.instance.launcher {
        Launcher::Heroic => {
            let idx = game.index.to_string_lossy();
            if idx.ends_with("legendaryConfig/legendary/installed.json") {
                "gamefixes-egs"
            } else if idx.ends_with("gog_store/installed.json") {
                "gamefixes-gog"
            } else if idx.contains("nile_config/") {
                "gamefixes-amazon"
            } else {
                "gamefixes-umu"
            }
        }
        Launcher::Lutris | Launcher::Faugus | Launcher::Bottles | Launcher::Itch => "gamefixes-umu",
        Launcher::Steam | Launcher::Manual => "gamefixes-steam",
    }
}

/// Read-only discovery of local `umu-protonfixes` for non-Steam Proton games
/// (`gamefixes-{egs,gog,amazon,umu}`).
pub(super) fn collect_non_steam<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) {
    let steamrt3 = paths.data.join("umu/steamrt3");
    let umu_runtime_present = c.host.resolve_root(&steamrt3).is_ok()
        || c.host.list(&steamrt3).is_ok()
        || c.host.file_info(&steamrt3.join("run")).is_ok();
    config.tools.insert(
        "umu.runtime_present".into(),
        gsa_core::model::SettingValue::Boolean(umu_runtime_present),
    );

    let raw_id = game.local_id.strip_suffix(".yml").unwrap_or(&game.local_id);
    let mut candidate_ids = Vec::new();
    if let Some(umu_id) = config.umu_game_id.as_deref() {
        candidate_ids.push(umu_id);
        if let Some(stripped) = umu_id.strip_prefix("umu-") {
            candidate_ids.push(stripped);
        }
    }
    if !raw_id.is_empty()
        && raw_id.len() <= 128
        && raw_id != "."
        && raw_id != ".."
        && !raw_id.contains(['/', '\\', '\0'])
        && !candidate_ids.contains(&raw_id)
    {
        candidate_ids.push(raw_id);
    }
    if candidate_ids.is_empty() {
        return;
    }
    let store_dir = non_steam_store_dir(game);
    let numeric_id = candidate_ids
        .iter()
        .find_map(|id| id.parse::<u32>().ok().filter(|&n| n > 0))
        .unwrap_or(0);
    let mut tool_relatives = Vec::new();
    let mut umu_relatives = Vec::new();
    for id in &candidate_ids {
        tool_relatives.push(format!("protonfixes/{store_dir}/{id}.py"));
        tool_relatives.push(format!("files/share/protonfixes/{store_dir}/{id}.py"));
        tool_relatives.push(format!("protonfixes/gamefixes-umu/{id}.py"));
        tool_relatives.push(format!("files/share/protonfixes/gamefixes-umu/{id}.py"));
        umu_relatives.push(format!("{store_dir}/{id}.py"));
        umu_relatives.push(format!("gamefixes-umu/{id}.py"));
    }
    let mut seen_roots: BTreeSet<PathBuf> = BTreeSet::new();
    let mut found: Vec<LocalProtonfix> = Vec::new();
    if let Some(runner_root) = config.runner.as_deref() {
        let canonical = c
            .host
            .resolve_root(runner_root)
            .unwrap_or_else(|_| runner_root.to_path_buf());
        seen_roots.insert(canonical.clone());
        if let Some(fix) = probe_tool_root_for(
            c,
            &canonical,
            &tool_relatives,
            numeric_id,
            SOURCE_SELECTED_RUNNER,
        ) {
            found.push(fix);
        }
    }
    for umu_base in [
        paths.data.join("umu/protonfixes"),
        paths.data.join("umu/steamrt3/protonfixes"),
        paths.share.join("umu/protonfixes"),
    ] {
        if found.len() >= MAX_LOCAL_PROTONFIXES {
            break;
        }
        let resolved = match c.host.resolve_root(&umu_base) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(_) => umu_base.clone(),
        };
        if !seen_roots.insert(resolved.clone()) {
            continue;
        }
        if let Some(fix) = probe_tool_root_for(
            c,
            &resolved,
            &umu_relatives,
            numeric_id,
            SOURCE_INSTALLED_UMU,
        ) {
            found.push(fix);
        }
    }
    config.local_protonfixes = found;
}

/// Read-only discovery of local `umu-protonfixes` and compatibility-tool gamefixes via `Host` and `Paths`.
pub(super) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    steam_app_id: u32,
) {
    if steam_app_id == 0 {
        return;
    }

    let mut seen_roots: BTreeSet<PathBuf> = BTreeSet::new();
    let mut found: Vec<LocalProtonfix> = Vec::new();

    // 1. Selected runner (`config.runner`) if present
    if let Some(runner_root) = config.runner.as_deref() {
        let canonical = c
            .host
            .resolve_root(runner_root)
            .unwrap_or_else(|_| runner_root.to_path_buf());
        seen_roots.insert(canonical.clone());
        if let Some(fix) = probe_tool_root(c, &canonical, steam_app_id, SOURCE_SELECTED_RUNNER) {
            found.push(fix);
        }
    }

    // 2. Installed umu-protonfixes via Paths (data and share)
    for umu_base in [
        paths.data.join("umu/protonfixes"),
        paths.share.join("umu/protonfixes"),
    ] {
        if found.len() >= MAX_LOCAL_PROTONFIXES {
            break;
        }
        let resolved = match c.host.resolve_root(&umu_base) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(_) => umu_base.clone(),
        };
        if !seen_roots.insert(resolved.clone()) {
            continue;
        }
        if let Some(fix) = probe_umu_root(c, &resolved, steam_app_id) {
            found.push(fix);
        }
    }

    // 3. Installed compatibility tools via launcher_root and Paths
    let mut compat_roots = Vec::new();
    if !game.launcher_root.as_os_str().is_empty() {
        compat_roots.push(game.launcher_root.join("compatibilitytools.d"));
    }
    compat_roots.push(paths.data.join("Steam/compatibilitytools.d"));
    compat_roots.push(paths.share.join("steam/compatibilitytools.d"));

    let mut seen_compat_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for compat_dir in compat_roots {
        if found.len() >= MAX_LOCAL_PROTONFIXES {
            break;
        }
        let resolved_dir = match c.host.resolve_root(&compat_dir) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(&mut c.gaps, Area::Runner, "runner.protonfixes", issue);
                continue;
            }
        };
        if !seen_compat_dirs.insert(resolved_dir.clone()) {
            continue;
        }
        let entries = match c.host.list(&resolved_dir) {
            Ok(entries) => entries,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(&mut c.gaps, Area::Runner, "runner.protonfixes", issue);
                continue;
            }
        };
        for entry in entries
            .into_iter()
            .filter(|e| matches!(e.kind, Kind::Directory | Kind::Symlink))
            .take(MAX_COMPAT_TOOLS_PER_ROOT)
        {
            if found.len() >= MAX_LOCAL_PROTONFIXES {
                break;
            }
            let tool_candidate = resolved_dir.join(&entry.name);
            let tool_root = match c.host.resolve_root(&tool_candidate) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if !seen_roots.insert(tool_root.clone()) {
                continue;
            }
            let dir_name = entry.name.to_string_lossy();
            let source_kind = classify_compat_tool(&dir_name);
            if let Some(fix) = probe_tool_root(c, &tool_root, steam_app_id, source_kind) {
                found.push(fix);
            }
        }
    }

    config.local_protonfixes = found;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::{Data, Entry};
    use sha2::{Digest as _, Sha256};
    use std::{collections::BTreeMap, path::Path};

    #[derive(Default)]
    struct TestHost {
        files: BTreeMap<PathBuf, Vec<u8>>,
        dirs: BTreeMap<PathBuf, Vec<(String, Kind)>>,
    }

    impl TestHost {
        fn put(&mut self, path: PathBuf, content: impl AsRef<[u8]>) {
            self.files.insert(path, content.as_ref().to_vec());
        }
        fn put_dir(&mut self, path: PathBuf, entries: Vec<(&str, Kind)>) {
            self.dirs.insert(
                path,
                entries
                    .into_iter()
                    .map(|(n, k)| (n.to_owned(), k))
                    .collect(),
            );
        }
    }

    impl Host for TestHost {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
            if bytes.len() as u64 > limit {
                return Err(CollectionIssue::TooLarge);
            }
            let hash = format!("{:x}", Sha256::digest(bytes));
            Ok(Data {
                bytes: bytes.clone(),
                hash,
            })
        }

        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            let entries = self.dirs.get(path).ok_or(CollectionIssue::Missing)?;
            Ok(entries
                .iter()
                .map(|(name, kind)| Entry {
                    name: name.into(),
                    kind: *kind,
                })
                .collect())
        }

        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            if self.dirs.contains_key(path) || self.files.keys().any(|f| f.starts_with(path)) {
                Ok(path.to_path_buf())
            } else {
                Err(CollectionIssue::Missing)
            }
        }
    }

    #[test]
    fn parses_protonfix_script_and_rejects_unsafe_env_values() {
        let script = r#"
from protonfixes import util
import os

def main():
    # util.set_environment('VKD3D_CONFIG', 'no_upload_hvv')
    util.set_environment('VKD3D_CONFIG', 'descriptor_heap,dxr,unknown_secret')
    util.set_environment('PROTON_DXVK_D3D8', '1')
    os.environ['WINEDLLOVERRIDES'] = 'dxgi=n,b'
    env['MY_SECRET_PATH'] = '/home/user/private'
    util.set_environment('BAD_DOLLAR', '$HOME/foo')
    util.protontricks('vcrun2022 d3dcompiler_47')
    util.winedll_override('d3d11', 'n,b')
    util.disable_nvapi()
    util.disable_esync()
    util.replace_command('other.exe')
"#;
        let summary = parse_protonfix_script(script);
        assert!(summary.has_fix);
        assert_eq!(
            summary.vkd3d_config_tokens,
            vec!["descriptor_heap".to_owned(), "dxr".to_owned()]
        );
        assert!(summary.env_vars.contains(&ProtonfixEnvVar {
            key: "PROTON_DXVK_D3D8".into(),
            value: "1".into(),
        }));
        assert!(summary.env_vars.contains(&ProtonfixEnvVar {
            key: "WINEDLLOVERRIDES".into(),
            value: "dxgi=n,b".into(),
        }));
        assert!(
            !summary
                .env_vars
                .iter()
                .any(|e| e.key == "MY_SECRET_PATH" || e.key == "BAD_DOLLAR")
        );
        assert_eq!(
            summary.protontricks,
            vec!["d3dcompiler_47".to_owned(), "vcrun2022".to_owned()]
        );
        assert_eq!(summary.winedll_overrides, vec!["d3d11=n,b".to_owned()]);
        assert_eq!(
            summary.flags,
            vec![
                "disable_esync".to_owned(),
                "disable_nvapi".to_owned(),
                "replace_command".to_owned(),
            ]
        );
    }

    #[test]
    fn collects_local_protonfixes_without_selected_runner_and_maps_allowlisted_sources() {
        let mut host = TestHost::default();
        let paths = Paths {
            home: "/fixture/home".into(),
            config: "/fixture/config".into(),
            data: "/fixture/data".into(),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/fixture/share".into(),
            etc: "/etc".into(),
        };
        let steam_root = PathBuf::from("/fixture/steam");
        let compat_root = steam_root.join("compatibilitytools.d");
        host.put_dir(
            compat_root.clone(),
            vec![
                ("GE-Proton9-20-secret", Kind::Directory),
                ("proton-cachyos-10.0-custom", Kind::Directory),
                ("my-custom-compat", Kind::Directory),
            ],
        );
        host.put(
            paths.data.join("umu/protonfixes/gamefixes-steam/123456.py"),
            "def main():\n    util.protontricks('vcrun2022')\n",
        );
        host.put(
            compat_root.join("GE-Proton9-20-secret/protonfixes/gamefixes-steam/123456.py"),
            "def main():\n    util.disable_nvapi()\n",
        );
        host.put(
            compat_root
                .join("proton-cachyos-10.0-custom/files/share/protonfixes/gamefixes/123456.py"),
            "def main():\n    util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n",
        );
        host.put(
            compat_root.join("my-custom-compat/protonfixes/gamefixes/123456.py"),
            "def main():\n    util.winedll_override('dxgi', 'n,b')\n",
        );

        let game = Game {
            key: "steam-native-123456-0123456789ab".into(),
            title: "Fixture Game".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Auto,
                detected: true,
                format: "keyvalues".into(),
            },
            installation: "/fixture/game".into(),
            launcher_root: steam_root,
            config_root: PathBuf::new(),
            index: PathBuf::new(),
            local_id: "123456".into(),
            executable: None,
            build: None,
            support_tool: false,
            library_index: None,
        };

        let mut c = Collector::with_paths(&host, &paths, &game.key);
        let mut config = Configuration::default();
        assert!(config.runner.is_none());

        collect(&mut c, &paths, &game, &mut config, 123456);
        let kinds: Vec<&str> = config
            .local_protonfixes
            .iter()
            .map(|p| p.source_kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            vec![
                SOURCE_INSTALLED_UMU,
                SOURCE_INSTALLED_GE,
                SOURCE_INSTALLED_CACHYOS,
                SOURCE_INSTALLED_COMPAT,
            ]
        );
        let debug = format!("{:?}", config.local_protonfixes);
        assert!(!debug.contains("GE-Proton9-20-secret"));
        assert!(!debug.contains("my-custom-compat"));
        assert!(!debug.contains("/fixture"));
    }

    #[test]
    fn backslash_followed_by_multibyte_utf8_in_strings_never_panics() {
        let script = concat!(
            "\"\"\"\\é\n",
            "\\€\"\"\"\n",
            "'''\\日本語'''\n",
            "def main():\n",
            "    s = \"\\é\"\n",
            "    util.set_environment('BAD_UTF8', '\\é')\n",
            "    util.set_environment('OK', '1')\n",
            "    util.disable_nvapi()\n",
        );
        let summary = parse_protonfix_script(script);
        assert!(summary.has_fix);
        assert_eq!(summary.flags, vec!["disable_nvapi".to_owned()]);
        assert_eq!(
            summary.env_vars,
            vec![ProtonfixEnvVar {
                key: "OK".into(),
                value: "1".into(),
            }]
        );
    }
}
