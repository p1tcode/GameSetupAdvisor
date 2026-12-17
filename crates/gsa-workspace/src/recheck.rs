//! Verify a requested edit against a fresh assessment of the same installation.
use super::{ReportView, cards};
use crate::{
    advice::{Action, Operation, Value, steam_wrappers},
    collection::{
        self, AutomaticReport, Launcher, Wrapper, environment, graphics_config, proton_config,
    },
    model::{EnvironmentKey, SettingValue},
};

#[derive(Clone)]
pub(super) struct Recheck {
    key: String,
    original_attempt: super::AttemptToken,
    target: Target,
}

#[derive(Clone)]
enum Target {
    Fields(Vec<Field>),
    SteamWrapper(steam_wrappers::Edit),
}

#[derive(Clone)]
struct Field {
    name: String,
    expected: Option<String>,
    original_source: Option<&'static str>,
    goverlay_scope: Option<environment::GoverlayScope>,
}

struct Reading {
    value: Option<String>,
    source: &'static str,
    disabled: bool,
}
const FGMOD: &str = "The selected GOverlay fgmod script";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecheckStatus {
    Confirmed,
    Different,
    Unverified,
}

impl RecheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Confirmed => "Change confirmed",
            Self::Different => "Setting still differs",
            Self::Unverified => "Couldn’t verify this change",
        }
    }
}

impl ReportView {
    pub fn can_recheck(&self, card_id: &str) -> bool {
        self.recheck_for(card_id).is_some()
    }
    pub(super) fn recheck_for(&self, card_id: &str) -> Option<Recheck> {
        if !self.finalizable() {
            return None;
        }
        let report = &self._captured;
        let findings = &report.assessment.advice.as_ref()?.findings;
        let index = self.settings.iter().find_map(|row| match row.kind {
            crate::CardKind::Advice { index, .. } if row.detail.id == card_id => Some(index),
            _ => None,
        })?;
        let finding = findings.get(index)?;
        finding.review.as_ref()?;
        let action = finding.action.as_ref()?;
        let target = if matches!(
            finding.rule_id.as_str(),
            steam_wrappers::PLACEMENT | steam_wrappers::OVERLAY
        ) {
            let edit = steam_wrappers::Edit::from_capture(report, &finding.rule_id)?;
            if action.operation != Operation::Set || action.target != edit.target() {
                return None;
            }
            Target::SteamWrapper(edit)
        } else {
            Target::Fields(fields_for(report, action)?)
        };
        Some(Recheck {
            key: self.installation.key.clone(),
            original_attempt: self.token,
            target,
        })
    }
}

fn fields_for(report: &AutomaticReport, action: &Action) -> Option<Vec<Field>> {
    let (names, expected) = match (&action.operation, &action.value) {
        (Operation::Set, Some(Value::Boolean(false))) if action.target == "FrameGeneration" => {
            (vec![action.target.clone()], Some("Off".into()))
        }
        (Operation::Set, Some(Value::Boolean(false))) if action.target == "AllowDLSSGSwapchain" => {
            (vec![action.target.clone()], Some("Off".into()))
        }
        (Operation::Set, Some(Value::Integer(2)))
            if action.target == "DLSS_MultiFrameGeneration" =>
        {
            (vec![action.target.clone()], Some("2×".into()))
        }
        (Operation::Set, Some(Value::Boolean(true)))
            if matches!(action.target.as_str(), "gamemoderun" | "game-performance") =>
        {
            (vec![action.target.clone()], Some(action.target.clone()))
        }
        (Operation::Set, Some(Value::Boolean(true))) if action.target == "launcher.gamemode" => {
            (vec![action.target.clone()], Some("enabled".into()))
        }
        (Operation::Set, Some(value)) => (
            vec![action.target.clone()],
            Some(cards::advice_literal(value)?),
        ),
        (Operation::RemoveDeclaration, Some(Value::Tokens(keys))) => (keys.clone(), None),
        (Operation::RemoveDeclaration, None) => (vec![action.target.clone()], None),
        _ => return None,
    };
    if names.is_empty() || !names.iter().all(|n| supported(n)) {
        return None;
    }
    let fields = names
        .into_iter()
        .map(|name| {
            // Only lock `original_source` when the setting already had a saved value;
            // newly added variables legitimately move from the unset scope label to
            // a concrete declaration origin (e.g. Steam launch options or GOverlay).
            let original_source = read(report, &name, expected.is_none())
                .filter(|r| r.value.is_some())
                .map(|r| r.source);
            let goverlay_scope = original_source
                .filter(|s| *s == collection::pacing::Origin::GoverlayConfig.label())
                .and_then(|_| report.launch.goverlay_profiles.first().map(|p| p.scope));
            Field {
                name,
                expected: expected.clone(),
                original_source,
                goverlay_scope,
            }
        })
        .collect();
    Some(fields)
}

fn supported(name: &str) -> bool {
    proton_config::Key::from_name(name).is_some()
        || graphics_config::Key::from_name(name).is_some()
        || matches!(
            name,
            "gamemoderun"
                | "game-performance"
                | "launcher.gamemode"
                | "DXVK_CONFIG"
                | "VKD3D_SWAPCHAIN_PRESENT_MODE"
                | "DXVK_FRAME_RATE"
                | "WINEFSYNC"
                | "WINEESYNC"
                | "VKD3D_LOW_LATENCY_OFFSET"
                | "DXVK_ENABLE_NVAPI"
                | "DISABLE_DXVK_NVAPI_VKREFLEX"
                | "cs2.r_low_latency"
                | "FrameGeneration"
                | "DLSS_MultiFrameGeneration"
                | "AllowDLSSGSwapchain"
                | "goverlay.GOVERLAY_OPTISCALER"
        )
}

