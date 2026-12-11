//! Bounded literal option collection and shared display semantics, not runtime resolution.
use super::model::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind};

const BOOL_FLAGS: &[&str] = &[
    "-f",
    "-b",
    "-g",
    "-e",
    "--fullscreen",
    "--borderless",
    "--grab",
    "--steam",
    "--force-grab-cursor",
    "--force-windows-fullscreen",
    "--hdr-enabled",
    "--hdr-itm-enabled",
    "--hdr-itm-enable",
    "--hdr-debug-force-support",
    "--hdr-debug-force-output",
    "--adaptive-sync",
    "--mangoapp",
    "--expose-wayland",
    "--immediate-flips",
    "--rt",
    "--force-composition",
    "--disable-layers",
    "--disable-color-management",
    "--keep-alive",
];

fn enum_allowed_values(option: &str) -> Option<&'static [&'static str]> {
    match option {
        "-F" | "--filter" => Some(&["linear", "nearest", "fsr", "nis", "pixel", "sgsr"]),
        "-S" | "--scaler" => Some(&["auto", "integer", "fit", "fill", "stretch"]),
        "--backend" => Some(&["auto", "drm", "sdl", "openvr", "headless", "wayland"]),
        "--force-orientation" => Some(&["left", "right", "normal", "upsidedown"]),
        "--generate-drm-mode" => Some(&["cvt", "fixed"]),
        _ => None,
    }
}

fn integer_flag_bounds(option: &str) -> Option<(u32, u32)> {
    match option {
        "-w"
        | "-h"
        | "-W"
        | "-H"
        | "--nested-width"
        | "--nested-height"
        | "--output-width"
        | "--output-height"
        | "--cursor-scale-height" => Some((1, 65536)),
        "--sharpness" | "--fsr-sharpness" => Some((0, 20)),
        "--hdr-sdr-content-nits" | "--hdr-itm-target-nits" => Some((1, 10000)),
        "--hdr-itm-sdr-nits" => Some((1, 1000)),
        "-C" | "--hide-cursor-delay" => Some((0, 600_000)),
        "--xwayland-count" => Some((1, 16)),
        "--display-index" => Some((0, 32)),
        _ => None,
    }
}

fn is_decimal_flag(option: &str) -> bool {
    matches!(
        option,
        "-s" | "--mouse-sensitivity" | "-m" | "--max-scale" | "--sdr-gamut-wideness"
    )
}

fn is_valid_decimal(value: &str) -> bool {
    if value.is_empty() || value.len() > 8 {
        return false;
    }
    let mut parts = value.split('.');
    let Some(whole) = parts.next() else {
        return false;
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match parts.next() {
        None => true,
        Some(frac) => {
            parts.next().is_none() && !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit())
        }
    }
}

