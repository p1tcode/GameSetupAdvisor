//! Typed launcher declarations, with ordered overrides and no runtime inference.
use super::*;

impl Origin {
    #[doc(hidden)]
    pub fn parse(source: &str) -> Option<Self> {
        Some(match source {
            "steam.launch_options" | "steam.shortcuts_launch_options" => Self::SteamLaunchOptions,
            "goverlay.selected_config" => Self::GoverlayConfig,
            "gsa.global" => Self::GsaGlobal,
            "gsa.game" => Self::GsaGame,
            "faugus.environment" => Self::FaugusEnvironment,
            "faugus.launch_arguments" => Self::FaugusArguments,
            "faugus.global_settings" => Self::FaugusGlobalSettings,
            "faugus.game_settings" => Self::FaugusGameSettings,
            "lutris.game" => Self::LutrisGame,
            "lutris.system" => Self::LutrisSystem,
            "lutris.runner" => Self::LutrisRunner,
            "heroic.game" => Self::HeroicGame,
            "heroic.global" => Self::HeroicGlobal,
            "bottles.environment" => Self::BottlesEnvironment,
            "bottles.bottle" => Self::BottlesBottle,
            _ => return None,
        })
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::SteamLaunchOptions => "steam.launch_options",
            Self::GoverlayConfig => "goverlay.selected_config",
            Self::GsaGlobal => "gsa.global",
            Self::GsaGame => "gsa.game",
            Self::FaugusEnvironment => "faugus.environment",
            Self::FaugusArguments => "faugus.launch_arguments",
            Self::FaugusGlobalSettings => "faugus.global_settings",
            Self::FaugusGameSettings => "faugus.game_settings",
            Self::LutrisGame => "lutris.game",
            Self::LutrisSystem => "lutris.system",
            Self::LutrisRunner => "lutris.runner",
            Self::HeroicGame => "heroic.game",
            Self::HeroicGlobal => "heroic.global",
            Self::BottlesEnvironment => "bottles.environment",
            Self::BottlesBottle => "bottles.bottle",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::SteamLaunchOptions => "Steam launch options",
            Self::GoverlayConfig => "GOverlay selected config",
            Self::GsaGlobal => "GSA global profile",
            Self::GsaGame => "GSA per-game profile",
            Self::FaugusEnvironment => "Faugus global environment",
            Self::FaugusArguments => "Faugus launch arguments",
            Self::FaugusGlobalSettings => "Faugus global switches",
            Self::FaugusGameSettings => "Faugus game switches",
            Self::LutrisGame => "Lutris game config",
            Self::LutrisSystem => "Lutris system config",
            Self::LutrisRunner => "Lutris runner config",
            Self::HeroicGame => "Heroic game config",
            Self::HeroicGlobal => "Heroic global config",
            Self::BottlesEnvironment => "Bottles environment variables",
            Self::BottlesBottle => "Bottles bottle settings",
        }
    }
}

#[doc(hidden)]
pub fn record(layers: &mut Vec<Layer>, key: &str, raw: &str, origin: &str, selection: Selection) {
    let (source, option) = match key {
        "VKD3D_FRAME_RATE" => (Source::Vkd3dFpsEnvironment, OptionKey::Vkd3dFpsEnvironment),
        "DXVK_FRAME_RATE" => (Source::DxvkFpsEnvironment, OptionKey::DxvkFpsEnvironment),
        _ => return,
    };
    if layers
        .iter()
        .any(|l| l.issue == Some(CollectionIssue::Limit))
    {
        return;
    }
    if layers.len() >= 128 {
        // Do not expose a plausible winner from a truncated declaration sequence.
        for layer in layers {
            layer.issue = Some(CollectionIssue::Limit);
        }
        return;
    }
    // A conservative numeric subset: preserve signed legacy values without
    // assigning modern DXVK config semantics to them. Never retain raw strings.
    let rate = (raw.len() <= 32
        && !raw.is_empty()
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'.')))
    .then(|| raw.parse::<f64>().ok())
    .flatten()
    .filter(|n| n.is_finite() && n.abs() <= 65536.0);
    layers.push(Layer {
        source,
        origin: Origin::parse(origin),
        preset: None,
        selection,
        declarations: vec![Declaration {
            option,
            value: rate.map_or(Value::Unknown, |n| Value::Rates(vec![n])),
            section: 0,
            scope: Scope::Global,
        }],
        issue: None,
    });
}

