//! Allowlisted statements, not a reconstructed execution chain or binary identity.
#[cfg(feature = "schema")]
use super::JsonSchema;
use super::message;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Vkd3dDiagnostics {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config_tokens: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub descriptor_heap_active: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub descriptor_heap_unsupported: bool,
}

impl Vkd3dDiagnostics {
    fn is_empty(&self) -> bool {
        self.config_tokens.is_empty()
            && !self.descriptor_heap_active
            && !self.descriptor_heap_unsupported
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LogRuntime {
    pub modules: Vec<ModuleLoad>,
    pub sleep_mode: CallResults,
    pub sleep: CallResults,
    pub markers: CallResults,
    pub ignored_marker_seen: bool,
    pub swapchain: Swapchain,
    pub pacer: SoftwarePacer,
    /// Allowlisted VKD3D-Proton startup/descriptor-heap diagnostics; absent in older imports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vkd3d: Option<Vkd3dDiagnostics>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GraphicsModule {
    Nvapi,
    Nvapi64,
    Dxgi,
    D3d11,
    D3d12,
    D3d12Core,
    WineVulkan,
    Vulkan1,
}
impl GraphicsModule {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nvapi => "nvapi.dll",
            Self::Nvapi64 => "nvapi64.dll",
            Self::Dxgi => "dxgi.dll",
            Self::D3d11 => "d3d11.dll",
            Self::D3d12 => "d3d12.dll",
            Self::D3d12Core => "d3d12core.dll",
            Self::WineVulkan => "winevulkan.dll",
            Self::Vulkan1 => "vulkan-1.dll",
        }
    }
    fn from_name(name: &str) -> Option<Self> {
        [
            Self::Nvapi,
            Self::Nvapi64,
            Self::Dxgi,
            Self::D3d11,
            Self::D3d12,
            Self::D3d12Core,
            Self::WineVulkan,
            Self::Vulkan1,
        ]
        .into_iter()
        .find(|m| name.eq_ignore_ascii_case(m.name()))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ModuleKind {
    Native,
    Builtin,
}
impl ModuleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "native PE",
            Self::Builtin => "Wine builtin",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ModuleLoad {
    pub module: GraphicsModule,
    pub kind: ModuleKind,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CallResults {
    pub accepted: bool,
    pub unavailable: bool,
    pub error: bool,
}
impl CallResults {
    fn observe(&mut self, result: &str) {
        match result {
            "OK" => self.accepted = true,
            "No implementation" => self.unavailable = true,
            "Error" => self.error = true,
            _ => (),
        }
    }
    pub fn unsuccessful(&self) -> bool {
        self.unavailable || self.error
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Swapchain {
    pub waitable_handle_seen: bool,
    pub mode_on_seen: bool,
    pub mode_off_seen: bool,
    pub present_frame_id_seen: bool,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SoftwarePacer {
    pub low_latency_seen: bool,
    pub min_latency_seen: bool,
    pub max_frame_latency_seen: bool,
    pub missing_timestamps_seen: bool,
}
impl SoftwarePacer {
    pub fn observed(&self) -> bool {
        self.low_latency_seen
            || self.min_latency_seen
            || self.max_frame_latency_seen
            || self.missing_timestamps_seen
    }
}

fn pointer(value: &str) -> bool {
    let value = value.strip_prefix("0x").unwrap_or(value);
    !value.is_empty() && value.len() <= 16 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

impl LogRuntime {
    pub(super) fn valid(&self) -> bool {
        self.modules.len() <= 16
            && self.modules.iter().collect::<BTreeSet<_>>().len() == self.modules.len()
            && self.vkd3d.as_ref().is_none_or(|v| {
                v.config_tokens.len() <= 16
                    && v.config_tokens
                        .iter()
                        .all(|t| crate::collection::graphics_config::is_vkd3d_token(t))
            })
    }

    pub fn module_count(&self) -> usize {
        self.modules
            .iter()
            .map(|m| m.module)
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub(super) fn observe(&mut self, line: &str) {
        if let Some(body) = message(line, "trace:loaddll:build_module ")
            && let Some(load) = module_load(body)
            && !self.modules.contains(&load)
        {
            // Eight enum names x two load types; no unbounded path/PID storage.
            self.modules.push(load);
            self.modules.sort();
        }
        if let Some(body) = message(line, "info:nvapi64:").or_else(|| message(line, "info:nvapi:"))
        {
            if let Some(result) = body.strip_prefix("<-NvAPI_D3D_Sleep: ") {
                self.sleep.observe(result);
            }
            if let Some(result) = body.strip_prefix("<-NvAPI_D3D_SetLatencyMarker: ") {
                self.markers.observe(result);
            }
            if let Some(result) = body.strip_prefix("<-NvAPI_D3D_SetSleepMode: ") {
                self.sleep_mode.observe(result);
            }
            if super::enabled_interval(body).is_some()
                || body == "<-NvAPI_D3D_SetSleepMode (Disabled): OK"
            {
                self.sleep_mode.accepted = true;
            }
            self.ignored_marker_seen |= body
                .strip_prefix("Not supported NV_LATENCY_MARKER_TYPE: ")
                .is_some_and(|n| unsigned(n).is_some_and(|n| n <= u64::from(u32::MAX)));
        }
        if let Some(body) = message(line, "info:vkd3d-proton:") {
            self.swapchain.waitable_handle_seen |=
                body == "dxgi_vk_swap_chain_init_sync_objects: Enabling frame latency handles.";
            if let Some(value) =
                body.strip_prefix("dxgi_vk_swap_chain_low_latency_state_update: chain: ")
                && let Some((address, mode)) = value.split_once(", low latency mode: ")
                && pointer(address)
                && let Some((mode, interval)) =
                    mode.strip_suffix(" us).").and_then(|s| s.rsplit_once(" ("))
                && unsigned(interval).is_some_and(|n| n <= u64::from(u32::MAX))
            {
                match mode.strip_suffix(" (+ boost)").unwrap_or(mode) {
                    "ON" => self.swapchain.mode_on_seen = true,
                    "OFF" => self.swapchain.mode_off_seen = true,
                    _ => (),
                }
            }
            self.swapchain.present_frame_id_seen |= body
                .strip_prefix("dxgi_vk_swap_chain_Present: Presenting with low latency frame ID: ")
                .and_then(|s| s.strip_suffix('.'))
                .and_then(unsigned)
                .is_some_and(|n| n > 0);
            match body {
                "FramePacer: Frame pace: low-latency" => self.pacer.low_latency_seen = true,
                "FramePacer: Frame pace: min-latency" => self.pacer.min_latency_seen = true,
                "FramePacer: Frame pace: max-frame-latency" => {
                    self.pacer.max_frame_latency_seen = true
                }
                _ => (),
            }
            self.observe_vkd3d_info(body);
        }
        if let Some(body) =
            message(line, "warn:vkd3d-proton:").or_else(|| message(line, "err:vkd3d-proton:"))
        {
            self.pacer.missing_timestamps_seen |= body
                == "FramePacer: cannot enable low-latency frame pacing due to missing VK_KHR_calibrated_timestamps";
            self.observe_vkd3d_warning(body);
        }
    }

    fn observe_vkd3d_info(&mut self, body: &str) {
        let lower = body.to_ascii_lowercase();
        let mut diag = self.vkd3d.clone().unwrap_or_default();
        if lower.contains("vkd3d_config") || lower.contains("config_flag") {
            for word in body.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                if crate::collection::graphics_config::is_vkd3d_token(word)
                    && !diag.config_tokens.iter().any(|t| t == word)
                {
                    diag.config_tokens.push(word.to_owned());
                    diag.config_tokens.sort();
                }
            }
        }
        if (lower.contains("vk_ext_descriptor_heap") || lower.contains("descriptor_heap"))
            && (lower.contains("enabling") || lower.contains("enabled") || lower.contains("using"))
            && !lower.contains("not ")
            && !lower.contains("disabl")
            && !lower.contains("unsupported")
        {
            diag.descriptor_heap_active = true;
        }
        if !diag.is_empty() {
            self.vkd3d = Some(diag);
        }
    }

    fn observe_vkd3d_warning(&mut self, body: &str) {
        let lower = body.to_ascii_lowercase();
        if (lower.contains("vk_ext_descriptor_heap") || lower.contains("descriptor_heap"))
            && (lower.contains("not supported")
                || lower.contains("unsupported")
                || lower.contains("ignoring")
                || lower.contains("missing")
                || lower.contains("falling back"))
        {
            let mut diag = self.vkd3d.clone().unwrap_or_default();
            diag.descriptor_heap_unsupported = true;
            self.vkd3d = Some(diag);
        }
    }

    pub fn path_value(&self) -> &'static str {
        let standard = self.swapchain.mode_on_seen || self.swapchain.mode_off_seen;
        if self.pacer.observed() && standard {
            "Multiple pacing paths reported"
        } else if self.pacer.missing_timestamps_seen || self.pacer.max_frame_latency_seen {
            if self.pacer.low_latency_seen || self.pacer.min_latency_seen {
                "Mixed software-pacer modes"
            } else if self.pacer.missing_timestamps_seen {
                "Pacer timestamp support missing"
            } else {
                "Max-frame-latency mode reported"
            }
        } else if self.pacer.observed() {
            "Software pacing mode reported"
        } else {
            match (self.swapchain.mode_on_seen, self.swapchain.mode_off_seen) {
                (true, true) => "VKD3D mode on and off reported",
                (true, false) => "VKD3D mode on reported",
                (false, true) => "VKD3D mode off reported",
                _ if self.swapchain.present_frame_id_seen => "Present frame IDs reported",
                _ => "No path message observed",
            }
        }
    }

    pub fn path_observed(&self) -> bool {
        self.pacer.observed()
            || self.swapchain.mode_on_seen
            || self.swapchain.mode_off_seen
            || self.swapchain.present_frame_id_seen
    }

    pub(super) fn facts(&self) -> Vec<String> {
        let mut facts = vec![
            "DLL load records retain only known graphics names and Wine's load type. Native means an external PE DLL, not a native Linux game or NVIDIA driver. Paths, addresses and process IDs are discarded; loaded bytes and process/swapchain correlation remain unverified.".into(),
        ];
        for load in &self.modules {
            facts.push(format!(
                "Log-reported DLL load: {} · {}",
                load.module.name(),
                load.kind.label()
            ));
        }
        for (name, calls) in [
            ("Sleep mode", &self.sleep_mode),
            ("Sleep", &self.sleep),
            ("Latency marker", &self.markers),
        ] {
            facts.push(format!("{name} call results: accepted = {}; unavailable = {}; error = {}. Observations are not call counts or a final state.", calls.accepted, calls.unavailable, calls.error));
        }
        facts.push(format!("Unsupported marker type reported = {}. DXVK-NVAPI can return OK for an ignored marker, and info logging suppresses repeated results. Accepted markers do not establish the required simulation/present sequence or downstream execution.", self.ignored_marker_seen));
        facts.push(format!("VKD3D swapchain statements: waitable handle setup requested = {}; mode on = {}; mode off = {}; present frame ID = {}. The handle message precedes creation and does not verify success or waitable-pacer activity. Mode/present messages do not verify successful driver calls.", self.swapchain.waitable_handle_seen, self.swapchain.mode_on_seen, self.swapchain.mode_off_seen, self.swapchain.present_frame_id_seen));
        facts.push(format!("Software-pacer mode statements: low-latency = {}; min-latency = {}; max-frame-latency = {}; missing calibrated timestamps = {}. Mode selection is logged before construction and does not verify successful initialization, sustained activity or measured benefit.", self.pacer.low_latency_seen, self.pacer.min_latency_seen, self.pacer.max_frame_latency_seen, self.pacer.missing_timestamps_seen));
        facts.push("There are different pacing paths. Standard VKD3D can translate Reflex to VK_NV_low_latency2; the reviewed low-latency fork uses a hardware-independent software pacer and bypasses those driver calls. Their absence cannot diagnose that fork as broken. Multiple processes/queues may contribute these statements; they are not joined into a verified chain.".into());
        if let Some(vkd3d) = &self.vkd3d {
            let tokens = if vkd3d.config_tokens.is_empty() {
                "none observed".to_owned()
            } else {
                vkd3d.config_tokens.join(", ")
            };
            facts.push(format!(
                "VKD3D-Proton log diagnostics (earlier session): allowlisted config flags = {tokens}; descriptor_heap active message = {}; descriptor_heap unsupported/fallback warning = {}.",
                vkd3d.descriptor_heap_active, vkd3d.descriptor_heap_unsupported
            ));
        }
        facts
    }
}

fn unsigned(value: &str) -> Option<u64> {
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn module_load(body: &str) -> Option<ModuleLoad> {
    let quoted = body.strip_prefix("Loaded ")?;
    let quoted = quoted
        .strip_prefix('L')
        .unwrap_or(quoted)
        .strip_prefix('"')?;
    let (path, rest) = quoted.split_once("\" at ")?;
    if path.contains('"') {
        return None;
    }
    let (address, kind) = rest.split_once(": ")?;
    if !pointer(address) {
        return None;
    }
    let module = GraphicsModule::from_name(path.rsplit(['\\', '/']).next()?)?;
    let kind = match kind {
        "native" => ModuleKind::Native,
        "builtin" => ModuleKind::Builtin,
        _ => return None,
    };
    Some(ModuleLoad { module, kind })
}

#[cfg(test)]
mod vkd3d_log_tests {
    use super::*;

    #[test]
    fn observes_allowlisted_vkd3d_diagnostics_and_redacts_unknown_tokens() {
        let mut rt = LogRuntime::default();
        rt.observe("1234.567:0010:0011:info:vkd3d-proton:vkd3d_init_config_from_env: VKD3D_CONFIG=descriptor_heap,dxr,PRIVATE_TOKEN");
        rt.observe("1234.568:0010:0011:info:vkd3d-proton:vkd3d_device_init: Enabling VK_EXT_descriptor_heap path.");
        rt.observe("1234.569:0010:0011:warn:vkd3d-proton:vkd3d_device_init: VK_EXT_descriptor_heap not supported on adapter.");
        let vkd3d = rt.vkd3d.as_ref().unwrap();
        assert_eq!(vkd3d.config_tokens, vec!["descriptor_heap", "dxr"]);
        assert!(vkd3d.descriptor_heap_active);
        assert!(vkd3d.descriptor_heap_unsupported);
        assert!(rt.valid());
        assert!(rt.facts().iter().any(|f| f.contains("descriptor_heap")));
        assert!(!rt.facts().iter().any(|f| f.contains("PRIVATE_TOKEN")));
    }
}
