//! Saved launcher choices and documented layering, separate from launch execution.
use super::{AutomaticReport, Launcher};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentOrder {
    FaugusGlobalLast,
    LutrisCascade,
    HeroicGameList,
    HeroicGlobalList,
    BottlesBottle,
}
impl EnvironmentOrder {
    pub fn label(self) -> &'static str {
        match self {
            Self::FaugusGlobalLast => "Global environment overrides launch arguments",
            Self::LutrisCascade => "Game settings override runner and system settings",
            Self::HeroicGameList => "Game environment list replaces global list",
            Self::HeroicGlobalList => "Global environment list selected",
            Self::BottlesBottle => "Bottle parameters and environment apply to this program",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::FaugusGlobalLast => {
                "Faugus loads envar.json after extracting assignments from the launch command. An assignment in that global file wins for the same variable."
            }
            Self::LutrisCascade => {
                "Lutris merges environment variables by name: system, then runner, then game. Unrelated values from earlier profiles remain."
            }
            Self::HeroicGameList => {
                "This game's enviromentOptions list replaces the whole global list, including when the game list is empty. Global entries are not merged into it."
            }
            Self::HeroicGlobalList => {
                "This game has no environment-list override, so the saved global enviromentOptions list is selected."
            }
            Self::BottlesBottle => {
                "Bottles stores per-bottle environment variables and parameter switches (GameMode, MangoHud, Gamescope, sync, DXVK/VKD3D) in bottle.yml."
            }
        }
    }
    pub fn launcher(self) -> Launcher {
        match self {
            Self::FaugusGlobalLast => Launcher::Faugus,
            Self::LutrisCascade => Launcher::Lutris,
            Self::HeroicGameList | Self::HeroicGlobalList => Launcher::Heroic,
            Self::BottlesBottle => Launcher::Bottles,
        }
    }
    pub fn reference(self) -> &'static str {
        match self {
            Self::FaugusGlobalLast => {
                "C040 · Faugus saved configuration order\nhttps://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/runner.py\nRevision: e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb\nThe same relevant order was checked at bc87d336bb76804c1d747e95a33274e67058be23 (2.5.4). Generated child-only GPU selections and later wrappers can still affect launch behavior."
            }
            Self::LutrisCascade => {
                "C041 · Lutris configuration cascade and launch controls\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/config.py\nRevision: 159d7a21e5f171b815328e7e85aa40cfc3125ac8\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runner_interpreter.py\nSaved checkbox requests remain conditional on launcher checks and installed tools; defaults and generated runner environment remain separate."
            }
            Self::HeroicGameList | Self::HeroicGlobalList => {
                "C042 · Heroic selected environment list\nhttps://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/59fd6cc39418415dec5c99339d63fd4d62f1d584/src/backend/game_config.ts\nRevision: 59fd6cc39418415dec5c99339d63fd4d62f1d584\nThe defaultSettings/gameSettings merge is shallow. Generated compatibility settings, quotes, wrappers and inherited environment remain separate from these saved lists."
            }
            Self::BottlesBottle => {
                "Bottles · bottle.yml configuration\nhttps://github.com/bottlesdevs/Bottles\nSaved bottle parameters and environment variables remain separate from runner defaults and inherited environment."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LauncherControl {
    GameMode,
    MangoHud,
    Gamescope,
}
impl LauncherControl {
    pub fn label(self) -> &'static str {
        match self {
            Self::GameMode => "GameMode",
            Self::MangoHud => "MangoHud",
            Self::Gamescope => "Gamescope",
        }
    }
    pub fn field(self, launcher: Launcher) -> &'static str {
        match (launcher, self) {
            (Launcher::Heroic, Self::GameMode) => "useGameMode",
            (Launcher::Heroic, Self::MangoHud) => "showMangohud",
            (_, Self::GameMode) => "gamemode",
            (_, Self::MangoHud) => "mangohud",
            (_, Self::Gamescope) => "gamescope",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ControlSource {
    FaugusGlobal,
    FaugusGame,
    LutrisSystem,
    LutrisRunner,
    LutrisGame,
    HeroicGlobal,
    HeroicGame,
    BottlesBottle,
}
impl ControlSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::FaugusGlobal => "Faugus global settings",
            Self::FaugusGame => "Faugus game settings",
            Self::LutrisSystem => "Lutris system settings",
            Self::LutrisRunner => "Lutris runner settings",
            Self::LutrisGame => "Lutris game settings",
            Self::HeroicGlobal => "Heroic global settings",
            Self::HeroicGame => "Heroic game settings",
            Self::BottlesBottle => "Bottles bottle settings",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SavedControl {
    pub key: LauncherControl,
    pub value: Option<bool>,
    pub source: ControlSource,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LauncherConfiguration {
    pub environment_order: EnvironmentOrder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wine: Option<super::lutris_wine::Setup>,
    /// All selected saved configuration inputs parsed; not a runtime claim.
    pub complete: bool,
    pub launch_unresolved: bool,
    #[cfg_attr(feature = "schema", schemars(length(max = 9)))]
    pub controls: Vec<SavedControl>,
}
impl LauncherConfiguration {
    #[doc(hidden)]
    pub fn new(environment_order: EnvironmentOrder) -> Self {
        Self {
            environment_order,
            wine: None,
            complete: false,
            launch_unresolved: false,
            controls: Vec::new(),
        }
    }
    pub fn facts(&self) -> Vec<String> {
        vec![self.environment_order.description().into(),
            if self.complete { "Selected saved configuration was read. Installed launcher code, generated defaults and runtime use were not verified." } else { "Configuration collection is incomplete. Saved declarations below do not establish a final selection." }.into(),
            if self.launch_unresolved { "Launch syntax or additional commands are unresolved. Command content stays private and was not executed; launch effects are unverified." } else { "No additional commands were found in the supported fields. This does not prove the absence of other wrappers or inherited environment." }.into(),
            self.environment_order.reference().into()]
    }
}

/// A supported installed Lutris entry and the game configuration selected by it.
#[doc(hidden)]
pub fn indexed_lutris_profile(report: &AutomaticReport) -> bool {
    use super::{LaunchPlatform, Method};
    let read = |source, method| {
        report
            .evidence
            .observations
            .iter()
            .any(|o| o.source == source && o.method == method && o.sha256.is_some())
    };
    report.integration.launcher == Launcher::Lutris
        && report.runner.execution.as_ref().is_some_and(|e| {
            e.source.as_deref().is_some_and(|s| {
                s == "lutris.library.runner"
                    || (s.starts_with("lutris.") && s.ends_with(".PROTONPATH"))
            }) && matches!(
                e.platform,
                LaunchPlatform::Windows | LaunchPlatform::NativeLinux
            )
        })
        && report
            .launch
            .launcher_configuration
            .as_ref()
            .is_some_and(|p| {
                p.environment_order == EnvironmentOrder::LutrisCascade
                    && p.complete
                    && !p.launch_unresolved
            })
        && read("lutris.library_index", Method::Index)
        && read("lutris.game", Method::Configuration)
        && !report.evidence.coverage.iter().any(|g| {
            matches!(
                g.source.as_str(),
                "lutris.game" | "lutris.library_index" | "selected_configuration"
            )
        })
}

/// Only saved-layer precedence. Deliberately does not mark a launch chain supported
/// or authorize runner- or version-dependent recommendations.
#[doc(hidden)]
pub fn saved_order_known(report: &AutomaticReport) -> bool {
    super::environment::resolved(report)
        || (report
            .launch
            .launcher_configuration
            .as_ref()
            .is_some_and(|c| {
                c.complete && c.environment_order.launcher() == report.integration.launcher
            })
            && matches!(
                report.status,
                gsa_core::model::AnalysisStatus::Completed
                    | gsa_core::model::AnalysisStatus::Partial
            )
            && report.guard.state == crate::guard::GuardState::Completed
            && report.guard.reason.is_none()
            && !report
                .launch
                .facts
                .diagnostics
                .contains(&gsa_core::model::Diagnostic::InputTooLarge)
            && !report
                .launch
                .facts
                .diagnostics
                .contains(&gsa_core::model::Diagnostic::UnsupportedLaunchSyntax))
}

pub(crate) fn control(
    config: &mut super::adapters::Configuration,
    key: LauncherControl,
    value: Option<&serde_json::Value>,
    source: ControlSource,
) {
    let Some(value) = value else {
        return;
    };
    let parsed = value.as_bool().or_else(|| match value.as_str()? {
        "True" | "true" | "TRUE" if source != ControlSource::FaugusGame => Some(true),
        "False" | "false" | "FALSE" if source != ControlSource::FaugusGame => Some(false),
        "" if source == ControlSource::FaugusGame => Some(false),
        "gamemode" if key == LauncherControl::GameMode && source == ControlSource::FaugusGame => {
            Some(true)
        }
        "mangohud" if key == LauncherControl::MangoHud && source == ControlSource::FaugusGame => {
            Some(true)
        }
        _ => None,
    });
    if let Some(profile) = &mut config.launcher_configuration {
        profile.controls.push(SavedControl {
            key,
            value: parsed,
            source,
        });
    }
    let tool = match key {
        LauncherControl::GameMode => "gamemode.launcher_requested",
        LauncherControl::MangoHud => "mangohud.launcher_requested",
        LauncherControl::Gamescope => "gamescope.launcher_requested",
    };
    config.tools.insert(
        tool.into(),
        parsed.map_or(
            gsa_core::model::SettingValue::Unknown,
            gsa_core::model::SettingValue::Boolean,
        ),
    );
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn example() -> AutomaticReport {
    let mut report = crate::collection::test_fixtures::capture();
    report.integration.launcher = Launcher::Lutris;
    report.integration.id = "lutris-native".into();
    report.game.instance = "lutris-native".into();
    report.game.key = "lutris-native-0123456789ab".into();
    report.launch.chain = super::LaunchChain::default();
    report.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        environment_order: EnvironmentOrder::LutrisCascade,
        complete: true,
        launch_unresolved: false,
        controls: vec![
            SavedControl {
                key: LauncherControl::GameMode,
                value: Some(true),
                source: ControlSource::LutrisSystem,
            },
            SavedControl {
                key: LauncherControl::GameMode,
                value: Some(false),
                source: ControlSource::LutrisGame,
            },
            SavedControl {
                key: LauncherControl::MangoHud,
                value: Some(true),
                source: ControlSource::LutrisRunner,
            },
        ],
    });
    for (source, value) in [("lutris.system", "1"), ("lutris.game", "0")] {
        super::proton_config::record(
            &mut report.configuration.proton,
            "PROTON_NO_FSYNC",
            value,
            source,
            super::pacing::Selection::Configured,
        );
    }
    report
}
