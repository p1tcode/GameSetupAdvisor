//! Compare included graphics artifacts by family. Historical loader names have no hashes.
use super::{Area, Binary};
use crate::inspection::{Architecture, FileReport};

#[derive(Clone, Debug)]
pub struct Comparison {
    pub slot: u32,
    pub component: &'static str,
    pub architecture: &'static str,
    pub result: &'static str,
    pub facts: Vec<String>,
}

fn complete(file: &FileReport) -> bool {
    file.issue.is_none()
        && file.sha256.is_some()
        && file.identity.as_ref().is_some_and(|id| id.size > 0)
        && file
            .evidence
            .as_ref()
            .is_some_and(|e| e.architecture != Architecture::Unknown)
}
fn same(a: &FileReport, b: &FileReport) -> bool {
    complete(a)
        && complete(b)
        && a.sha256 == b.sha256
        && a.identity.as_ref().map(|i| i.size) == b.identity.as_ref().map(|i| i.size)
        && a.evidence.as_ref().map(|e| (e.architecture, e.format))
            == b.evidence.as_ref().map(|e| (e.architecture, e.format))
}

pub fn compare(binaries: &[Binary]) -> Vec<Comparison> {
    binaries.iter().filter(|b| b.area == Area::Prefix && matches!(b.role.as_str(), "d3d12_component" | "graphics_wrapper" | "nvapi_component")).map(|prefix| {
        let mut ordinary = false;
        let mut low_latency = false;
        let mut facts = vec!["Included files at assessment time only. The runner can replace prefix files at launch. A log's DLL name does not identify the loaded bytes, and a different copy does not establish a broken setting.".into()];
        for runner in binaries.iter().filter(|b| b.area == Area::Runner && (b.role == prefix.role
            || (prefix.role == "d3d12_component" && matches!(b.role.as_str(), "low_latency_d3d12" | "low_latency_d3d12core")))) {
            if same(&prefix.result, &runner.result) {
                let low = runner.role.starts_with("low_latency_");
                low_latency |= low;
                ordinary |= !low;
                facts.push(format!("Prefix file {} matches runner file {} ({}) by SHA-256, size and PE architecture/format.", prefix.result.slot, runner.result.slot, if low { "low-latency bundle" } else { "standard bundle" }));
            }
        }
        if complete(&prefix.result)
            && let Some(hash) = &prefix.result.sha256
        {
            facts.push(format!("Prefix SHA-256: {}", hash.as_str()));
        }
        Comparison {
            slot: prefix.result.slot,
            component: match prefix.role.as_str() {
                "d3d12_component" => "D3D12",
                "nvapi_component" => "NVAPI",
                _ => "DXGI / Direct3D 9–11",
            },
            architecture: match prefix.result.evidence.as_ref().map(|e| e.architecture) {
                Some(Architecture::X86) => "x86", Some(Architecture::X86_64) => "x86-64",
                Some(Architecture::Arm) => "ARM", Some(Architecture::Aarch64) => "ARM64",
                _ => "architecture unknown",
            },
            result: if !complete(&prefix.result) { "File comparison unavailable" }
                else if ordinary && low_latency { "Matches both runner bundles" }
                else if low_latency { "Matches low-latency runner file" }
                else if ordinary { "Matches standard runner file" }
                else { "No match among inspected runner files" },
            facts,
        }
    }).collect()
}