fn rate(value: &Value) -> Option<f64> {
    match value {
        Value::Rates(r) if r.len() == 1 && r[0].is_finite() && r[0].abs() <= 65536.0 => Some(r[0]),
        _ => None,
    }
}

pub(super) fn setting(option: OptionKey, layers: &[Layer]) -> Setting {
    let entries: Vec<_> = layers
        .iter()
        .flat_map(|l| {
            l.declarations
                .iter()
                .filter(move |d| d.option == option)
                .map(move |d| (l, d))
        })
        .collect();
    let active: Vec<_> = entries
        .iter()
        .copied()
        .filter(|(l, _)| !matches!(l.selection, Selection::Disabled | Selection::Bypassed))
        .collect();
    let selected = active.last().copied();
    let shown = selected.or_else(|| entries.last().copied());
    let number = shown.and_then(|(_, d)| rate(&d.value));
    let legacy = option == OptionKey::DxvkFpsEnvironment;
    let supported = number.is_some_and(|n| legacy || n >= 0.0);
    let unresolved = active.iter().any(|(l, d)| {
        l.issue.is_some()
            || l.origin.is_none()
            || l.selection != Selection::Configured
            || d.scope != Scope::Global
    });
    let uncertain = unresolved || !supported;
    let disabled = selected.is_none();
    let repeated = active.len() > 1;
    let different = active
        .iter()
        .any(|(_, d)| shown.is_some_and(|(_, s)| d.value != s.value));
    let note = if unresolved {
        "Saved value · launch selection unverified"
    } else if !supported {
        "Value not supported by this check"
    } else if disabled {
        "Saved only · GOverlay Tweaks is off"
    } else if legacy {
        "Legacy option · removed in upstream DXVK 3.0"
    } else if different {
        "Different saved values · last assignment shown"
    } else if repeated {
        "Repeated assignment · same saved value"
    } else if number == Some(0.0) {
        "Disables this limiter only"
    } else {
        "Configured cap · graphics path unverified"
    };
    let current = if let Some((_, decl)) = shown.filter(|_| supported) {
        let display = option.display(&decl.value);
        format!(
            "{display}{}",
            if unresolved {
                " · selection unverified"
            } else if disabled {
                " · saved only"
            } else {
                ""
            }
        )
    } else {
        "Unsupported value".into()
    };
    let mut facts = vec![
        format!("Option: {}", option.key()),
        format!("Configured: {current}"),
        note.into(),
    ];
    for (layer, declaration) in &entries {
        let literal =
            rate(&declaration.value).map_or_else(|| "unsupported value".into(), |n| n.to_string());
        facts.push(format!(
            "{}: {}={literal} · {}{}",
            layer
                .origin
                .map_or("launcher source unverified", Origin::id),
            option.key(),
            layer.selection.label(),
            layer
                .issue
                .map_or_else(String::new, |i| format!(" · {i:?}"))
        ));
    }
    if repeated {
        facts.push(if different {
            "Different assignments were found. In a fully collected literal launch chain, the last assignment to this variable replaces earlier assignments; this is one requested limiter, not evidence of competing active limiters."
        } else {
            "The same variable is assigned more than once with the same value. This alone does not establish multiple active limiters."
        }.into());
    }
    facts.push(if legacy {
        "Upstream DXVK 3.0 removed DXVK_FRAME_RATE. Older releases and forks may differ. The selected DXVK build and renderer are not established, so this saved value is excluded from target-FPS comparisons. No removal or replacement is recommended from this declaration alone."
    } else {
        "The referenced VKD3D-Proton build documents positive values as an FPS cap and zero as disabling this limiter. The game's renderer, installed implementation and runtime use are not established. Other limiters can still cap FPS. Negative values have no documented meaning in this check."
    }.into());
    facts.push("Only bounded literal assignments from collected launcher sources are shown. Inherited environment, native graphics paths, wrapper side effects and runtime changes are not inferred.".into());
    if let Some((layer, _)) = shown {
        facts.push(layer.source.reference().into());
    }
    Setting {
        option,
        current,
        uncertain,
        resolved: (!uncertain && !disabled)
            .then(|| selected.map(|(_, d)| d.value.clone()))
            .flatten(),
        literal: number.map(|n| n.to_string()),
        origin: shown.and_then(|(l, _)| l.origin),
        note: Some(note),
        facts,
    }
}
