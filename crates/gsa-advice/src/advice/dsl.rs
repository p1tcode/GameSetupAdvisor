//! Typed declarative Rule DSL evaluated against normalized `FactView` facts.
use super::{catalog::Rule, facts::FactView};
use gsa_collect::collection::{graphics_config::Key as GKey, proton_config::Key as PKey};
use gsa_core::{
    advice_model::{Action, Finding, Operation, Status, Value},
    model::GpuVendor,
};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[doc(hidden)]
pub enum Predicate {
    All {
        conditions: Vec<Predicate>,
    },
    Any {
        conditions: Vec<Predicate>,
    },
    Not {
        condition: Box<Predicate>,
    },
    NativeScope {
        expected: bool,
    },
    WindowsPlatform {
        expected: bool,
    },
    HasAntiCheat {
        expected: bool,
    },
    HasGpuVendor {
        vendor: GpuVendor,
    },
    HybridGpu {
        expected: bool,
    },
    VmMaxMapCountBelow {
        threshold: u64,
    },
    SplitLockMitigateEquals {
        expected: u32,
    },
    RlimitNofileHardBelow {
        threshold: u64,
    },
    WindowsFilesystemPresent,
    VulkanIcdZeroOrLlvmpipe,
    #[serde(rename = "missing_32bit_vulkan_icd")]
    Missing32BitVulkanIcd,
    HybridPrimeMisconfigured,
    SchedExtConflict,
    ConflictingFpsCaps,
    MissingRequestedWrapper,
    MissingSteamRuntime,
    LocalProtonfixOverlap,
    NvapiMisconfigured,
    OutdatedProtonBelow {
        major: u32,
    },
    StalePrefixVersion,
    ObsoleteRadvPerftest,
    CanEditEnv,
    EnvIsSet {
        key: String,
    },
    EnvEquals {
        key: String,
        value: String,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[doc(hidden)]
pub struct RuleBranch {
    pub when: Predicate,
    pub operation: Operation,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub basis: Option<String>,
    pub instruction: String,
    #[serde(default)]
    pub conditions: Vec<String>,
    #[serde(default)]
    pub rollback: Option<String>,
}

impl Predicate {
    pub(crate) fn eval(&self, facts: &FactView<'_>) -> bool {
        match self {
            Self::All { conditions } => conditions.iter().all(|c| c.eval(facts)),
            Self::Any { conditions } => conditions.iter().any(|c| c.eval(facts)),
            Self::Not { condition } => !condition.eval(facts),
            Self::NativeScope { expected } => facts.is_native_scope == *expected,
            Self::WindowsPlatform { expected } => facts.is_windows() == *expected,
            Self::HasAntiCheat { expected } => facts.has_anti_cheat == *expected,
            Self::HasGpuVendor { vendor } => match vendor {
                GpuVendor::Nvidia => facts.has_nvidia,
                GpuVendor::Amd => facts.has_amd,
                GpuVendor::Intel => facts.has_intel,
                GpuVendor::Other => false,
            },
            Self::HybridGpu { expected } => facts.is_hybrid_gpu == *expected,
            Self::VmMaxMapCountBelow { threshold } => facts
                .report
                .system
                .telemetry
                .as_ref()
                .and_then(|t| t.vm_max_map_count)
                .is_some_and(|v| v < *threshold),
            Self::SplitLockMitigateEquals { expected } => {
                let Some(telemetry) = facts.report.system.telemetry.as_ref() else {
                    return false;
                };
                if telemetry.split_lock_mitigate != Some(*expected) {
                    return false;
                }
                match telemetry.cpu_has_split_or_bus_lock_detect {
                    Some(has_detect) => has_detect,
                    None => !matches!(
                        telemetry.cpu_topology.as_ref().and_then(|c| c.vendor),
                        Some(
                            gsa_collect::collection::system::CpuVendor::Amd
                                | gsa_collect::collection::system::CpuVendor::Arm
                        )
                    ),
                }
            }
            Self::RlimitNofileHardBelow { threshold } => {
                // NTSync (Linux 6.14+) and FSync (Linux 5.16+, unless PROTON_NO_FSYNC=1) do not
                // rely on ESync eventfd descriptors; neither does an explicit PROTON_NO_ESYNC=1.
                let ntsync_available = facts
                    .report
                    .system
                    .host_capabilities
                    .as_ref()
                    .is_some_and(|c| c.ntsync_device);
                let no_fsync = facts
                    .env_value("PROTON_NO_FSYNC")
                    .is_some_and(|v| !v.is_empty() && v != "0");
                let no_esync = facts
                    .env_value("PROTON_NO_ESYNC")
                    .is_some_and(|v| !v.is_empty() && v != "0");
                let kernel_supports_fsync = facts
                    .report
                    .system
                    .kernel
                    .as_deref()
                    .and_then(|k| {
                        let mut parts = k.split(['.', '-', ' ']);
                        let major = parts.next()?.parse::<u32>().ok()?;
                        let minor = parts.next()?.parse::<u32>().ok()?;
                        Some((major, minor) >= (5, 16))
                    })
                    .unwrap_or(false);
                let fsync_active = kernel_supports_fsync && !no_fsync;
                !ntsync_available
                    && !fsync_active
                    && !no_esync
                    && facts
                        .report
                        .system
                        .telemetry
                        .as_ref()
                        .and_then(|t| t.rlimit_nofile.as_ref())
                        .and_then(|r| r.hard)
                        .is_some_and(|v| v < *threshold)
            }
            Self::WindowsFilesystemPresent => facts.windows_filesystem_issue().is_some(),
            Self::VulkanIcdZeroOrLlvmpipe => {
                let zero_icds = facts
                    .report
                    .system
                    .telemetry
                    .as_ref()
                    .and_then(|t| t.vulkan_icd_count)
                    == Some(0)
                    && !facts.has_hardware_vulkan;
                zero_icds || facts.has_llvmpipe_only
            }
            Self::Missing32BitVulkanIcd => {
                let wow64 = facts
                    .env_value("PROTON_USE_WOW64")
                    .is_some_and(|v| v == "1");
                let uses_wined3d = facts
                    .env_value("PROTON_USE_WINED3D")
                    .is_some_and(|v| !v.is_empty() && v != "0")
                    || facts
                        .env_value("PROTON_USE_WINED3D11")
                        .is_some_and(|v| !v.is_empty() && v != "0");
                let telemetry = facts.report.system.telemetry.as_ref();
                let missing_32bit = match telemetry.and_then(|t| t.vulkan_icd_has_32bit) {
                    Some(has_32) => !has_32,
                    None => {
                        // Legacy snapshots without vulkan_icd_has_32bit: avoid false-positiving
                        // NVIDIA-only single-manifest hosts (single multi-arch nvidia_icd.json).
                        let single_icd = telemetry.and_then(|t| t.vulkan_icd_count) == Some(1);
                        let nvidia_only =
                            facts.has_nvidia_proprietary && !facts.has_amd && !facts.has_intel;
                        single_icd && !nvidia_only
                    }
                };
                facts.is_windows()
                    && !facts.is_flatpak
                    && !uses_wined3d
                    && facts.has_32bit_exe
                    && !facts.has_64bit_exe
                    && !wow64
                    && !facts.report.system.vulkan_devices.is_empty()
                    && missing_32bit
            }
            Self::HybridPrimeMisconfigured => facts.hybrid_prime_issue().is_some(),
            Self::SchedExtConflict => {
                facts
                    .report
                    .system
                    .host_capabilities
                    .as_ref()
                    .is_some_and(|c| c.sched_ext_active)
                    && (facts.has_gamemode || facts.ananicy_observed)
            }
            Self::ConflictingFpsCaps => facts.fps_caps_summary.is_some(),
            Self::MissingRequestedWrapper => !facts.missing_wrappers.is_empty(),
            Self::MissingSteamRuntime => {
                facts.report.integration.launcher == gsa_collect::collection::Launcher::Steam
                    && facts
                        .report
                        .runner
                        .execution
                        .as_ref()
                        .and_then(|e| e.steam_runtime.as_ref())
                        .is_some_and(|rt| !rt.installation_found)
            }
            Self::LocalProtonfixOverlap => !facts.local_protonfix_overlaps.is_empty(),
            Self::NvapiMisconfigured => facts.nvapi_issue().is_some(),
            Self::OutdatedProtonBelow { major } => facts.runner_major.is_some_and(|m| m < *major),
            Self::StalePrefixVersion => match (facts.runner_major, facts.prefix_major) {
                // Flag prefix downgrades (prefix > runner) or large forward jumps (>= 2 majors),
                // suppressing normal 1-major forward migrations (runner == prefix + 1).
                (Some(r), Some(p)) => p > r || r.saturating_sub(p) >= 2,
                _ => false,
            },
            Self::ObsoleteRadvPerftest => {
                !facts.obsolete_radv_perftest_tokens.is_empty()
                    && (facts.radv_present || facts.has_amd)
            }
            Self::CanEditEnv => facts.can_add_or_edit_env(),
            Self::EnvIsSet { key } => facts.env_value(key).is_some(),
            Self::EnvEquals { key, value } => facts
                .env_value(key)
                .is_some_and(|v| v.eq_ignore_ascii_case(value)),
        }
    }
}

fn render_template(raw: &str, rule: &Rule, facts: &FactView<'_>, dynamic_target: &str) -> String {
    let location = facts.edit_location().unwrap_or("your launcher settings");
    let details = dynamic_details(rule.id.as_str(), facts);
    let actual = dynamic_actual(rule.id.as_str(), facts);
    // Single-pass placeholder substitution so placeholders inside dynamic values
    // (e.g. a target or path containing `{actual}`) are never recursively expanded.
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open..];
        let replacement = if let Some(tail) = after_open.strip_prefix("{location}") {
            rest = tail;
            Some(location)
        } else if let Some(tail) = after_open.strip_prefix("{target}") {
            rest = tail;
            Some(dynamic_target)
        } else if let Some(tail) = after_open.strip_prefix("{details}") {
            rest = tail;
            Some(details.as_str())
        } else if let Some(tail) = after_open.strip_prefix("{actual}") {
            rest = tail;
            Some(actual.as_str())
        } else {
            None
        };
        if let Some(val) = replacement {
            out.push_str(val);
        } else {
            out.push('{');
            rest = &after_open[1..];
        }
    }
    out.push_str(rest);
    out
}