fn is_valid_pci_device_id(value: &str) -> bool {
    let Some((vendor, device)) = value.split_once(':') else {
        return false;
    };
    vendor.len() == 4
        && device.len() == 4
        && vendor.bytes().all(|b| b.is_ascii_hexdigit())
        && device.bytes().all(|b| b.is_ascii_hexdigit())
}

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
            && [
                "-r", "-o", "-w", "-h", "-W", "-H", "-F", "-S", "-s", "-m", "-C",
            ]
            .iter()
            .any(|short| argument.starts_with(short))
        {
            (&argument[..2], Some(&argument[2..]))
        } else {
            (argument.as_str(), None)
        };
        if BOOL_FLAGS.contains(&option) {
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

        let next_value = |inline: Option<&str>, at: &mut usize| -> Option<String> {
            match inline {
                Some(val) => Some(val.to_owned()),
                None => {
                    let next = words.get(*at)?;
                    if !next.plain {
                        return None;
                    }
                    *at += 1;
                    Some(next.text.clone())
                }
            }
        };

        if let Some(allowed) = enum_allowed_values(option) {
            let val = next_value(inline, at)?;
            if !allowed.contains(&val.as_str()) || invocation.flags.len() + 2 > 64 {
                return None;
            }
            invocation.flags.push(option.to_owned());
            invocation.flags.push(val);
            continue;
        }

        if is_decimal_flag(option) {
            let val = next_value(inline, at)?;
            if !is_valid_decimal(&val) || invocation.flags.len() + 2 > 64 {
                return None;
            }
            invocation.flags.push(option.to_owned());
            invocation.flags.push(val);
            continue;
        }

        if option == "--prefer-vk-device" {
            let val = next_value(inline, at)?;
            if !is_valid_pci_device_id(&val) || invocation.flags.len() + 2 > 64 {
                return None;
            }
            invocation.flags.push(option.to_owned());
            invocation.flags.push(val);
            continue;
        }

        let limit_kind = match option {
            "-r" | "--nested-refresh" => Some(GamescopeLimitKind::Foreground),
            "-o" | "--nested-unfocused-refresh" => Some(GamescopeLimitKind::Background),
            "--framerate-limit" => Some(GamescopeLimitKind::RefreshDivisor),
            _ => None,
        };
        let bounds = if limit_kind.is_some() {
            (0, 65536)
        } else {
            integer_flag_bounds(option)?
        };
        let number = next_value(inline, at)?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value = number.parse::<u32>().ok()?;
        if value < bounds.0 || value > bounds.1 {
            return None;
        }
        if let Some(kind) = limit_kind {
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
/// the closed flag, enum, decimal, PCI-ID, and bounded-integer grammar.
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
        if token != "--mangoapp" && BOOL_FLAGS.contains(&token.as_str()) {
            out.push(token.clone());
            i += 1;
        } else if let Some(allowed) = enum_allowed_values(token.as_str()) {
            let valid = raw
                .get(i + 1)
                .is_some_and(|next| allowed.contains(&next.as_str()));
            if valid && out.len() + 2 <= 64 {
                out.push(token.clone());
                out.push(raw[i + 1].clone());
                i += 2;
            } else {
                omitted = true;
                i += 1;
            }
        } else if is_decimal_flag(token.as_str()) {
            let valid = raw.get(i + 1).is_some_and(|next| is_valid_decimal(next));
            if valid && out.len() + 2 <= 64 {
                out.push(token.clone());
                out.push(raw[i + 1].clone());
                i += 2;
            } else {
                omitted = true;
                i += 1;
            }
        } else if token == "--prefer-vk-device" {
            let valid = raw
                .get(i + 1)
                .is_some_and(|next| is_valid_pci_device_id(next));
            if valid && out.len() + 2 <= 64 {
                out.push(token.clone());
                out.push(raw[i + 1].clone());
                i += 2;
            } else {
                omitted = true;
                i += 1;
            }
        } else if let Some((min_v, max_v)) = integer_flag_bounds(token.as_str()) {
            let valid_number = raw.get(i + 1).is_some_and(|next| {
                !next.is_empty()
                    && next.bytes().all(|b| b.is_ascii_digit())
                    && next
                        .parse::<u32>()
                        .is_ok_and(|n| (min_v..=max_v).contains(&n) && n.to_string() == *next)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamescopeSource {
    SteamLaunchOptions,
    GsaGlobal,
    GsaGame,
    LutrisGame,
    LutrisSystem,
    LutrisRunner,
    HeroicGame,
    HeroicGlobal,
    FaugusLaunchArguments,
    FaugusGame,
    FaugusGlobal,
    FaugusEnvironment,
}

impl GamescopeSource {
    pub fn parse(source: &str) -> Option<Self> {
        match source {
            "steam.launch_options" => Some(Self::SteamLaunchOptions),
            "gsa.global" => Some(Self::GsaGlobal),
            "gsa.game" => Some(Self::GsaGame),
            "lutris.game" => Some(Self::LutrisGame),
            "lutris.system" => Some(Self::LutrisSystem),
            "lutris.runner" => Some(Self::LutrisRunner),
            "heroic.game" => Some(Self::HeroicGame),
            "heroic.global" => Some(Self::HeroicGlobal),
            "faugus.launch_arguments" => Some(Self::FaugusLaunchArguments),
            "faugus.game" => Some(Self::FaugusGame),
            "faugus.global" => Some(Self::FaugusGlobal),
            "faugus.environment" => Some(Self::FaugusEnvironment),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SteamLaunchOptions => "Steam launch options",
            Self::GsaGlobal => "GSA global launch profile",
            Self::GsaGame => "GSA per-game launch profile",
            Self::LutrisGame => "Lutris per-game launch options",
            Self::LutrisSystem => "Lutris system launch options",
            Self::LutrisRunner => "Lutris runner launch options",
            Self::HeroicGame => "Heroic per-game wrapper options",
            Self::HeroicGlobal => "Heroic global wrapper options",
            Self::FaugusLaunchArguments => "Faugus launch arguments",
            Self::FaugusGame => "Faugus per-game launch options",
            Self::FaugusGlobal => "Faugus global launch options",
            Self::FaugusEnvironment => "Faugus environment",
        }
    }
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
        GamescopeSource::parse(&self.source).map_or(
            "Unmapped source (private label withheld)",
            GamescopeSource::label,
        )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamescope_source_label_covers_all_launchers_and_withholds_unmapped() {
        for (source, expected) in [
            ("steam.launch_options", "Steam launch options"),
            ("gsa.global", "GSA global launch profile"),
            ("gsa.game", "GSA per-game launch profile"),
            ("lutris.game", "Lutris per-game launch options"),
            ("lutris.system", "Lutris system launch options"),
            ("lutris.runner", "Lutris runner launch options"),
            ("heroic.game", "Heroic per-game wrapper options"),
            ("heroic.global", "Heroic global wrapper options"),
            ("faugus.launch_arguments", "Faugus launch arguments"),
            ("faugus.game", "Faugus per-game launch options"),
            ("faugus.global", "Faugus global launch options"),
            ("faugus.environment", "Faugus environment"),
        ] {
            let inv = GamescopeInvocation {
                wrapper_index: 0,
                source: source.into(),
                limits: Vec::new(),
                mangoapp_requested: false,
                flags: Vec::new(),
            };
            assert_eq!(inv.source_label(), expected);
        }

        let unmapped = GamescopeInvocation {
            wrapper_index: 0,
            source: "/home/secret/custom_wrapper".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: Vec::new(),
        };
        assert_eq!(
            unmapped.source_label(),
            "Unmapped source (private label withheld)"
        );
    }
}