impl Recheck {
    pub(super) fn verify(&self, view: Option<&ReportView>) -> (RecheckStatus, String) {
        let view = view.filter(|v| {
            v.token.0 > self.original_attempt.0 && v.installation.key == self.key && v.finalizable()
        });
        let fields = match &self.target {
            Target::SteamWrapper(edit) => return verify_wrapper(*edit, view),
            Target::Fields(fields) => fields,
        };
        let mut status = RecheckStatus::Confirmed;
        let lines = fields.iter()
            .map(|field| {
                let reading = view.and_then(|v| {
                    let report = &v._captured;
                    if field.original_source == Some(FGMOD) && !report.launch.chain.wrappers.contains(&Wrapper::GoverlayFgmod) {
                        return None;
                    }
                    if field.goverlay_scope.is_some()
                        && report.launch.goverlay_profiles.first().map(|p| p.scope) != field.goverlay_scope
                    {
                        return None;
                    }
                    read(report, &field.name, field.expected.is_none())
                });
                let Some(current) = reading else {
                    status = RecheckStatus::Unverified;
                    let reason = match view {
                        None => "A completed assessment for this change is unavailable.",
                        Some(v) if v._captured.evidence.coverage.iter().any(|g| g.source == "goverlay.fgmod.dynamic_exports_omitted") =>
                            "The GOverlay script has assignments whose values or names could not be read.",
                        Some(_) if field.original_source == Some(FGMOD) =>
                            "The original GOverlay script’s export block could not be verified.",
                        Some(_) if field.goverlay_scope.is_some() =>
                            "The original GOverlay profile and its selected value could not be verified.",
                        Some(_) => "The selected settings could not be read with known source order.",
                    };
                    return format!("{} · {reason}", field.name);
                };
                let exact_source = field.original_source.is_none_or(|s| {
                    s == current.source
                        || matches!(
                            (s, current.source),
                            ("Heroic global config", "Heroic game config")
                                | ("Heroic global settings", "Heroic game settings")
                                | ("Lutris system config", "Lutris game config")
                                | ("Lutris runner config", "Lutris game config")
                                | ("Lutris system settings", "Lutris game settings")
                                | ("Lutris runner settings", "Lutris game settings")
                                | ("GSA global profile", "GSA per-game profile")
                                | (
                                    _,
                                    "GSA global profile"
                                        | "GSA per-game profile"
                                        | "GSA launch profile"
                                        | "Steam launch options and your GSA launch profile"
                                        | "Steam launch options, GOverlay, and your GSA launch profile",
                                )
                        )
                });
                let value_matches = current.value == field.expected
                    || (field.name == "gamemoderun"
                        && field.expected.as_deref() == Some("gamemoderun")
                        && current.value.as_deref() == Some("gamemode=1"))
                    || (field.name == "DXVK_CONFIG"
                        && field.expected.as_deref().zip(current.value.as_deref()).is_some_and(
                            |(expected, actual)| {
                                let actual_parts: Vec<&str> = actual
                                    .split(';')
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                expected
                                    .split(';')
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .all(|req| actual_parts.contains(&req))
                            },
                        ));
                let matches = !current.disabled && value_matches;
                let result = match (&current.value, &field.expected) {
                    (Some(value), _) if current.disabled => format!(
                        "{}={value} is still saved in {} with its settings disabled.",
                        field.name, current.source
                    ),
                    (Some(value), Some(wanted)) if !value_matches => format!(
                        "{} supplies {}={value}. Expected {}={wanted}.",
                        current.source, field.name, field.name
                    ),
                    (Some(_), None) if field.name == "launcher.gamemode" => {
                        format!("{} still has GameMode enabled.", current.source)
                    }
                    (Some(_), Some(_)) if field.name == "launcher.gamemode" => {
                        format!("GameMode enabled · {}", current.source)
                    }
                    (None, Some(_)) if field.name == "launcher.gamemode" => {
                        format!("GameMode is off in {}. Expected enabled.", current.source)
                    }
                    (None, None) if field.name == "launcher.gamemode" => {
                        format!("GameMode is off in {}.", current.source)
                    }
                    (Some(value), None)
                        if matches!(field.name.as_str(), "gamemoderun" | "game-performance") =>
                    {
                        format!("{} still contains {value}.", current.source)
                    }
                    (Some(value), None) => {
                        format!("{} still contains {}={value}.", current.source, field.name)
                    }
                    (Some(value), _)
                        if matches!(field.name.as_str(), "gamemoderun" | "game-performance") =>
                    {
                        format!("{value} · {}", current.source)
                    }
                    (Some(value), _) => format!("{}={} · {}", field.name, value, current.source),
                    (None, Some(wanted)) => format!(
                        "{} is unset in {}. Expected {}={wanted}.",
                        field.name, current.source, field.name
                    ),
                    (None, None) => format!("{} is absent from {}.", field.name, current.source),
                };
                if !matches {
                    status = status.max(RecheckStatus::Different);
                }
                if matches && !exact_source && current.value.is_some() {
                    status = status.max(RecheckStatus::Unverified);
                    return format!("{result}. The value matches in a different source.");
                }
                result
            })
            .collect::<Vec<_>>();
        (status, lines.join("\n"))
    }
}

