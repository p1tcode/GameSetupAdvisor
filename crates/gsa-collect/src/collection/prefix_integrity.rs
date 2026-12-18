//! Bounded, read-only Wine prefix integrity inspection (`system.reg` `#arch`,
//! `user.reg` `[Software\\Wine\\DllOverrides]`). Never exports raw DLL names or paths.
use super::{
    adapters::{Collector, Configuration},
    io::{Host, MAX_CONFIG},
    model::*,
};
use gsa_core::model::FactKind;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

const MAX_REGISTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_USER_REG_LINES: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PrefixArch {
    Win32,
    Win64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PrefixDllKey {
    Dxgi,
    D3d12,
    D3d12Core,
    Nvapi64,
    Nvapi,
}

impl PrefixDllKey {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dxgi => "dxgi",
            Self::D3d12 => "d3d12",
            Self::D3d12Core => "d3d12core",
            Self::Nvapi64 => "nvapi64",
            Self::Nvapi => "nvapi",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        let lower = raw
            .trim()
            .trim_matches('"')
            .strip_prefix('*')
            .unwrap_or_else(|| raw.trim().trim_matches('"'))
            .to_ascii_lowercase();
        let stem = lower.strip_suffix(".dll").unwrap_or(&lower);
        match stem {
            "dxgi" => Some(Self::Dxgi),
            "d3d12" => Some(Self::D3d12),
            "d3d12core" => Some(Self::D3d12Core),
            "nvapi64" => Some(Self::Nvapi64),
            "nvapi" => Some(Self::Nvapi),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PrefixDllMode {
    NativeBuiltin,
    Native,
    BuiltinNative,
    Builtin,
    Disabled,
    Other,
}

impl PrefixDllMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NativeBuiltin => "native,builtin",
            Self::Native => "native",
            Self::BuiltinNative => "builtin,native",
            Self::Builtin => "builtin",
            Self::Disabled => "disabled",
            Self::Other => "other",
        }
    }

    fn parse(raw: &str) -> Self {
        let normalized: String = raw
            .trim()
            .trim_matches('"')
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        match normalized.as_str() {
            "native,builtin" | "n,b" => Self::NativeBuiltin,
            "native" | "n" => Self::Native,
            "builtin,native" | "b,n" => Self::BuiltinNative,
            "builtin" | "b" => Self::Builtin,
            "" | "disabled" | "d" => Self::Disabled,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PrefixDllOverride {
    pub dll: PrefixDllKey,
    pub mode: PrefixDllMode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PrefixIntegrity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<PrefixArch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(length(max = 16)))]
    pub dll_overrides: Vec<PrefixDllOverride>,
}

impl PrefixIntegrity {
    pub fn is_empty(&self) -> bool {
        self.arch.is_none() && self.dll_overrides.is_empty()
    }
}

pub(crate) fn parse_system_reg_arch(bytes: &[u8]) -> Option<PrefixArch> {
    let head = std::str::from_utf8(&bytes[..bytes.len().min(4096)]).ok()?;
    for line in head.lines().take(32) {
        let trimmed = line.trim();
        if let Some(arch) = trimmed.strip_prefix("#arch=") {
            return match arch.trim().to_ascii_lowercase().as_str() {
                "win32" => Some(PrefixArch::Win32),
                "win64" => Some(PrefixArch::Win64),
                _ => None,
            };
        }
    }
    None
}

pub(crate) fn parse_user_reg_dll_overrides(text: &str) -> Vec<PrefixDllOverride> {
    let mut in_overrides = false;
    let mut overrides = Vec::new();
    for raw_line in text.lines().take(MAX_USER_REG_LINES) {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with([';', '#']) {
            continue;
        }
        if line.starts_with('[') {
            let section = line
                .strip_prefix('[')
                .and_then(|rest| rest.split(']').next())
                .unwrap_or("");
            let normalized = section.replace("\\\\", "\\").to_ascii_lowercase();
            in_overrides = normalized == "software\\wine\\dlloverrides";
            continue;
        }
        if !in_overrides {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let Some(dll) = PrefixDllKey::parse(k) else {
            continue;
        };
        let mode = PrefixDllMode::parse(v);
        if overrides.len() < 16 && !overrides.iter().any(|o: &PrefixDllOverride| o.dll == dll) {
            overrides.push(PrefixDllOverride { dll, mode });
        }
    }
    overrides
}

fn read_prefix_file<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    path: &Path,
    source: &str,
    head_only: bool,
) -> Option<Vec<u8>> {
    match c.host.read(path, MAX_CONFIG) {
        Ok(data) => {
            c.observations.push(Observation {
                source: source.into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some(data.hash),
            });
            Some(data.bytes)
        }
        Err(CollectionIssue::TooLarge) => {
            if head_only {
                let mut head = Vec::new();
                let mut consume = |chunk: &[u8]| -> Result<(), CollectionIssue> {
                    let take = (4096usize.saturating_sub(head.len())).min(chunk.len());
                    head.extend_from_slice(&chunk[..take]);
                    Ok(())
                };
                if let Ok(stream_meta) = c.host.stream(path, &mut consume) {
                    c.observations.push(Observation {
                        source: source.into(),
                        method: Method::Configuration,
                        kind: FactKind::Configured,
                        sha256: Some(stream_meta.hash),
                    });
                    return Some(head);
                }
            }
            match c.host.read(path, MAX_REGISTRY_BYTES) {
                Ok(data) => {
                    c.observations.push(Observation {
                        source: source.into(),
                        method: Method::Configuration,
                        kind: FactKind::Configured,
                        sha256: Some(data.hash),
                    });
                    Some(data.bytes)
                }
                Err(issue) => {
                    gap(&mut c.gaps, Area::Prefix, source, issue);
                    None
                }
            }
        }
        Err(CollectionIssue::Missing) => None,
        Err(issue) => {
            gap(&mut c.gaps, Area::Prefix, source, issue);
            None
        }
    }
}

pub(crate) fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &Configuration,
) -> Option<PrefixIntegrity> {
    if config.native_scope() || config.execution.platform != LaunchPlatform::Windows {
        return None;
    }
    let prefix = config.prefix.as_deref()?;
    let resolved = c
        .host
        .resolve_root(prefix)
        .unwrap_or_else(|_| prefix.to_path_buf());

    let arch = read_prefix_file(c, &resolved.join("system.reg"), "prefix.system_reg", true)
        .and_then(|bytes| parse_system_reg_arch(&bytes));

    let dll_overrides = read_prefix_file(c, &resolved.join("user.reg"), "prefix.user_reg", false)
        .and_then(|bytes| std::str::from_utf8(&bytes).ok().map(str::to_owned))
        .map(|text| parse_user_reg_dll_overrides(&text))
        .unwrap_or_default();

    let integrity = PrefixIntegrity {
        arch,
        dll_overrides,
    };
    (!integrity.is_empty()).then_some(integrity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::test_fixtures::{Memory, paths};
    use std::path::PathBuf;

    #[test]
    fn detects_win32_prefix_arch_and_leftover_dll_overrides() {
        let mut host = Memory::default();
        let prefix = PathBuf::from("/fixture/pfx");
        host.put(
            prefix.join("system.reg"),
            "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n#arch=win32\n",
        );
        host.put(
            prefix.join("user.reg"),
            concat!(
                "WINE REGISTRY Version 2\n",
                "[Software\\\\Wine\\\\Direct3D] 1700000000\n",
                "\"VideoMemorySize\"=\"4096\"\n",
                "[Software\\\\Wine\\\\DllOverrides] 1700000001\n",
                "\"dxgi\"=\"native,builtin\"\n",
                "\"d3d12\"=\"n,b\"\n",
                "\"nvapi64\"=\"disabled\"\n",
                "\"*private_mod_name\"=\"native\"\n",
            ),
        );

        let mut cfg = Configuration {
            prefix: Some(prefix),
            ..Default::default()
        };
        cfg.execution.platform = LaunchPlatform::Windows;

        let p = paths();
        let mut c = Collector::with_paths(&host, &p, "test-game");
        let integrity = collect(&mut c, &cfg).expect("prefix integrity collected");
        assert_eq!(integrity.arch, Some(PrefixArch::Win32));
        assert_eq!(
            integrity.dll_overrides,
            vec![
                PrefixDllOverride {
                    dll: PrefixDllKey::Dxgi,
                    mode: PrefixDllMode::NativeBuiltin,
                },
                PrefixDllOverride {
                    dll: PrefixDllKey::D3d12,
                    mode: PrefixDllMode::NativeBuiltin,
                },
                PrefixDllOverride {
                    dll: PrefixDllKey::Nvapi64,
                    mode: PrefixDllMode::Disabled,
                },
            ]
        );
        let json = serde_json::to_string(&integrity).unwrap();
        assert!(!json.contains("private_mod_name"));
    }
}
