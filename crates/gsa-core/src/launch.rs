//! A deliberately small grammar, not a shell. Raw commands and unknown fields are discarded.

use crate::model::*;

pub const MAX_INPUT: usize = 8192;

/// Preserve decimal spelling. The upstream offset parser accepts base prefixes;
/// normalizing 0100 to 100 would misrepresent the saved option.
pub fn decimal_integer(value: &str) -> Option<i32> {
    value
        .parse::<i32>()
        .ok()
        .filter(|number| number.to_string() == value)
}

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
        Some(words) => {
            let mut cmd_positions =
                words
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, (text, unquoted_name))| {
                        (*unquoted_name && text == "%command%").then_some(idx)
                    });
            match (cmd_positions.next(), cmd_positions.next()) {
                (Some(cmd_pos), None) => {
                    for (word, unquoted_name) in &words[..cmd_pos] {
                        if !unquoted_name
                            || !assignment_value(word, Origin::LaunchOptions, &mut profile)
                        {
                            profile
                                .diagnostics
                                .insert(Diagnostic::UnsupportedLaunchSyntax);
                        }
                    }
                    // Trailing game arguments after `%command%` are passed to the game
                    // executable and do not modify environment declarations.
                }
                _ => {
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
        EnvironmentKey::LowLatencyOffset => decimal_integer(value)
            .map(SettingValue::Integer)
            .unwrap_or(SettingValue::Unknown),
        EnvironmentKey::CompatConfig => {
            let mut flags = std::collections::BTreeSet::new();
            let mut supported = true;
            for flag in value.split(',').filter(|s| !s.is_empty()) {
                match CompatFlag::from_token(flag) {
                    Some(parsed) => {
                        flags.insert(parsed);
                    }
                    None => supported = false,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub unquoted_name: bool,
    pub plain: bool,
}

pub fn tokens(text: &str) -> Option<Vec<(String, bool)>> {
    Some(
        tokens_detail(text)?
            .into_iter()
            .map(|t| (t.text, t.unquoted_name))
            .collect(),
    )
}

pub fn tokens_detail(text: &str) -> Option<Vec<Token>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut unquoted_name = true;
    let mut plain = true;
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
                plain = false;
                if !word.contains('=') {
                    unquoted_name = false;
                }
                quote = Some(ch);
                started = true;
            }
            (None, ' ' | '\t') => {
                if started {
                    words.push(Token {
                        text: std::mem::take(&mut word),
                        unquoted_name,
                        plain,
                    });
                    started = false;
                    unquoted_name = true;
                    plain = true;
                }
            }
            (_, '\\') => {
                plain = false;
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
        words.push(Token {
            text: word,
            unquoted_name,
            plain,
        });
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_detail_marks_quotes_after_equals_as_non_plain() {
        let parsed = tokens_detail(
            r#"PROTON_USE_WINED3D="0" %command% foo="(bar)" x="hello world" foo="{a,b}""#,
        )
        .unwrap();
        assert_eq!(parsed.len(), 5);
        assert!(parsed[0].unquoted_name);
        assert!(!parsed[0].plain);
        assert!(parsed[1].plain);
        assert!(parsed[2].unquoted_name);
        assert!(!parsed[2].plain);
        assert_eq!(parsed[2].text, "foo=(bar)");
        assert!(!parsed[3].plain);
        assert_eq!(parsed[3].text, "x=hello world");
        assert!(!parsed[4].plain);
        assert_eq!(parsed[4].text, "foo={a,b}");
    }

    #[test]
    fn parse_accepts_trailing_args_after_command_and_rejects_duplicate_command() {
        let parsed = parse("PROTON_USE_WINED3D=0 %command% -novid --fullscreen", &[]);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        assert_eq!(
            parsed.environment[&EnvironmentKey::UseWined3d].value,
            Some(SettingValue::Boolean(false))
        );

        let bare = parse("%command% -skipintro -dx12", &[]);
        assert!(bare.diagnostics.is_empty(), "{:?}", bare.diagnostics);

        let dup = parse("%command% %command%", &[]);
        assert!(
            dup.diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax)
        );

        let quoted = parse("'%command%' -novid", &[]);
        assert!(
            quoted
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax)
        );
    }

    #[test]
    fn parse_recognizes_full_steam_compat_config_token_set() {
        let parsed = parse(
            "STEAM_COMPAT_CONFIG=nofsync,noesync,nontsync,forcelgadd,enablewayland,enablehdr,nosteaminput,vkd3dlowlatency,dxvklowlatency,wined3d %command%",
            &[],
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let Some(SettingValue::CompatFlags(flags)) = parsed.environment
            [&EnvironmentKey::CompatConfig]
            .value
            .as_ref()
        else {
            panic!("expected CompatFlags");
        };
        assert!(flags.contains(&CompatFlag::NoFsync));
        assert!(flags.contains(&CompatFlag::NoEsync));
        assert!(flags.contains(&CompatFlag::NoNtsync));
        assert!(flags.contains(&CompatFlag::ForceLargeAddressAware));
        assert!(flags.contains(&CompatFlag::EnableWayland));
        assert!(flags.contains(&CompatFlag::EnableHdr));
        assert!(flags.contains(&CompatFlag::NoSteamInput));
        assert!(flags.contains(&CompatFlag::Vkd3dLowLatency));
        assert!(flags.contains(&CompatFlag::DxvkLowLatency));
        assert!(flags.contains(&CompatFlag::Wined3d));

        for flag in flags {
            assert_eq!(CompatFlag::from_token(flag.as_token()), Some(*flag));
        }

        let unknown = parse("STEAM_COMPAT_CONFIG=wined3d,invented_flag %command%", &[]);
        assert!(unknown.diagnostics.contains(&Diagnostic::InvalidValue));
        assert_eq!(
            unknown.environment[&EnvironmentKey::CompatConfig].value,
            Some(SettingValue::Unknown)
        );
    }
}
