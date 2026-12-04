//! Bounded literal option collection and shared display semantics, not runtime resolution.
use super::model::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind};

pub(super) fn parse(words: &[crate::launch::Token], at: &mut usize) -> Option<GamescopeInvocation> {
    let mut invocation = GamescopeInvocation {
        wrapper_index: 0,
        source: String::new(),
        limits: Vec::new(),
        mangoapp_requested: false,
        flags: Vec::new(),
    };
    loop {
        let token = words.get(*at)?;
        if !token.plain {
            return None;
        }
        let argument = &token.text;
        *at += 1;
        if argument == "--" {
            return Some(invocation);
        }
        let (option, inline) = if argument.starts_with("--") {
            argument
                .split_once('=')
                .map_or((argument.as_str(), None), |(key, value)| (key, Some(value)))
        } else if argument.len() > 2
            && ["-r", "-o", "-w", "-h", "-W", "-H"]
                .iter()
                .any(|short| argument.starts_with(short))
        {
            (&argument[..2], Some(&argument[2..]))
        } else {
            (argument.as_str(), None)
        };
        if [
            "-f",
            "-b",
            "--fullscreen",
            "--borderless",
            "--hdr-enabled",
            "--adaptive-sync",
            "--mangoapp",
        ]
        .contains(&option)
        {
            if inline.is_some() {
                return None;
            }
            if option == "--mangoapp" {
                invocation.mangoapp_requested = true;
            } else {
                if invocation.flags.len() >= 64 {
                    return None;
                }
                invocation.flags.push(option.to_owned());
            }
            continue;
        }
        let kind = match option {
            "-r" | "--nested-refresh" => Some(GamescopeLimitKind::Foreground),
            "-o" | "--nested-unfocused-refresh" => Some(GamescopeLimitKind::Background),
            "--framerate-limit" => Some(GamescopeLimitKind::RefreshDivisor),
            "-w" | "-h" | "-W" | "-H" | "--nested-width" | "--nested-height" | "--output-width"
            | "--output-height" => None,
            _ => return None,
        };
        let number = match inline {
            Some(number) => number,
            None => {
                let next = words.get(*at)?;
                if !next.plain {
                    return None;
                }
                *at += 1;
                &next.text
            }
        };
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value = number.parse::<u32>().ok()?;
        if value > 65536 || (kind.is_none() && value == 0) {
            return None;
        }
        if let Some(kind) = kind {
            if invocation.limits.len() == 64 {
                return None;
            }
            invocation.limits.push(GamescopeLimit { kind, value });
        } else {
            if invocation.flags.len() + 2 > 64 {
                return None;
            }
            invocation.flags.push(option.to_owned());
            invocation.flags.push(value.to_string());
        }
    }
}

/// Re-validates stored `GamescopeInvocation.flags` at projection boundaries against
/// the closed flag and canonical positive-dimension grammar.
pub(crate) fn safe_flags(raw: &[String]) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut omitted = false;
    let mut i = 0;
    while i < raw.len() {
        let token = &raw[i];
        if out.len() >= 64 {
            omitted = true;
            break;
        }
        if matches!(
            token.as_str(),
            "-f" | "-b" | "--fullscreen" | "--borderless" | "--hdr-enabled" | "--adaptive-sync"
        ) {
            out.push(token.clone());
            i += 1;
        } else if matches!(
            token.as_str(),
            "-w" | "-h"
                | "-W"
                | "-H"
                | "--nested-width"
                | "--nested-height"
                | "--output-width"
                | "--output-height"
        ) {
            let valid_number = raw.get(i + 1).is_some_and(|next| {
                !next.is_empty()
                    && next.bytes().all(|b| b.is_ascii_digit())
                    && next
                        .parse::<u32>()
                        .is_ok_and(|n| (1..=65536).contains(&n) && n.to_string() == *next)
            });
            if valid_number && out.len() + 2 <= 64 {
                out.push(token.clone());
                out.push(raw[i + 1].clone());
                i += 2;
            } else {
                omitted = true;
                i += 1;
            }
        } else {
            omitted = true;
            i += 1;
        }
    }
    (out, omitted)
}

impl GamescopeInvocation {
    /// Latest literal argument for one option in one invocation, not effective game FPS.
    pub fn last_limit(&self, kind: GamescopeLimitKind) -> Option<u32> {
        self.limits
            .iter()
            .rev()
            .find(|limit| limit.kind == kind)
            .map(|limit| limit.value)
    }

    /// Shared, redacted evidence for the settings card and frame-limit overview.
    pub fn limit_facts(&self, kind: GamescopeLimitKind) -> Vec<String> {
        let current = kind.configured_value(self.last_limit(kind));
        let declared: Vec<_> = self
            .limits
            .iter()
            .filter(|limit| limit.kind == kind)
            .map(|limit| limit.value.to_string())
            .collect();
        let mut facts = vec![
            format!("Source: {}", self.source_label()),
            format!("Launch-chain wrapper position: {}", self.wrapper_index.saturating_add(1)),
            format!("Option: {}", kind.argument()),
            format!("Configured: {current}"),
            kind.explanation().into(),
            "Configured arguments do not establish runtime use, installed Gamescope version or measured FPS. Other limiters may also apply.".into(),
            "An absent argument is not evidence that the game is uncapped.".into(),
            format!("Mangoapp requested in this invocation: {}", self.mangoapp_requested),
            "Source: C015\nhttps://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/src/main.cpp\nRevision: 309eee74f967d458cf71836619132010f88ee796".into(),
        ];
        if declared.len() > 1 {
            facts.push(format!("Arguments in order: {}. The last declaration is shown; earlier arguments are retained here.", declared.join(" → ")));
        }
        facts
    }

    pub fn source_label(&self) -> &'static str {
        match self.source.as_str() {
            "steam.launch_options" => "Steam launch options",
            _ => "Unmapped source (private label withheld)",
        }
    }
}

impl GamescopeLimitKind {
    pub const ALL: [Self; 3] = [Self::Foreground, Self::Background, Self::RefreshDivisor];

    pub fn label(self) -> &'static str {
        match self {
            Self::Foreground => "Foreground rate",
            Self::Background => "Background rate",
            Self::RefreshDivisor => "Refresh-dependent limit",
        }
    }

    pub fn argument(self) -> &'static str {
        match self {
            Self::Foreground => "--nested-refresh",
            Self::Background => "--nested-unfocused-refresh",
            Self::RefreshDivisor => "--framerate-limit",
        }
    }

    pub fn configured_value(self, value: Option<u32>) -> String {
        match (self, value) {
            (_, None) => "Not declared".into(),
            (Self::RefreshDivisor, Some(0)) => "Disabled (0) · configured".into(),
            (_, Some(0)) => "Default (0) · configured".into(),
            (Self::RefreshDivisor, Some(value)) => format!("{value} · refresh-dependent"),
            (_, Some(value)) => format!("{value} FPS · configured"),
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::Foreground => {
                "Requested game refresh rate. Zero leaves default behavior; it does not establish an uncapped game."
            }
            Self::Background => {
                "Requested rate when unfocused, separate from foreground play. Zero leaves default behavior."
            }
            Self::RefreshDivisor => {
                "This limiter uses divisors of the refresh rate. Its argument is not an exact FPS result; zero disables this limiter only."
            }
        }
    }
}
