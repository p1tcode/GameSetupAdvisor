use super::*;
use crate::collection::{AutomaticReport, LaunchPlatform};

pub struct Setting {
    pub key: Key,
    pub value: Option<String>,
    pub origin: Option<Origin>,
    pub resolved: bool,
    pub disabled: bool,
    pub repeated: bool,
    pub different: bool,
    pub recognized: bool,
    pub request: Option<bool>,
    pub note: &'static str,
    pub facts: Vec<String>,
}

pub fn settings(report: &AutomaticReport) -> Vec<Setting> {
    let script = report
        .runner
        .execution
        .as_ref()
        .filter(|e| e.platform == LaunchPlatform::Windows)
        .and_then(|_| crate::collection::proton_defaults_source(report));
    let mut settings: Vec<_> = Key::ALL
        .iter()
        .filter_map(|key| setting(report, *key, script))
        .collect();
    if script == Some("K003") {
        // These aliases are processed in a fixed order in the reviewed script,
        // independent of their ordering in the launch-option environment.
        for (earlier, later) in [
            (Key::EnableWayland, Key::UseWayland),
            (Key::PreferSdl, Key::UseSdl),
        ] {
            let Some(override_setting) = settings.iter().find(|s| s.key == later && !s.disabled)
            else {
                continue;
            };
            let known = override_setting.resolved && override_setting.request.is_some();
            let override_value = override_setting.value.clone();
            if let Some(first) = settings
                .iter_mut()
                .find(|s| s.key == earlier && s.resolved && !s.disabled)
            {
                first.note = if known {
                    match later {
                        Key::UseWayland => "PROTON_USE_WAYLAND takes precedence",
                        _ => "PROTON_USE_SDL takes precedence",
                    }
                } else {
                    "Later alias unresolved · final request unverified"
                };
                first.facts.push(format!("Alias order: {} is checked after {} in the exact reviewed script. Its collected value is {}. Environment assignment order does not change that alias order.", later.name(), earlier.name(), override_value.as_deref().unwrap_or("unresolved")));
                // The first assignment remains displayed, but is not the final
                // request and must not become an independent tuning candidate.
                first.request = None;
            }
        }
    }
    settings
}

fn setting(report: &AutomaticReport, key: Key, script: Option<&str>) -> Option<Setting> {
    let entries: Vec<_> = report
        .configuration
        .proton
        .iter()
        .filter(|d| d.key == key)
        .collect();
    let active: Vec<_> = entries
        .iter()
        .copied()
        .filter(|d| !matches!(d.selection, Selection::Disabled | Selection::Bypassed))
        .collect();
    let shown = active.last().copied().or_else(|| entries.last().copied())?;
    let value = shown
        .value
        .as_deref()
        .and_then(|v| super::literal_for(key, v))
        .map(str::to_owned);
    let disabled = active.is_empty();
    let resolved = super::super::launcher_config::saved_order_known(report)
        && !disabled
        && active.iter().all(|d| {
            d.origin.is_some()
                && d.issue.is_none()
                && d.selection == Selection::Configured
                && d.value
                    .as_deref()
                    .and_then(|v| super::literal_for(key, v))
                    .is_some()
        });
    let repeated = active.len() > 1;
    let different = repeated && active.iter().any(|d| d.value != shown.value);
    let reviewed_default = script.filter(|_| {
        report
            .assessment
            .advice_context
            .as_ref()
            .is_some_and(|c| c.proton_options_checked)
            && match key {
                Key::Log => matches!(value.as_deref(), Some("0" | "1")),
                Key::UseWined3d | Key::NoFsync => true,
                _ => false,
            }
    });
    let recognized = resolved
        && super::super::environment::resolved(report)
        && (reviewed_default.is_some() || (script == Some("K003") && key.reviewed_switch()));
    let request = recognized.then(|| value.as_deref().is_some_and(|v| !v.is_empty() && v != "0"));
    let note = if entries.iter().any(|d| d.issue.is_some()) {
        "Collection limit · no precedence established"
    } else if value.is_none() {
        "Value outside the supported parser subset"
    } else if disabled {
        "Saved value · GOverlay Tweaks is off"
    } else if !resolved {
        "Saved value · launch selection unverified"
    } else if recognized
        && value
            .as_deref()
            .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "false" | "off" | "no"))
    {
        "Text value still enables this runner request"
    } else if different {
        "Different saved values · last assignment shown"
    } else if repeated {
        "Repeated assignment · same saved value"
    } else if recognized {
        if request == Some(true) {
            "Request recognized by this runner"
        } else {
            "Explicitly clears this runner request"
        }
    } else {
        "Saved configuration · runner support unverified"
    };
    let mut facts = vec![
        format!(
            "Option: {}\nSaved value: {}",
            key.name(),
            value
                .as_deref()
                .map(|v| if v.is_empty() { "Empty assignment" } else { v })
                .unwrap_or("Unrecognized value (withheld)")
        ),
        note.into(),
    ];
    for entry in &entries {
        facts.push(format!(
            "{}: {}={} · {}{}",
            entry.origin.map_or("Source unverified", Origin::label),
            key.name(),
            entry
                .value
                .as_deref()
                .and_then(|v| super::literal_for(key, v))
                .unwrap_or("unrecognized value (withheld)"),
            entry.selection.label(),
            if entry.issue.is_some() {
                " · collection incomplete"
            } else {
                ""
            }
        ));
    }
    if recognized {
        if key == Key::Log {
            facts.push("The matched entry script reads PROTON_LOG=1 as a request to write a session log. Numeric 0 clears the request.".into());
        } else {
            facts.push(format!("The entry script matches the reviewed SHA-256. This literal {} the {} request through check_environment. This does not establish that the feature is active or appropriate for the game.", if request == Some(true) { "adds" } else { "clears" }, key.name()));
        }
        if value
            .as_deref()
            .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "false" | "off" | "no"))
        {
            facts.push("Value spelling: this runner does not read false, off or no as a disabled switch. Numeric 0 clears this request; numeric 1 requests it. Choose according to your intended setting. This is an interpretation of the saved request, not a recommendation to enable or disable the feature.".into());
        }
    } else {
        facts.push("No interpretation for this installed runner has been established by this check. A saved value or version label alone does not prove support, lack of support, or runtime use.".into());
    }
    if repeated {
        facts.push("Each declaration is retained above. Last-assignment precedence is established only for a fully collected supported launch chain; this is one variable, not multiple active features.".into());
    }
    if let Some(id) = reviewed_default {
        facts.push(format!("Reviewed runner entry script: {id}."));
    }
    if script.is_none() || script == Some("K003") {
        facts.push(reference().into());
    }
    if let Some(profile) = &report.launch.launcher_configuration {
        facts.extend(profile.facts());
    }
    Some(Setting {
        key,
        value,
        origin: shown.origin,
        resolved,
        disabled,
        repeated,
        different,
        recognized,
        request,
        note,
        facts,
    })
}
