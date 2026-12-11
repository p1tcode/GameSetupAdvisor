//! Compare declared caps with an explicit goal; never calculate an effective cap.
use super::{AutomaticReport, ChainStatus, GamescopeLimitKind, pacing};
use gsa_core::model::SettingValue;

/// A comparison preference, never a detected setting or a tuning recommendation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goal {
    #[default]
    Inspect,
    Maximum,
    Target(u16),
    Unresolved,
}

impl Goal {
    pub fn from_report(report: &AutomaticReport) -> Self {
        match (
            report.inspection.goal.maximum_fps,
            report.inspection.goal.target_fps,
        ) {
            (false, None) => Self::Inspect,
            (true, None) => Self::Maximum,
            (false, Some(target @ 1..=1000)) => Self::Target(target),
            _ => Self::Unresolved,
        }
    }

    pub fn target(self) -> Option<u16> {
        match self {
            Self::Target(target @ 1..=1000) => Some(target),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Inspect => "Inspect configured caps".into(),
            Self::Maximum => "Maximum FPS".into(),
            Self::Target(target @ 1..=1000) => format!("{target} FPS target"),
            _ => "Goal unresolved · choose one valid goal".into(),
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::Inspect => {
                "Choose a goal to compare these settings. A deliberate cap can be useful."
            }
            Self::Maximum => {
                "Look for unwanted caps. Keep intentional or game-required limits; this view does not recommend removing them."
            }
            Self::Target(1..=1000) => {
                "Compare with your intended cap. A matching value does not guarantee that FPS; lower caps may deserve a closer look."
            }
            _ => "The saved goal is invalid or conflicting. No goal comparison is made.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Limit {
    pub title: String,
    /// Exact supported option, with its numeric assignment when unambiguous.
    pub setting: String,
    pub current: String,
    pub context: &'static str,
    pub explanation: &'static str,
    pub facts: Vec<String>,
    /// A single positive configured cap, not a candidate, selectable list or divisor.
    pub fps: Option<f64>,
}

impl Limit {
    pub fn comparison(&self, goal: Goal) -> &'static str {
        let Some(fps) = self.fps else {
            return self.context;
        };
        if goal == Goal::Maximum {
            return "Cap to inspect";
        }
        let Some(target) = goal.target() else {
            return self.context;
        };
        if fps < f64::from(target) {
            "Below your target"
        } else if fps > f64::from(target) {
            "Above your target"
        } else {
            "Matches your target"
        }
    }

    pub fn attention(&self, goal: Goal) -> bool {
        self.fps.is_some_and(|fps| {
            goal == Goal::Maximum || goal.target().is_some_and(|target| fps < f64::from(target))
        })
    }

    pub fn guidance(&self, goal: Goal) -> &'static str {
        if self.attention(goal) {
            "If active, this cap limits the FPS you want. Check why it was set before changing it."
        } else if self.fps.is_some() && goal.target().is_some() {
            "This cap is at or above your goal. Other limits or performance can still keep FPS lower."
        } else {
            self.explanation
        }
    }
}

pub const LIMITATION: &str = "Configured caps, not measured FPS. Your goal does not change advice or game settings. Several rows can describe one limiter; they do not prove competing limiters. Renderer, active choices and runtime participation remain unverified.";

fn assignment(key: &str, value: Option<&pacing::Value>) -> String {
    match value {
        Some(pacing::Value::Rates(rates))
            if rates.len() == 1 && rates[0].is_finite() && rates[0].abs() <= 65536.0 =>
        {
            format!("{key}={}", rates[0])
        }
        _ => key.into(),
    }
}

