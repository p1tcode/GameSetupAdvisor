//! Saved renderer selection in the reviewed entry script, never loaded DLL identity.
use super::{AutomaticReport, environment};
use gsa_core::model::{CompatFlag, EnvironmentKey, FactKind, SettingValue};

pub const RUNNER_REVISION: &str = "26827b131c93a1ef9e29f27e0260f1051fccbff5";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wined3d {
    Requested(EnvironmentKey),
    OverrideOff,
    NotCollected,
    Unresolved,
}

pub fn wined3d(report: &AutomaticReport) -> Wined3d {
    if !environment::resolved(report) {
        return Wined3d::Unresolved;
    }
    // The explicit environment variable is checked after compatibility flags;
    // an explicit 0 discards wined3d and bypasses the legacy variable fallback.
    for key in [EnvironmentKey::UseWined3d, EnvironmentKey::CompatConfig] {
        let Some(fact) = report.launch.facts.environment.get(&key) else {
            continue;
        };
        if fact.kind != FactKind::Configured || !report.launch.setting_sources.contains_key(&key) {
            return Wined3d::Unresolved;
        }
        return match (key, fact.value.as_ref()) {
            (EnvironmentKey::UseWined3d, Some(SettingValue::Boolean(true))) => {
                Wined3d::Requested(key)
            }
            (EnvironmentKey::UseWined3d, Some(SettingValue::Boolean(false))) => {
                Wined3d::OverrideOff
            }
            (EnvironmentKey::CompatConfig, Some(SettingValue::CompatFlags(flags)))
                if flags.contains(&CompatFlag::Wined3d) =>
            {
                Wined3d::Requested(key)
            }
            (EnvironmentKey::CompatConfig, Some(SettingValue::CompatFlags(_))) => {
                Wined3d::NotCollected
            }
            _ => Wined3d::Unresolved,
        };
    }
    Wined3d::NotCollected
}

/// A positively resolved saved standard-bundle request with every reference DLL.
#[doc(hidden)]
pub fn verified_standard_vkd3d_request(report: &AutomaticReport) -> bool {
    if !matches!(
        wined3d(report),
        Wined3d::OverrideOff | Wined3d::NotCollected
    ) || !report
        .runner
        .execution
        .as_ref()
        .is_some_and(|e| e.platform == super::LaunchPlatform::Windows)
        || !report
            .launch
            .facts
            .environment
            .get(&EnvironmentKey::Vkd3dLowLatency)
            .is_some_and(|f| {
                f.kind == FactKind::Configured && f.value == Some(SettingValue::Boolean(false))
            })
        || !report
            .launch
            .setting_sources
            .contains_key(&EnvironmentKey::Vkd3dLowLatency)
    {
        return false;
    }
    standard_vkd3d_files_match(report)
}

#[doc(hidden)]
pub fn standard_vkd3d_files_match(report: &AutomaticReport) -> bool {
    use super::graphics::{Component, artifacts};
    let Ok(artifacts_list) = super::capabilities::runner_artifacts() else {
        return false;
    };
    let Some(script) = super::runner::entry_reference(report, artifacts_list)
        .filter(|r| r.runner_revision.as_str() == RUNNER_REVISION)
    else {
        return false;
    };
    let revision = artifacts::identify(report, Component::Vkd3dProton).complete_revision;
    script.components.iter().any(|group| {
        group.component == Component::Vkd3dProton && revision.as_ref() == Some(&group.revision)
    })
}
