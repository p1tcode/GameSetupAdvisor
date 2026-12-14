//! Shared Gamescope invocation and frame-limit data types.
//!
//! Kept free of `schemars` and higher-layer dependencies so `gsa-launch` and `gsa-run`
//! can stay minimal while `gsa-collect` attaches schema metadata on `AutomaticReport`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GamescopeInvocation {
    /// Zero-based position in `LaunchChain::wrappers`, preserving nested invocations.
    pub wrapper_index: usize,
    pub source: String,
    /// In argument order, including superseded declarations.
    pub limits: Vec<GamescopeLimit>,
    pub mangoapp_requested: bool,
    /// Allowlisted canonicalized Gamescope flags in argument order; absent in older captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GamescopeLimit {
    pub kind: GamescopeLimitKind,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamescopeLimitKind {
    Foreground,
    Background,
    RefreshDivisor,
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
            "steam.launch_options" | "steam.shortcuts_launch_options" => {
                Some(Self::SteamLaunchOptions)
            }
            "gsa.global" => Some(Self::GsaGlobal),
            "gsa.game" => Some(Self::GsaGame),
            "lutris.game" => Some(Self::LutrisGame),
            "lutris.system" => Some(Self::LutrisSystem),
            "lutris.runner" => Some(Self::LutrisRunner),
            "heroic.game" | "heroic.game.gamescope" => Some(Self::HeroicGame),
            "heroic.global" | "heroic.global.gamescope" => Some(Self::HeroicGlobal),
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
            format!(
                "Launch-chain wrapper position: {}",
                self.wrapper_index.saturating_add(1)
            ),
            format!("Option: {}", kind.argument()),
            format!("Configured: {current}"),
            kind.explanation().into(),
            "Configured arguments do not establish runtime use, installed Gamescope version or measured FPS. Other limiters may also apply.".into(),
            "An absent argument is not evidence that the game is uncapped.".into(),
            format!("Mangoapp requested in this invocation: {}", self.mangoapp_requested),
            "Source: C015\nhttps://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/src/main.cpp\nRevision: 309eee74f967d458cf71836619132010f88ee796".into(),
        ];
        if declared.len() > 1 {
            facts.push(format!(
                "Arguments in order: {}. The last declaration is shown; earlier arguments are retained here.",
                declared.join(" → ")
            ));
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Foreground => "Foreground rate",
            Self::Background => "Background rate",
            Self::RefreshDivisor => "Refresh-dependent limit",
        }
    }

    pub const fn argument(self) -> &'static str {
        match self {
            Self::Foreground => "--nested-refresh",
            Self::Background => "--nested-unfocused-refresh",
            Self::RefreshDivisor => "--framerate-limit",
        }
    }

    pub const fn flag(self) -> &'static str {
        self.argument()
    }

    pub const fn source_key(self) -> &'static str {
        match self {
            Self::Foreground => "gamescope.nested_refresh",
            Self::Background => "gamescope.nested_unfocused_refresh",
            Self::RefreshDivisor => "gamescope.framerate_limit",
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

    pub const fn explanation(self) -> &'static str {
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
    use super::GamescopeSource;

    #[test]
    fn parses_all_collector_emitted_gamescope_sources() {
        for source in [
            "steam.launch_options",
            "steam.shortcuts_launch_options",
            "gsa.global",
            "gsa.game",
            "lutris.game",
            "lutris.system",
            "lutris.runner",
            "heroic.game",
            "heroic.global",
            "heroic.game.gamescope",
            "heroic.global.gamescope",
            "faugus.launch_arguments",
            "faugus.game",
            "faugus.global",
            "faugus.environment",
        ] {
            assert!(
                GamescopeSource::parse(source).is_some(),
                "GamescopeSource::parse must recognize collector source `{source}`"
            );
        }
    }
}