pub fn limits(report: &AutomaticReport) -> Vec<Limit> {
    use pacing::{OptionKey as O, Value};
    let mut rows = Vec::new();
    for setting in pacing::settings(&report.configuration.pacing) {
        if !matches!(
            setting.option,
            O::MangoFpsLimit
                | O::MangoFpsEnvironment
                | O::DxgiMaxFrameRate
                | O::D3d9MaxFrameRate
                | O::DxvkMaxFrameRate
                | O::DxvkFpsEnvironment
                | O::Vkd3dFpsEnvironment
        ) {
            continue;
        }
        if !report.configuration.pacing.iter().any(|layer| {
            !layer.source.preset()
                && layer
                    .declarations
                    .iter()
                    .any(|d| d.option == setting.option)
        }) {
            continue;
        }
        let legacy = setting.option == O::DxvkFpsEnvironment;
        let fps = match &setting.resolved {
            Some(Value::Rates(rates))
                if !legacy
                    && rates.len() == 1
                    && rates[0].is_finite()
                    && (0.0..=65536.0).contains(&rates[0])
                    && rates[0] > 0.0 =>
            {
                Some(rates[0])
            }
            _ => None,
        };
        rows.push(Limit {
            title: setting.option.title().into(),
            setting: setting.literal.as_ref().map_or_else(
                || assignment(setting.option.key(), setting.resolved.as_ref()),
                |value| format!("{}={value}", setting.option.key()),
            ),
            current: setting.current,
            context: if setting.uncertain {
                setting.note.unwrap_or("Selection unresolved")
            } else if legacy {
                "Legacy option · DXVK version unverified"
            } else if setting.option == O::Vkd3dFpsEnvironment && setting.resolved.is_none() {
                "Saved only · not passed by GOverlay"
            } else if matches!(&setting.resolved, Some(Value::Rates(r)) if r.len() > 1) {
                "Selectable choices"
            } else if fps.is_some() {
                "Configured cap"
            } else {
                "No fixed positive cap"
            },
            explanation: if setting.uncertain {
                "The applicable value is unresolved. Open evidence to inspect the collected declarations."
            } else if legacy {
                "Support depends on the DXVK build. This legacy value is excluded from goal comparisons."
            } else if setting.resolved.is_none() {
                "This saved value is not passed by the selected GOverlay configuration."
            } else if matches!(&setting.resolved, Some(Value::Rates(r)) if r.len() > 1) {
                "These are selectable choices. The choice used during gameplay is unknown."
            } else {
                "Only describes this limiter. It does not establish the game's actual FPS or active limiter."
            },
            facts: setting.facts,
            fps,
        });
    }
    for (index, invocation) in report.launch.chain.gamescope.iter().enumerate() {
        for kind in GamescopeLimitKind::ALL {
            let Some(value) = invocation.last_limit(kind) else {
                continue;
            };
            let foreground = kind == GamescopeLimitKind::Foreground;
            let resolved = report.launch.chain.status == ChainStatus::Supported;
            rows.push(Limit {
                title: format!("Gamescope {} · {}", index + 1, kind.label()),
                setting: format!("{}={value}", kind.argument()),
                current: kind.configured_value(Some(value)),
                context: if !resolved {
                    "Launch syntax unresolved"
                } else if kind == GamescopeLimitKind::RefreshDivisor {
                    "Refresh-rate divisor"
                } else if !foreground {
                    "Background only"
                } else if value == 0 {
                    "Default behavior"
                } else {
                    "Configured cap"
                },
                explanation: kind.explanation(),
                facts: invocation.limit_facts(kind),
                fps: (resolved && foreground && value > 0).then_some(f64::from(value)),
            });
        }
    }
    for layer in &report.configuration.pacing {
        let Some(preset) = layer
            .preset
            .as_ref()
            .filter(|_| layer.source.preset() && layer.issue.is_none())
        else {
            continue;
        };
        if let Some(declaration) = layer
            .declarations
            .iter()
            .rev()
            .find(|d| d.option == O::MangoFpsLimit)
        {
            rows.push(Limit {
                title: format!("MangoHud · Preset {} · fps_limit", preset.number),
                setting: assignment(O::MangoFpsLimit.key(), Some(&declaration.value)),
                current: O::MangoFpsLimit.display(&declaration.value),
                context: "Preset candidate · active choice unverified",
                explanation: "A selectable preset, not the current cap. Main configuration can override it.",
                facts: vec![
                    format!("Source: {}", layer.source.label()),
                    format!("Preset: {} · Built-in inheritance: {}", preset.number, preset.inherits_builtin),
                    format!("fps_limit: {}", O::MangoFpsLimit.display(&declaration.value)),
                    "The active preset and inherited built-in values are unverified. Main-file and inline values can override this declaration. This row is excluded from goal comparisons.".into(),
                    layer.source.reference().into(),
                ],
                fps: None,
            });
        }
    }
    for (key, name) in [
        (
            "unreal.default.FrameRateLimit",
            "Game · Default frame limit",
        ),
        (
            "unreal.saved_windows.FrameRateLimit",
            "Game · Saved Windows frame limit",
        ),
        (
            "unreal.saved_windows_no_editor.FrameRateLimit",
            "Game · Saved WindowsNoEditor frame limit",
        ),
        (
            "unreal.saved_linux.FrameRateLimit",
            "Game · Saved Linux frame limit",
        ),
    ] {
        if let Some(value) = report.configuration.game_declarations.get(key) {
            rows.push(Limit {
                title: name.into(),
                setting: match value {
                    SettingValue::Integer(n) if *n >= 0 => format!("FrameRateLimit={n}"),
                    _ => "FrameRateLimit".into(),
                },
                current: match value {
                    SettingValue::Integer(n) if *n > 0 => format!("{n} FPS"),
                    SettingValue::Integer(0) => "Unlimited (0)".into(),
                    _ => "Unknown".into(),
                },
                context: "Candidate game file",
                explanation: "A saved game setting was found. Use by this game is unverified, so it is not compared with your goal.",
                facts: vec![
                    format!("Source: {key}"),
                    "This candidate game file does not establish the active frame limit. No change is recommended without checking which configuration the game uses and whether the cap is intentional or game-required.".into(),
                ],
                fps: None,
            });
        }
    }
    rows
}