fn verify_wrapper(
    edit: steam_wrappers::Edit,
    view: Option<&ReportView>,
) -> (RecheckStatus, String) {
    use RecheckStatus::*;
    let Some(r) = view.map(|v| &v._captured).filter(|r| {
        environment::selected_steam_sources_read(r)
            && (r.launch.chain.steam_wrapper_argument.is_none()
                || (r.launch.chain.wrappers.is_empty() && r.launch.chain.gamescope.is_empty()))
    }) else {
        return (
            Unverified,
            "A fresh assessment with readable Steam launch options is needed.".into(),
        );
    };
    match edit {
        steam_wrappers::Edit::Place(argument) => {
            let wrapper = argument.wrapper();
            let name = collection::wrappers::name(wrapper);
            if r.launch.chain.wrappers.contains(&wrapper) {
                (
                    Confirmed,
                    format!("Steam now places {name} before the game command."),
                )
            } else if let Some(saved) = r.launch.chain.steam_wrapper_argument {
                (
                    Different,
                    format!(
                        "Steam still saves {}. Expected {}.",
                        saved.saved_line(),
                        argument.corrected_line()
                    ),
                )
            } else {
                (
                    Different,
                    format!("The selected Steam command does not request {name} before the game."),
                )
            }
        }
        steam_wrappers::Edit::Overlay { .. } => {
            let (status, message) = match steam_wrappers::overlay_choices(r) {
                Some((false, true)) => (
                    Confirmed,
                    "Steam requests Gamescope’s --mangoapp overlay and the separate mangohud wrapper is absent.",
                ),
                Some((true, _)) => (
                    Different,
                    "Steam still requests the standalone mangohud wrapper alongside Gamescope.",
                ),
                Some((false, false)) => (Different, "Gamescope is saved without --mangoapp."),
                None if !r.launch.chain.wrappers.contains(&Wrapper::Gamescope) => (
                    Different,
                    "The selected Steam command does not request Gamescope.",
                ),
                None => (
                    Unverified,
                    "The selected Gamescope invocation and its overlay options could not be verified.",
                ),
            };
            (status, message.into())
        }
    }
}