fn dynamic_actual(rule_id: &str, facts: &FactView<'_>) -> String {
    match rule_id {
        "cpu.vm_max_map_count" | "system.vm_max_map_count" => facts
            .report
            .system
            .telemetry
            .as_ref()
            .and_then(|t| t.vm_max_map_count)
            .map(|v| v.to_string())
            .unwrap_or_else(|| "low".into()),
        "cpu.split_lock_mitigate" | "system.split_lock_mitigate" => facts
            .report
            .system
            .telemetry
            .as_ref()
            .and_then(|t| t.split_lock_mitigate)
            .map(|v| v.to_string())
            .unwrap_or_else(|| "1".into()),
        "cpu.rlimit_nofile" | "system.rlimit_nofile" => facts
            .report
            .system
            .telemetry
            .as_ref()
            .and_then(|t| t.rlimit_nofile.as_ref())
            .and_then(|r| r.hard)
            .map(|v| v.to_string())
            .unwrap_or_else(|| "low".into()),
        "cpu.windows_filesystem" | "system.windows_filesystem" => facts
            .windows_filesystem_issue()
            .map(|(where_on, fs)| format!("{where_on} uses {}", fs_label(fs)))
            .unwrap_or_default(),
        "proton.outdated_runner" => facts
            .runner_major
            .map(|m| format!("Proton {m}.x"))
            .unwrap_or_else(|| "older Proton".into()),
        "proton.stale_prefix_version" => match (facts.prefix_major, facts.runner_major) {
            (Some(p), Some(r)) if p > r => {
                format!("prefix Proton {p}.x downgraded to runner Proton {r}.x")
            }
            (Some(p), Some(r)) => format!(
                "prefix Proton {p}.x vs runner Proton {r}.x ({}-major jump)",
                r.saturating_sub(p)
            ),
            _ => "mismatched prefix version".into(),
        },
        "proton.missing_steam_runtime" => facts
            .report
            .runner
            .execution
            .as_ref()
            .and_then(|e| e.steam_runtime.as_ref())
            .map(|rt| rt.runtime.name().to_owned())
            .unwrap_or_else(|| "Steam Linux Runtime".into()),
        _ => String::new(),
    }
}

