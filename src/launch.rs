//! A deliberately small grammar, not a shell. Raw commands and unknown fields are discarded.

use crate::model::*;

pub const MAX_INPUT: usize = 8192;

/// Explicit environment is the inherited layer; literal launch-prefix assignments override it.
pub fn parse(options: &str, environment: &[String]) -> LaunchProfile {
    let mut profile = LaunchProfile::default();
    if options.len() + environment.iter().map(String::len).sum::<usize>() > MAX_INPUT {
        profile.diagnostics.insert(Diagnostic::InputTooLarge);
        return profile;
    }
    for assignment in environment {
        if !assignment_value(assignment, Origin::Environment, &mut profile) {
            profile
                .diagnostics
                .insert(Diagnostic::UnsupportedLaunchSyntax);
        }
    }
    if options.trim().is_empty() {
        return profile;
    }
    match tokens(options) {
        Some(words) if words.last().map(|(text, _)| text.as_str()) == Some("%command%") => {
            for (word, unquoted_name) in &words[..words.len() - 1] {
                if !unquoted_name || !assignment_value(word, Origin::LaunchOptions, &mut profile) {
                    profile
                        .diagnostics
                        .insert(Diagnostic::UnsupportedLaunchSyntax);
                }
            }
        }
        _ => {
            profile
                .diagnostics
                .insert(Diagnostic::UnsupportedLaunchSyntax);
        }
    }
    profile
}

fn assignment_value(text: &str, origin: Origin, profile: &mut LaunchProfile) -> bool {
    let Some((name, value)) = text.split_once('=') else {
        return false;
    };
    if name.is_empty()
        || name.as_bytes()[0].is_ascii_digit()
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return false;
    }
    let key = match name {
        "PROTON_USE_WINED3D" => EnvironmentKey::UseWined3d,
        "PROTON_VKD3D_LOWLATENCY" => EnvironmentKey::Vkd3dLowLatency,
        "VKD3D_LOW_LATENCY_OFFSET" => EnvironmentKey::LowLatencyOffset,
        "STEAM_COMPAT_CONFIG" => EnvironmentKey::CompatConfig,
        _ => {
            profile.diagnostics.insert(Diagnostic::OmittedEnvironment);
            return true;
        }
    };
    let parsed = match key {
        EnvironmentKey::UseWined3d | EnvironmentKey::Vkd3dLowLatency => match value {
            "0" => SettingValue::Boolean(false),
            "1" => SettingValue::Boolean(true),
            _ => SettingValue::Unknown,
        },
        EnvironmentKey::LowLatencyOffset => value
            .parse()
            .map(SettingValue::Integer)
            .unwrap_or(SettingValue::Unknown),
        EnvironmentKey::CompatConfig => {
            let mut flags = std::collections::BTreeSet::new();
            let mut supported = true;
            for flag in value.split(',').filter(|s| !s.is_empty()) {
                match flag {
                    "wined3d" => {
                        flags.insert(CompatFlag::Wined3d);
                    }
                    "vkd3dlowlatency" => {
                        flags.insert(CompatFlag::Vkd3dLowLatency);
                    }
                    _ => supported = false,
                }
            }
            if supported {
                SettingValue::CompatFlags(flags)
            } else {
                SettingValue::Unknown
            }
        }
    };
    if parsed == SettingValue::Unknown {
        profile.diagnostics.insert(Diagnostic::InvalidValue);
    }
    profile.environment.insert(
        key,
        Fact {
            value: Some(parsed),
            origin,
            kind: FactKind::Configured,
        },
    );
    true
}

pub(crate) fn tokens(text: &str) -> Option<Vec<(String, bool)>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut unquoted_name = true;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch.is_control() && ch != '\t' {
            return None;
        }
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => word.push(ch),
            (_, '$' | '`') => return None,
            (
                None,
                ';' | '|' | '&' | '<' | '>' | '(' | ')' | '*' | '?' | '[' | ']' | '{' | '}' | '~'
                | '#',
            ) => return None,
            (None, '\'' | '"') => {
                if !word.contains('=') {
                    unquoted_name = false;
                }
                quote = Some(ch);
                started = true;
            }
            (None, ' ' | '\t') => {
                if started {
                    words.push((std::mem::take(&mut word), unquoted_name));
                    started = false;
                    unquoted_name = true;
                }
            }
            (_, '\\') => {
                if !word.contains('=') {
                    unquoted_name = false;
                }
                let next = chars.next()?;
                if next.is_control() {
                    return None;
                }
                // Only shell-compatible escapes are supported inside double quotes.
                if quote == Some('"') && !matches!(next, '$' | '`' | '"' | '\\') {
                    word.push('\\');
                }
                word.push(next);
                started = true;
            }
            _ => {
                word.push(ch);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push((word, unquoted_name));
    }
    Some(words)
}