fn read(r: &AutomaticReport, name: &str, removal: bool) -> Option<Reading> {
    let observed = |value: String, source| {
        Some(Reading {
            value: Some(value),
            source,
            disabled: false,
        })
    };
    if name == "cs2.r_low_latency" {
        if r.assessment.advice_context.as_ref()?.steam_app_id != Some(730) || !r.native_scope() {
            return None;
        }
        let SettingValue::Integer(n) = r
            .configuration
            .game_declarations
            .get("cs2.saved.setting.r_low_latency")?
        else {
            return None;
        };
        return observed(n.to_string(), "CS2 advanced video settings");
    }
    if matches!(name, "FrameGeneration" | "DLSS_MultiFrameGeneration") {
        let saved = collection::cyberpunk::saved(r)?;
        return observed(saved.value_for(name)?.into(), "Cyberpunk graphics settings");
    }
    if name == "AllowDLSSGSwapchain" {
        if r.assessment.advice_context.as_ref()?.steam_app_id != Some(2_406_770) || r.native_scope()
        {
            return None;
        }
        let SettingValue::Boolean(enabled) = r
            .configuration
            .game_declarations
            .get("bodycam.saved.allow_dlssg_swapchain")?
        else {
            return None;
        };
        return observed(
            if *enabled { "On" } else { "Off" }.into(),
            "Bodycam Engine.ini",
        );
    }
    if r.launch.chain.wrappers.contains(&Wrapper::GoverlayFgmod) {
        return removal.then(|| legacy_declaration(r, name)).flatten();
    }
    let scope = match r.integration.launcher {
        Launcher::Steam if environment::selected_steam_sources_read(r) => {
            if r.launch.chain.wrappers.contains(&Wrapper::GsaRun)
                && r.launch.chain.wrappers.contains(&Wrapper::Goverlay)
            {
                "Steam launch options, GOverlay, and your GSA launch profile"
            } else if r.launch.chain.wrappers.contains(&Wrapper::GsaRun) {
                "Steam launch options and your GSA launch profile"
            } else if r.launch.chain.wrappers.contains(&Wrapper::Goverlay) {
                "Steam launch options and the selected GOverlay profile"
            } else {
                "the selected Steam launch settings"
            }
        }
        Launcher::Lutris
            if collection::launcher_config::saved_order_known(r)
                && collection::launcher_config::indexed_lutris_profile(r) =>
        {
            "the selected Lutris settings"
        }
        Launcher::Heroic if collection::launcher_config::saved_order_known(r) => {
            "the selected Heroic settings"
        }
        Launcher::Faugus if collection::launcher_config::saved_order_known(r) => {
            "the selected Faugus settings"
        }
        Launcher::Bottles if collection::launcher_config::saved_order_known(r) => {
            "the selected Bottles configuration"
        }
        Launcher::Itch if r.launch.chain.wrappers.contains(&Wrapper::GsaRun) => {
            "your GSA launch profile"
        }
        _ => return None,
    };
    let absent = || {
        Some(Reading {
            value: None,
            source: scope,
            disabled: false,
        })
    };
    let wrapper_source = if r.launch.chain.wrappers.contains(&Wrapper::GsaRun) {
        "GSA launch profile"
    } else {
        match r.integration.launcher {
            Launcher::Steam => "Steam launch options",
            Launcher::Lutris => "Lutris prefix command",
            Launcher::Heroic => "Heroic wrapper options",
            Launcher::Faugus => "Faugus launch arguments",
            Launcher::Bottles => "Bottles bottle preferences",
            Launcher::Itch | Launcher::Manual => "launch options",
        }
    };
    if name == "launcher.gamemode" {
        let profile = r.launch.launcher_configuration.as_ref()?;
        let ctrl = profile
            .controls
            .iter()
            .rev()
            .find(|c| c.key == collection::launcher_config::LauncherControl::GameMode);
        return match ctrl {
            Some(c) => match c.value {
                Some(true) => observed("enabled".into(), c.source.label()),
                Some(false) => absent(),
                None => None,
            },
            None => absent(),
        };
    }
    if name == "game-performance" {
        if r.launch.chain.wrappers.contains(&Wrapper::GamePerformance) {
            return observed("game-performance".into(), wrapper_source);
        }
        if environment::goverlay_game_performance_enabled(r) {
            return observed("game-performance".into(), "GOverlay selected config");
        }
        return absent();
    }
    if name == "gamemoderun" {
        if r.launch.chain.wrappers.contains(&Wrapper::Gamemode) {
            return observed("gamemoderun".into(), wrapper_source);
        }
        if collection::controllers::gamemode::per_game_switch_on(r) {
            return observed("gamemode=1".into(), "GOverlay selected config");
        }
        if r.launch
            .goverlay_profiles
            .iter()
            .any(|p| p.selected.gamemode == Some(environment::GoverlayGamemode::OtherValue))
        {
            return None;
        }
        return absent();
    }
    if name == "DXVK_CONFIG" {
        let tokens = collection::pacing::active_dxvk_env_tokens(&r.configuration.pacing)?;
        if tokens.is_empty() {
            return absent();
        }
        return observed(tokens.join(";"), scope);
    }
    if matches!(name, "DXVK_FRAME_RATE" | "WINEFSYNC" | "WINEESYNC") {
        let env = &r.assessment.advice_context.as_ref()?.environment;
        if let Some(decl) = env.get(name) {
            return observed(cards::advice_literal(&decl.value)?, scope);
        }
        return absent();
    }
    if matches!(name, "DXVK_ENABLE_NVAPI" | "DISABLE_DXVK_NVAPI_VKREFLEX") {
        if let Some(decl) = r.configuration.nvapi.declarations.get(name) {
            let source = collection::pacing::Origin::parse(&decl.source)
                .map_or(scope, collection::pacing::Origin::label);
            let value = match decl.value {
                collection::NvapiValue::Integer(n) => n.to_string(),
                collection::NvapiValue::Nonempty => r
                    .assessment
                    .advice_context
                    .as_ref()
                    .and_then(|c| c.environment.get(name))
                    .and_then(|d| cards::advice_literal(&d.value))
                    .unwrap_or_else(|| "set".into()),
                collection::NvapiValue::Empty => String::new(),
                collection::NvapiValue::Unknown => return None,
            };
            return observed(value, source);
        }
        if let Some(decl) = r
            .assessment
            .advice_context
            .as_ref()
            .and_then(|c| c.environment.get(name))
        {
            let source = collection::pacing::Origin::parse(&decl.source)
                .map_or(scope, collection::pacing::Origin::label);
            return observed(cards::advice_literal(&decl.value)?, source);
        }
        return absent();
    }
    if name == "VKD3D_LOW_LATENCY_OFFSET" {
        let key = EnvironmentKey::LowLatencyOffset;
        if environment::unset_in_selected_sources(r, key) {
            return absent();
        }
        let declarations = environment::declarations(r, key);
        if declarations.is_empty() && collection::launcher_config::saved_order_known(r) {
            return absent();
        }
        let (source, SettingValue::Integer(n)) = declarations.last()? else {
            return None;
        };
        return observed(n.to_string(), source.label());
    }
    if name == "goverlay.GOVERLAY_OPTISCALER" {
        if r.configuration.tools.get("goverlay.GOVERLAY_OPTISCALER")
            == Some(&SettingValue::Boolean(true))
        {
            return observed("1".into(), "GOverlay profile");
        }
        if r.evidence
            .coverage
            .iter()
            .any(|g| g.source.starts_with("goverlay."))
        {
            return None;
        }
        return absent();
    }
    if let Some(key) = graphics_config::Key::from_name(name) {
        if r.configuration.graphics.iter().any(|d| d.issue.is_some()) {
            return None;
        }
        if let Some(s) = graphics_config::settings(r)
            .into_iter()
            .find(|s| s.key == key)
        {
            if !s.resolved && !s.disabled {
                return None;
            }
            return Some(Reading {
                value: Some(s.value?),
                source: s.origin?.label(),
                disabled: s.disabled,
            });
        }
        return absent();
    }
    let key = proton_config::Key::from_name(name)?;
    if r.configuration.proton.iter().any(|d| d.issue.is_some()) {
        return None;
    }
    if let Some(s) = proton_config::settings(r)
        .into_iter()
        .find(|s| s.key == key)
    {
        if !s.resolved && !s.disabled {
            return None;
        }
        return Some(Reading {
            value: Some(s.value?),
            source: s.origin?.label(),
            disabled: s.disabled,
        });
    }
    // Absence must agree with the other projections of the same launch settings.
    if r.assessment
        .advice_context
        .as_ref()?
        .environment
        .contains_key(name)
    {
        return None;
    }
    absent()
}

