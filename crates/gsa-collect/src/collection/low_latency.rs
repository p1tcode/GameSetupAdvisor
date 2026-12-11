//! Setup verification from existing capture evidence; never runtime or tuning advice.
use super::{
    AutomaticReport, LaunchPlatform,
    capabilities::{catalog_sources, runner_artifacts},
    environment, runner,
};
use gsa_core::model::*;

pub struct Setup {
    pub summary: &'static str,
    pub facts: Vec<String>,
    /// Explicit enabled selector, matching entry script and all referenced DLLs.
    pub verified_alternate_request: bool,
    pub matched_alternate_bundle: bool,
    pub wined3d_blocker: Option<EnvironmentKey>,
}

pub fn setup(report: &AutomaticReport, key: EnvironmentKey) -> Option<Setup> {
    if !environment::resolved(report)
        || !report
            .runner
            .execution
            .as_ref()
            .is_some_and(|e| e.platform == LaunchPlatform::Windows)
    {
        return None;
    }
    let fact = report.launch.facts.environment.get(&key)?;
    if fact.kind != FactKind::Configured || !report.launch.setting_sources.contains_key(&key) {
        return None;
    }
    let value = fact.value.as_ref()?;
    if !matches!(
        (key, value),
        (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(_))
            | (EnvironmentKey::LowLatencyOffset, SettingValue::Integer(_))
    ) {
        return None;
    }
    let artifacts_list = runner_artifacts().ok()?;
    let sources_list = catalog_sources().ok()?;
    let script = runner::entry_reference(report, artifacts_list);
    let bundle = runner::bundled_reference(artifacts_list, &report.inspection.binaries).filter(
        |reference| {
            report
                .launch
                .facts
                .bundled_low_latency
                .as_ref()
                .is_some_and(|identity| {
                    identity.family == ComponentFamily::Vkd3dLowLatency
                        && identity.origin == Origin::BinaryInspection
                        && identity.revision.as_ref() == Some(&reference.component_revision)
                })
        },
    );
    let linked = script
        .zip(bundle)
        .is_some_and(|(script, bundle)| script.component_revision == bundle.component_revision);
    let selector = super::renderer::wined3d(report);
    let reviewed_renderer =
        script.is_some_and(|r| r.runner_revision.as_str() == super::renderer::RUNNER_REVISION);
    let blocker = if reviewed_renderer {
        match selector {
            super::renderer::Wined3d::Requested(key) => Some(key),
            _ => None,
        }
    } else {
        None
    };
    let summary = if value == &SettingValue::Boolean(true)
        && key == EnvironmentKey::Vkd3dLowLatency
        && blocker.is_some()
    {
        "WineD3D request skips VKD3D selection"
    } else if reviewed_renderer && selector == super::renderer::Wined3d::Unresolved {
        "Renderer override not understood · selection unverified"
    } else {
        match (key, value, script.is_some(), linked, bundle.is_some()) {
            (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true), true, true, _) => {
                "Request recognized · matching component installed"
            }
            (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true), true, false, _) => {
                "Request recognized · component files not verified"
            }
            (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(false), true, _, _) => {
                "Override recognized · alternate component not requested"
            }
            (EnvironmentKey::LowLatencyOffset, _, _, _, true) => {
                "Documented range: 0–500 µs · default: 100 µs"
            }
            _ => "Support in this runner is not verified",
        }
    };
    let mut facts = vec![format!(
        "Setup check: {summary}. This verifies saved configuration and installed files, not whether low-latency pacing runs or improves this game."
    )];
    if let Some(blocker) = blocker {
        facts.push(format!("Renderer selection: {} requests WineD3D. In the exact reviewed entry script, that branch empties the VKD3D file list before the alternate-component loop. PROTON_VKD3D_LOWLATENCY=1 can still be saved and its DLLs installed, but this request does not select them through that loop. Later DLL overrides and actual loading remain unverified.", environment::name(blocker)));
    }
    if let Some(script) = script {
        facts.push(format!("Runner entry script: exact size/SHA-256 match recorded for {}. This script reads PROTON_VKD3D_LOWLATENCY: 1 requests the alternate D3D12 bundle; 0 removes that request. Other script modules, inherited values and later wrappers can still affect launch behavior.", script.runner_revision.as_str()));
    } else {
        facts.push("Runner entry script: no matching source identity and hash evidence. A version label alone cannot verify how this runner interprets the option.".into());
    }
    if let Some(bundle) = bundle {
        facts.push(format!("Installed low-latency bundle: all four reference DLLs match full SHA-256, size and architecture for {}. This identifies the included files, not loaded files. The runner can replace current prefix copies at launch; a standard prefix copy alone does not prove this request failed.", bundle.component_revision.as_str()));
        if key == EnvironmentKey::LowLatencyOffset {
            facts.push("The pinned fork documents an offset of 0–500 microseconds and a default of 100. This is a documented range, not a recommended optimum or a verified effective value. Only canonical decimal spellings are interpreted by GSA; other numeric syntax stays unresolved.".into());
        }
    } else {
        facts.push("Installed low-latency bundle: a complete matching set was not verified. Missing, unreadable or custom files are not interchangeable conclusions; this does not establish a broken installation.".into());
    }
    facts.push("Game applicability remains separate: Direct3D 12, game-side Reflex or waitable swapchain integration, device support and frame-generation compatibility are not established by this setup check.".into());
    for source in sources_list
        .iter()
        .filter(|source| matches!(source.id.as_str(), "S002" | "S003"))
    {
        facts.push(format!(
            "{} · {}\nRevision: {}",
            source.id, source.url, source.revision
        ));
    }
    Some(Setup {
        summary,
        facts,
        verified_alternate_request: key == EnvironmentKey::Vkd3dLowLatency
            && value == &SettingValue::Boolean(true)
            && linked
            && blocker.is_none()
            && selector != super::renderer::Wined3d::Unresolved,
        matched_alternate_bundle: linked,
        wined3d_blocker: blocker,
    })
}