fn dynamic_details(rule_id: &str, facts: &FactView<'_>) -> String {
    match rule_id {
        "pacing.conflicting_fps_caps" => facts.fps_caps_summary.clone().unwrap_or_default(),
        "proton.missing_wrapper" => facts.missing_wrappers.join(", "),
        "proton.missing_steam_runtime" => facts
            .report
            .runner
            .execution
            .as_ref()
            .and_then(|e| e.steam_runtime.as_ref())
            .map(|rt| rt.runtime.app_id().to_string())
            .unwrap_or_default(),
        "proton.local_protonfix_overlap" => facts.local_protonfix_overlaps.join(", "),
        "graphics.obsolete_radv_perftest" => facts.obsolete_radv_perftest_tokens.join(", "),
        "graphics.hybrid_prime_offload" => facts
            .hybrid_prime_issue()
            .map(|(_, msg)| msg)
            .unwrap_or_default(),
        "graphics.nvapi_capability" => facts
            .nvapi_issue()
            .map(|(_, msg, _)| msg.to_owned())
            .unwrap_or_default(),
        "cpu.sched_ext_conflict" => {
            if facts.has_gamemode && facts.ananicy_observed {
                "GameMode and ananicy-cpp are active while sched_ext is already scheduling the CPU"
                    .into()
            } else if facts.has_gamemode {
                "GameMode is requested while sched_ext is already managing CPU scheduling".into()
            } else {
                "ananicy-cpp is active while sched_ext is already managing CPU scheduling".into()
            }
        }
        _ => String::new(),
    }
}