// Legacy fgmod exports are evidence of saved lines. A removal can be checked
// without inferring which branch executes or declaring an effective value.
fn legacy_declaration(r: &AutomaticReport, name: &str) -> Option<Reading> {
    if !collection::fgmod::public_key(name)
        || !environment::selected_steam_files_read(r)
        || r.launch.chain.status != collection::ChainStatus::Supported
        || r.launch.facts.diagnostics.iter().any(|d| {
            matches!(
                d,
                gsa_core::model::Diagnostic::InputTooLarge
                    | gsa_core::model::Diagnostic::UnsupportedLaunchSyntax
            )
        })
        || r.launch
            .chain
            .wrappers
            .iter()
            .filter(|w| **w == Wrapper::GoverlayFgmod)
            .count()
            != 1
        || !r.evidence.observations.iter().any(|o| {
            o.source == "goverlay.fgmod.script"
                && o.method == collection::Method::Configuration
                && o.sha256.is_some()
        })
        || r.evidence
            .coverage
            .iter()
            .any(|g| g.source == "goverlay.fgmod.script")
    {
        return None;
    }
    if let Some(value) = r
        .configuration
        .tools
        .get(&format!("goverlay.fgmod.export.{name}"))
    {
        return Some(Reading {
            value: Some(environment::scalar(value)?),
            source: FGMOD,
            disabled: false,
        });
    }
    if let Some(d) = r.assessment.advice_context.as_ref()?.environment.get(name) {
        let source = match d.source.as_str() {
            "steam.launch_options" => "Steam launch options",
            "goverlay.selected_config" => "GOverlay selected config",
            _ => return None,
        };
        return Some(Reading {
            value: Some(cards::advice_literal(&d.value)?),
            source,
            disabled: false,
        });
    }
    if r.evidence
        .coverage
        .iter()
        .any(|g| g.source == "goverlay.fgmod.dynamic_exports_omitted")
        || r.configuration
            .proton
            .iter()
            .any(|d| d.issue.is_some() || d.key.name() == name)
    {
        return None;
    }
    Some(Reading {
        value: None,
        source: "the selected launch settings and the GOverlay script’s export block",
        disabled: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        advice,
        collection::{Method, Observation, pacing::Selection},
        model::FactKind,
        workspace::*,
    };

    fn view(mut r: AutomaticReport, token: u64) -> ReportView {
        r.assessment.advice = Some(advice::assess(&r, false).unwrap());
        ReportView::project(r, AttemptToken(token)).unwrap()
    }

    #[test]
    fn steam_wrapper_edits_show_the_saved_value_and_recheck_the_actual_command() {
        use gsa_advice::test_fixtures::steam_wrapper_report as capture;
        for (saved, current, suggested, corrected, rule) in [
            (
                "gamemoderun",
                "gamemoderun",
                "gamemoderun %command%",
                "gamemoderun %command%",
                steam_wrappers::PLACEMENT,
            ),
            (
                "%command% mangohud",
                "%command% mangohud",
                "mangohud %command%",
                "mangohud %command% -novid",
                steam_wrappers::PLACEMENT,
            ),
            (
                "gamescope",
                "gamescope",
                "gamescope -- %command%",
                "gamescope -- %command%",
                steam_wrappers::PLACEMENT,
            ),
            (
                "%command% gamescope --",
                "%command% gamescope --",
                "gamescope -- %command%",
                "gamescope -f -- %command%",
                steam_wrappers::PLACEMENT,
            ),
            (
                "mangohud gamescope -f -- %command% -novid",
                "mangohud wrapper",
                "--mangoapp",
                "gamescope -f --mangoapp -- %command% -novid",
                steam_wrappers::OVERLAY,
            ),
            (
                "gamescope --mangoapp -- mangohud --dlsym %command%",
                "mangohud wrapper + --mangoapp",
                "--mangoapp",
                "gamescope --mangoapp -- %command%",
                steam_wrappers::OVERLAY,
            ),
        ] {
            let original = capture(saved);
            let advice = original.assessment.advice.as_ref().unwrap();
            let index = advice
                .findings
                .iter()
                .position(|f| f.rule_id == rule)
                .expect(saved);
            let finding = &advice.findings[index];
            assert_eq!(finding.status, advice::Status::Conditional);
            assert!(finding.action.as_ref().unwrap().rollback.is_some());
            if rule == steam_wrappers::PLACEMENT {
                assert!(
                    original.launch.chain.wrappers.is_empty()
                        && original.launch.wrapper_files.is_empty()
                );
                assert!(advice::text(advice).contains(suggested));
            }
            let original = view(original, 10);
            let id = format!("{}:10:advice:{index}", original.installation.key);
            let row = original
                .settings
                .iter()
                .find(|row| row.detail.id == id)
                .unwrap();
            assert_eq!(row.priority, FindingPriority::Medium);
            assert_eq!(
                row.reviewed_values(row.reviewed_change().unwrap()),
                (current.into(), suggested.into())
            );
            let check = original.recheck_for(&id).unwrap();
            assert_eq!(check.verify(Some(&original)).0, RecheckStatus::Unverified);
            assert_eq!(
                check.verify(Some(&view(capture(saved), 11))).0,
                RecheckStatus::Different
            );
            assert_eq!(
                check.verify(Some(&view(capture("-novid"), 12))).0,
                RecheckStatus::Different
            );
            let fresh = capture(corrected);
            assert!(
                !fresh
                    .assessment
                    .advice
                    .as_ref()
                    .unwrap()
                    .findings
                    .iter()
                    .any(|f| f.rule_id == rule)
            );
            let (status, message) = check.verify(Some(&view(fresh.clone(), 13)));
            assert_eq!(status, RecheckStatus::Confirmed, "{corrected}: {message}");
            let mut unread = fresh;
            unread
                .evidence
                .observations
                .retain(|o| o.source != "steam.launch_options");
            assert_eq!(
                check.verify(Some(&view(unread, 14))).0,
                RecheckStatus::Unverified
            );
        }
    }

    #[test]
    fn steam_wrapper_rules_exclude_unrelated_arguments_unresolved_sources_and_old_captures() {
        use steam_wrappers::{OVERLAY, PLACEMENT};
        let no_edits = |r: &AutomaticReport| {
            assert!(
                !advice::assess(r, true)
                    .unwrap()
                    .findings
                    .iter()
                    .any(|f| matches!(f.rule_id.as_str(), PLACEMENT | OVERLAY))
            );
        };
        for saved in [
            "",
            "-novid",
            "%command% -novid mangohud",
            "gamemoderun -novid",
            "'mangohud'",
            "MANGOHUD=1",
            "/private/example/mangohud",
            "gamescope -- gamescope -- mangohud %command%",
            "mangohud mangohud gamescope -- %command%",
            "mangohud gamescope --mangoapp -- %command% %command%",
            "mangohud; gamescope",
            "gamescope --mangoapp -- %command%",
        ] {
            let r = gsa_advice::test_fixtures::steam_wrapper_report(saved);
            no_edits(&r);
            assert!(
                !serde_json::to_string(&r)
                    .unwrap()
                    .contains("/private/example")
            );
        }
        for saved in ["mangohud", "gamescope -- mangohud %command%"] {
            let base = gsa_advice::test_fixtures::steam_wrapper_report(saved);
            let mut old: serde_json::Value = serde_json::to_value(&base).unwrap();
            old["launch"]["chain"]
                .as_object_mut()
                .unwrap()
                .remove("steam_wrapper_argument");
            old["launch"]["chain"]
                .as_object_mut()
                .unwrap()
                .remove("gamescope");
            no_edits(&serde_json::from_value(old).unwrap());
            let mut r = base.clone();
            r.integration.launcher = Launcher::Lutris;
            no_edits(&r);
            let mut r = base.clone();
            r.guard.state = gsa_collect::guard::GuardState::Aborted;
            no_edits(&r);
            let mut r = base;
            r.evidence.coverage.push(collection::Gap {
                area: collection::Area::Launcher,
                source: "steam.account_selection".into(),
                issue: collection::CollectionIssue::Ambiguous,
            });
            no_edits(&r);
        }
    }

    fn target(view: &ReportView, name: &str) -> String {
        view.settings
            .iter()
            .find(|row| {
                row.control.as_ref().is_some_and(|c| c.name == name)
                    && row.reviewed_change().is_some()
            })
            .unwrap()
            .detail
            .id
            .clone()
    }

    #[test]
    fn recheck_reads_the_winning_steam_or_goverlay_value_and_rejects_stale_or_unread_inputs() {
        let key = "PROTON_VKD3D_LOWLATENCY";
        let mut r = gsa_advice::test_fixtures::space_marine_with_frame_generation();
        for source in ["steam.launch_options", "goverlay.selected_config"] {
            r.evidence.observations.push(Observation {
                source: source.into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some("c".repeat(64)),
            });
        }
        proton_config::record(
            &mut r.configuration.proton,
            key,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let original = view(r.clone(), 10);
        let id = target(&original, key);
        let check = original
            .recheck_for(&id)
            .expect("reviewed Space Marine 2 card");
        assert_eq!(check.verify(Some(&original)).0, RecheckStatus::Unverified);
        assert!(!original.can_recheck("another-game:10:advice:0"));
        r.configuration.proton.clear();
        proton_config::record(
            &mut r.configuration.proton,
            key,
            "0",
            "steam.launch_options",
            Selection::Configured,
        );
        let (status, detail) = check.verify(Some(&view(r.clone(), 11)));
        assert_eq!(status, RecheckStatus::Confirmed);
        assert!(detail.contains("PROTON_VKD3D_LOWLATENCY=0") && detail.contains("Steam"));
        r.launch.chain.wrappers.push(Wrapper::Goverlay);
        r.launch.goverlay_profiles = gsa_advice::test_fixtures::graphics_config_example()
            .launch
            .goverlay_profiles;
        proton_config::record(
            &mut r.configuration.proton,
            key,
            "1",
            "goverlay.selected_config",
            Selection::Configured,
        );
        let (status, detail) = check.verify(Some(&view(r.clone(), 12)));
        assert_eq!(status, RecheckStatus::Different);
        assert!(
            detail.contains("GOverlay") && detail.contains("PROTON_VKD3D_LOWLATENCY=1"),
            "{detail}"
        );
        r.evidence
            .observations
            .retain(|o| o.source != "goverlay.selected_config");
        assert_eq!(
            check.verify(Some(&view(r.clone(), 13))).0,
            RecheckStatus::Unverified
        );
        r.guard.state = gsa_collect::guard::GuardState::Aborted;
        assert_eq!(
            check.verify(Some(&view(r, 14))).0,
            RecheckStatus::Unverified
        );
    }

    #[test]
    fn native_cs2_rechecks_static_fgmod_exports_with_partial_script_coverage() {
        let mut r = gsa_advice::test_fixtures::defaults_clean();
        let name = "PROTON_ENABLE_WAYLAND";
        r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(730);
        r.runner.execution.as_mut().unwrap().platform = collection::LaunchPlatform::NativeLinux;
        r.launch.chain.wrappers = vec![Wrapper::GoverlayFgmod, Wrapper::DlssSwapper];
        r.launch
            .facts
            .diagnostics
            .insert(gsa_core::model::Diagnostic::WrapperEffectsUnverified);
        r.evidence.observations.push(Observation {
            source: "goverlay.fgmod.script".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("f".repeat(64)),
        });
        let export = format!("goverlay.fgmod.export.{name}");
        r.configuration
            .tools
            .insert(export.clone(), SettingValue::Integer(1));
        r.evidence.coverage.push(collection::Gap {
            area: collection::Area::Tools,
            source: "goverlay.fgmod.dynamic_exports_omitted".into(),
            issue: collection::CollectionIssue::NotCollected,
        });
        let original = view(r.clone(), 30);
        let row = original
            .settings
            .iter()
            .find(|s| s.title == "Native game · Proton declarations")
            .unwrap();
        let target = original.recheck_for(&row.detail.id).unwrap();
        let (status, message) = target.verify(Some(&view(r.clone(), 31)));
        assert_eq!(status, RecheckStatus::Different);
        assert!(
            message.contains("GOverlay fgmod script")
                && message.contains("PROTON_ENABLE_WAYLAND=1")
        );
        r.configuration.tools.remove(&export);
        assert_eq!(
            target.verify(Some(&view(r.clone(), 32))).0,
            RecheckStatus::Unverified
        );
        r.evidence
            .coverage
            .retain(|g| g.source != "goverlay.fgmod.dynamic_exports_omitted");
        assert_eq!(
            target.verify(Some(&view(r.clone(), 33))).0,
            RecheckStatus::Confirmed
        );
        r.launch.chain.wrappers.clear();
        assert_eq!(
            target.verify(Some(&view(r, 34))).0,
            RecheckStatus::Unverified
        );
    }

    #[test]
    fn session_recheck_dispatches_a_fresh_assessment_and_never_uses_the_previous_result_on_failure()
    {
        let mut r = gsa_advice::test_fixtures::defaults_clean();
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_LOG",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let mut session = WorkspaceSession::default();
        session.intent(SessionIntent::Refresh).unwrap();
        let initial = view(r.clone(), 2);
        let key = initial.installation.key.clone();
        let card = target(&initial, "PROTON_LOG");
        let discovery = DiscoveryView {
            installations: vec![initial.installation.clone()],
            gaps: vec![],
            integrations: vec![],
            excluded_support_tools: 0,
            withheld_installations: 0,
        };
        session.apply(JobEvent::Discovered {
            token: AttemptToken(1),
            result: Ok(discovery),
        });
        session.intent(SessionIntent::Activate(key.clone()));
        session.intent(SessionIntent::Assess).unwrap();
        session.apply(JobEvent::Finished {
            token: initial.token,
            key: key.clone(),
            result: Ok(Box::new(initial)),
        });
        let intent = |token| SessionIntent::Recheck {
            token: AttemptToken(token),
            card: card.clone(),
        };
        assert!(session.intent(intent(1)).is_none());
        assert!(matches!(
            session.intent(intent(2)),
            Some(JobRequest::Assess {
                token: AttemptToken(3),
                log: None,
                ..
            })
        ));
        assert!(session.intent(intent(2)).is_none());
        assert!(session.fail_active(ServiceError::Failed));
        assert_eq!(
            session
                .installation(&key)
                .unwrap()
                .recheck_result()
                .unwrap()
                .0,
            RecheckStatus::Unverified
        );
        session.intent(SessionIntent::Retry).unwrap();
        r.configuration.proton.clear();
        session.apply(JobEvent::Finished {
            token: AttemptToken(4),
            key: key.clone(),
            result: Ok(Box::new(view(r, 4))),
        });
        let (status, detail) = session
            .installation(&key)
            .unwrap()
            .recheck_result()
            .unwrap();
        assert_eq!(status, RecheckStatus::Confirmed);
        assert!(detail.contains("PROTON_LOG is absent"));
        assert_eq!(session.report(&key).unwrap().token, AttemptToken(4));
        session.intent(SessionIntent::Assess).unwrap();
        assert!(
            session
                .installation(&key)
                .unwrap()
                .recheck_result()
                .is_none()
        );
    }

    #[test]
    fn recheck_confirms_newly_added_env_var_and_gamemoderun_wrapper() {
        // 1. Newly added Proton env var (started unset) must confirm as Confirmed, not Unverified.
        let mut before = gsa_advice::test_fixtures::defaults_clean();
        before.configuration.proton.clear();
        let set_ntsync = Action {
            operation: Operation::Set,
            target: "PROTON_USE_NTSYNC".into(),
            value: Some(Value::Integer(1)),
            instruction: "Add PROTON_USE_NTSYNC=1".into(),
            conditions: Vec::new(),
            rollback: None,
        };
        let fields = fields_for(&before, &set_ntsync).expect("unset env var is recheckable");
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].original_source, None);
        let recheck = Recheck {
            key: before.game.key.clone(),
            original_attempt: AttemptToken(1),
            target: Target::Fields(fields),
        };
        let mut after = before.clone();
        proton_config::record(
            &mut after.configuration.proton,
            "PROTON_USE_NTSYNC",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let (status, detail) = recheck.verify(Some(&view(after, 2)));
        assert_eq!(status, RecheckStatus::Confirmed, "detail: {detail}");
        assert!(detail.contains("PROTON_USE_NTSYNC=1"));

        // 2. Setting gamemoderun via cpu.power_wrapper (Boolean(true)) confirms when wrapper is added.
        let set_gm = Action {
            operation: Operation::Set,
            target: "gamemoderun".into(),
            value: Some(Value::Boolean(true)),
            instruction: "Add gamemoderun".into(),
            conditions: Vec::new(),
            rollback: None,
        };
        let gm_fields = fields_for(&before, &set_gm).expect("gamemoderun Set is recheckable");
        let gm_recheck = Recheck {
            key: before.game.key.clone(),
            original_attempt: AttemptToken(1),
            target: Target::Fields(gm_fields),
        };
        let mut after_gm = before;
        after_gm.launch.chain.wrappers.push(Wrapper::Gamemode);
        let (gm_status, gm_detail) = gm_recheck.verify(Some(&view(after_gm, 2)));
        assert_eq!(gm_status, RecheckStatus::Confirmed, "detail: {gm_detail}");
        assert!(gm_detail.contains("gamemoderun"));
    }

    #[test]
    fn recheck_confirms_launcher_gamemode_toggle_and_heroic_global_to_game_override() {
        use collection::launcher_config::{
            ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl, SavedControl,
        };
        let mut heroic = gsa_advice::test_fixtures::defaults_clean();
        heroic.integration.launcher = Launcher::Heroic;
        heroic.integration.id = "heroic-native".into();
        heroic.game.instance = "heroic-native".into();
        heroic.game.key = "heroic-native-0123456789ab".into();
        heroic
            .assessment
            .advice_context
            .as_mut()
            .unwrap()
            .steam_app_id = None;
        heroic.configuration.proton.clear();
        heroic.launch.launcher_configuration = Some(LauncherConfiguration {
            wine: None,
            complete: true,
            launch_unresolved: false,
            environment_order: EnvironmentOrder::HeroicGlobalList,
            controls: vec![SavedControl {
                key: LauncherControl::GameMode,
                value: Some(false),
                source: ControlSource::HeroicGlobal,
            }],
        });

        let set_gm = Action {
            operation: Operation::Set,
            target: "launcher.gamemode".into(),
            value: Some(Value::Boolean(true)),
            instruction: "Enable GameMode".into(),
            conditions: Vec::new(),
            rollback: None,
        };
        let gm_fields = fields_for(&heroic, &set_gm).expect("launcher.gamemode Set is recheckable");
        let gm_recheck = Recheck {
            key: heroic.game.key.clone(),
            original_attempt: AttemptToken(1),
            target: Target::Fields(gm_fields),
        };
        let mut heroic_after = heroic.clone();
        heroic_after
            .launch
            .launcher_configuration
            .as_mut()
            .unwrap()
            .controls
            .push(SavedControl {
                key: LauncherControl::GameMode,
                value: Some(true),
                source: ControlSource::HeroicGame,
            });
        let (status, detail) = gm_recheck.verify(Some(&view(heroic_after, 2)));
        assert_eq!(status, RecheckStatus::Confirmed, "detail: {detail}");
        assert!(detail.contains("GameMode enabled"));

        // Global -> Game override in Heroic must confirm cleanly rather than returning Unverified.
        proton_config::record(
            &mut heroic.configuration.proton,
            "PROTON_USE_NTSYNC",
            "0",
            "heroic.global",
            Selection::Configured,
        );
        let set_ntsync = Action {
            operation: Operation::Set,
            target: "PROTON_USE_NTSYNC".into(),
            value: Some(Value::Integer(1)),
            instruction: "Add PROTON_USE_NTSYNC=1".into(),
            conditions: Vec::new(),
            rollback: None,
        };
        let ntsync_fields = fields_for(&heroic, &set_ntsync).expect("Heroic env recheckable");
        let ntsync_recheck = Recheck {
            key: heroic.game.key.clone(),
            original_attempt: AttemptToken(1),
            target: Target::Fields(ntsync_fields),
        };
        let mut heroic_override = heroic;
        heroic_override.configuration.proton.clear();
        proton_config::record(
            &mut heroic_override.configuration.proton,
            "PROTON_USE_NTSYNC",
            "1",
            "heroic.game",
            Selection::Configured,
        );
        let (ov_status, ov_detail) = ntsync_recheck.verify(Some(&view(heroic_override, 2)));
        assert_eq!(ov_status, RecheckStatus::Confirmed, "detail: {ov_detail}");
    }

    #[test]
    fn recheck_confirms_nvapi_capability_removals() {
        use collection::{Binary, NvapiDeclaration, NvapiValue};
        use gsa_collect::inspection::FileReport;

        for (key, val) in [
            ("DXVK_ENABLE_NVAPI", NvapiValue::Integer(0)),
            ("DISABLE_DXVK_NVAPI_VKREFLEX", NvapiValue::Nonempty),
        ] {
            let mut before = gsa_advice::test_fixtures::defaults_clean();
            before.configuration.proton.clear();
            before.system.gpus = vec![collection::Gpu {
                vendor: gsa_core::model::GpuVendor::Nvidia,
                pci_device: "2c02".into(),
                name: None,
                driver: Some("nvidia".into()),
                driver_version: None,
            }];
            before.inspection.binaries.push(Binary {
                area: collection::Area::Game,
                role: "dlss_component".into(),
                result: FileReport {
                    slot: 1,
                    identity: None,
                    sha256: None,
                    evidence: None,
                    issue: None,
                },
            });
            before.configuration.nvapi.declarations.insert(
                key.into(),
                NvapiDeclaration {
                    value: val,
                    source: "steam.launch_options".into(),
                    kind: FactKind::Configured,
                    sources: vec!["N002".into()],
                },
            );

            let original = view(before.clone(), 10);
            let card_id = original
                .settings
                .iter()
                .find(|row| {
                    row.title == "NVAPI and NVIDIA Reflex support"
                        && row.reviewed_change().is_some()
                })
                .unwrap_or_else(|| panic!("expected actionable advice card for {key}"))
                .detail
                .id
                .clone();
            let check = original
                .recheck_for(&card_id)
                .unwrap_or_else(|| panic!("{key} should be recheckable"));

            let (still_set, _) = check.verify(Some(&view(before.clone(), 11)));
            assert_eq!(still_set, RecheckStatus::Different, "{key}");

            let mut after = before;
            after.configuration.nvapi.declarations.remove(key);
            let (removed, detail) = check.verify(Some(&view(after, 12)));
            assert_eq!(removed, RecheckStatus::Confirmed, "{key}: {detail}");
        }
    }

    #[test]
    fn recheck_confirms_bodycam_allow_dlssg_swapchain_disabled() {
        let mut before = gsa_advice::test_fixtures::defaults_clean();
        before
            .assessment
            .advice_context
            .as_mut()
            .unwrap()
            .steam_app_id = Some(2_406_770);
        before.configuration.game_declarations.insert(
            "bodycam.saved.allow_dlssg_swapchain".into(),
            SettingValue::Boolean(true),
        );
        let original = view(before.clone(), 20);
        let card_id = original
            .settings
            .iter()
            .find(|row| row.title.contains("Frame Generation") && row.reviewed_change().is_some())
            .expect("expected Bodycam AllowDLSSGSwapchain card")
            .detail
            .id
            .clone();
        let check = original
            .recheck_for(&card_id)
            .expect("AllowDLSSGSwapchain should be recheckable");

        let (still_on, _) = check.verify(Some(&view(before.clone(), 21)));
        assert_eq!(still_on, RecheckStatus::Different);

        let mut after = before;
        after.configuration.game_declarations.insert(
            "bodycam.saved.allow_dlssg_swapchain".into(),
            SettingValue::Boolean(false),
        );
        let (off, detail) = check.verify(Some(&view(after, 22)));
        assert_eq!(off, RecheckStatus::Confirmed, "detail: {detail}");
    }
}