fn dynamic_target_and_action(
    rule: &Rule,
    branch: &RuleBranch,
    facts: &FactView<'_>,
) -> (Operation, String, Option<Value>) {
    match rule.id.as_str() {
        "graphics.obsolete_radv_perftest" => {
            if facts.remaining_radv_perftest_tokens.is_empty() {
                (Operation::RemoveDeclaration, "RADV_PERFTEST".into(), None)
            } else {
                (
                    Operation::Set,
                    "RADV_PERFTEST".into(),
                    Some(Value::Tokens(facts.remaining_radv_perftest_tokens.clone())),
                )
            }
        }
        "graphics.hybrid_prime_offload" => {
            let target = facts
                .hybrid_prime_issue()
                .map(|(k, _)| k.to_owned())
                .unwrap_or_else(|| {
                    branch
                        .target
                        .clone()
                        .or_else(|| rule.target.clone())
                        .unwrap_or_else(|| rule.id.clone())
                });
            (branch.operation, target, branch.value.clone())
        }
        "graphics.nvapi_capability" => {
            let target = facts
                .nvapi_issue()
                .map(|(k, _, _)| k.to_owned())
                .unwrap_or_else(|| {
                    branch
                        .target
                        .clone()
                        .or_else(|| rule.target.clone())
                        .unwrap_or_else(|| rule.id.clone())
                });
            (branch.operation, target, branch.value.clone())
        }
        "proton.missing_wrapper" => {
            let target = facts
                .missing_wrappers
                .first()
                .copied()
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    branch
                        .target
                        .clone()
                        .or_else(|| rule.target.clone())
                        .unwrap_or_else(|| "launch.wrapper".to_owned())
                });
            (branch.operation, target, branch.value.clone())
        }
        _ => {
            let _ = (GKey::DxvkHud, PKey::EnableWayland);
            let target = branch
                .target
                .clone()
                .or_else(|| rule.target.clone())
                .unwrap_or_else(|| rule.id.clone());
            (branch.operation, target, branch.value.clone())
        }
    }
}

fn fs_label(fs: gsa_collect::collection::system::MountFilesystem) -> &'static str {
    use gsa_collect::collection::system::MountFilesystem;
    match fs {
        MountFilesystem::Ntfs => "NTFS",
        MountFilesystem::Exfat => "exFAT",
        MountFilesystem::Vfat => "FAT32/VFAT",
        _ => "a Windows filesystem",
    }
}

pub(crate) fn evaluate_dsl_rule(
    rule: &Rule,
    facts: &FactView<'_>,
    catalog: &super::catalog::Catalog,
) -> Option<(Finding, Option<Action>)> {
    let branch = rule.branches.iter().find(|b| b.when.eval(facts))?;
    let mut finding = super::finding_base(rule, facts.report, facts.context, catalog);
    let (operation, target, value) = dynamic_target_and_action(rule, branch, facts);
    finding.rationale = render_template(&rule.rationale, rule, facts, &target);

    if let Some(basis_tpl) = &branch.basis {
        let rendered = render_template(basis_tpl, rule, facts, &target);
        if !rendered.is_empty() {
            finding.basis.push(rendered);
        }
    }

    let instruction = render_template(&branch.instruction, rule, facts, &target);
    let conditions: Vec<String> = branch
        .conditions
        .iter()
        .map(|c| render_template(c, rule, facts, &target))
        .collect();
    let rollback = branch
        .rollback
        .as_deref()
        .map(|r| render_template(r, rule, facts, &target));

    let act = Action {
        operation,
        target,
        value,
        instruction,
        conditions,
        rollback,
    };
    let _ = Status::Recommended;
    let finalized = super::proactive::finalize_action(facts, &mut finding, act);
    if finalized.is_none() && finding.missing.is_empty() {
        return None;
    }
    Some((finding, finalized))
}
