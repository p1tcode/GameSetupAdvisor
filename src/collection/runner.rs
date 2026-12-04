//! Exact entry-script and bundled alternate-DLL identity, never whole-runner identity.
use super::{
    adapters::{Collector, Configuration},
    io::Host,
    model::*,
};
use crate::{catalog::Catalog, model::*, versions::VersionLabel};
use sha2::{Digest as _, Sha256};
use std::path::Path;

const MAX_HELPER_BYTES: u64 = 128 * 1024;
const MAX_HELPER_TOTAL_BYTES: usize = 512 * 1024;
const MAX_HELPER_FILES: usize = 12;
const RUNNER_HELPERS: &[&str] = &[
    "utilities.py",
    "protonfixes/__init__.py",
    "protonfixes/util.py",
    "protonfixes/fix.py",
    "protonfixes/config.py",
    "protonfixes/splash.py",
    "files/share/protonfixes/__init__.py",
    "files/share/protonfixes/util.py",
    "files/share/protonfixes/fix.py",
    "files/share/protonfixes/config.py",
    "files/share/protonfixes/splash.py",
];

pub(super) fn metadata<H: Host>(c: &mut Collector<'_, H>, root: &Path, config: &mut Configuration) {
    super::graphics::collect(c, root, config);
    if let Ok(bytes) = c.bytes(&root.join("version"), Area::Runner, "runner.version") {
        let tokens: Vec<_> = std::str::from_utf8(&bytes)
            .unwrap_or("")
            .split_whitespace()
            .collect();
        if let [stamp, token] = tokens.as_slice()
            && stamp.parse::<u64>().is_ok()
        {
            let (family, label) = if let Some(label) = token.strip_prefix("cachyos-") {
                // The installed label is major.minor-YYYYMMDD-channel; the
                // comparison model uses major.minor.YYYYMMDD-channel.
                (ComponentFamily::CachyosProton, label.replacen('-', ".", 1))
            } else if token.starts_with("GE-Proton") {
                (ComponentFamily::GeProton, (*token).to_owned())
            } else if token.starts_with("experimental-") {
                (ComponentFamily::ProtonExperimental, (*token).to_owned())
            } else if let Some(label) = token.strip_prefix("proton-") {
                (ComponentFamily::ValveProton, label.to_owned())
            } else {
                (ComponentFamily::Unknown, (*token).to_owned())
            };
            if let Ok(version) = VersionLabel::new(&label)
                && version.compare(family, &version, family).is_some()
            {
                config.profile.runner = ComponentIdentity {
                    family,
                    version,
                    revision: None,
                    origin: Origin::RunnerMetadata,
                };
            }
        }
    }
    let Ok(catalog) = Catalog::builtin() else {
        return;
    };
    if let Ok(Some(bytes)) =
        c.optional_bytes(&root.join("proton"), Area::Runner, "runner.entry_script")
    {
        if let Some(observation) = c.observations.last_mut() {
            observation.kind = FactKind::Included;
        }
        if let Ok(text) = std::str::from_utf8(&bytes) {
            let mut vars: std::collections::BTreeSet<String> =
                scan_supported_proton_vars(text).into_iter().collect();
            let mut files_read = 0usize;
            let mut total_bytes = 0usize;
            for relative in RUNNER_HELPERS {
                if files_read >= MAX_HELPER_FILES || total_bytes >= MAX_HELPER_TOTAL_BYTES {
                    break;
                }
                match c.host.read(&root.join(relative), MAX_HELPER_BYTES) {
                    Ok(data) => {
                        if total_bytes.saturating_add(data.bytes.len()) > MAX_HELPER_TOTAL_BYTES {
                            break;
                        }
                        total_bytes += data.bytes.len();
                        files_read += 1;
                        if let Ok(helper_text) = std::str::from_utf8(&data.bytes) {
                            vars.extend(scan_supported_proton_vars(helper_text));
                        }
                    }
                    Err(CollectionIssue::Missing) => (),
                    Err(issue) => gap(&mut c.gaps, Area::Runner, "runner.helper_script", issue),
                }
            }
            config.runner_capabilities = Some(RunnerCapabilities {
                script_scanned: true,
                supported_vars: vars.into_iter().collect(),
            });
        }
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let matches: Vec<_> = catalog
            .runner_artifacts
            .iter()
            .filter(|r| r.script_size == bytes.len() as u64 && r.script_sha256.as_str() == hash)
            .collect();
        if let [reference] = matches.as_slice() {
            config.profile.runner_script = Some(ComponentIdentity {
                family: ComponentFamily::CachyosProton,
                version: VersionLabel::default(),
                revision: Some(reference.runner_revision.clone()),
                origin: Origin::RunnerMetadata,
            });
        }
    }
}

pub(super) fn identify_bundled(config: &mut Configuration, binaries: &[Binary]) {
    let Ok(catalog) = Catalog::builtin() else {
        return;
    };
    if let Some(reference) = bundled_reference(&catalog, binaries) {
        config.profile.bundled_low_latency = Some(ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            version: VersionLabel::default(),
            revision: Some(reference.component_revision.clone()),
            origin: Origin::BinaryInspection,
        });
        config.profile.features.low_latency_component = Fact {
            value: Some(true),
            origin: Origin::BinaryInspection,
            kind: FactKind::Included,
        };
    }
}

/// Revalidate captured entry-script evidence; a runner label alone is insufficient.
pub(super) fn entry_reference<'a>(
    report: &AutomaticReport,
    catalog: &'a Catalog,
) -> Option<&'a crate::catalog::RunnerArtifacts> {
    let identity = report.facts.runner_script.as_ref()?;
    if identity.family != ComponentFamily::CachyosProton
        || identity.origin != Origin::RunnerMetadata
    {
        return None;
    }
    let digest = entry_digest(report)?;
    let matches: Vec<_> = catalog
        .runner_artifacts
        .iter()
        .filter(|reference| {
            identity.revision.as_ref() == Some(&reference.runner_revision)
                && digest == reference.script_sha256.as_str()
        })
        .collect();
    match matches.as_slice() {
        [reference] => Some(reference),
        _ => None,
    }
}

fn entry_digest(report: &AutomaticReport) -> Option<&str> {
    let mut entries = report
        .observations
        .iter()
        .filter(|o| o.source == "runner.entry_script");
    let entry = entries.next()?;
    if entries.next().is_some()
        || entry.method != Method::Configuration
        || entry.kind != FactKind::Included
        || report
            .coverage
            .iter()
            .any(|g| g.source == "runner.entry_script")
    {
        return None;
    }
    entry.sha256.as_deref()
}

/// Only these entry scripts were reviewed for the per-game default decisions.
pub(crate) fn proton_defaults_source(report: &AutomaticReport) -> Option<&'static str> {
    match entry_digest(report)? {
        "a4f94c208355639c87877ba63e8faf1f26d8c0731db04f722dee66cdfcfbf478" => return Some("K018"),
        "f07e19d289a4c7a1a9047bb123a2f630b54ceef1ee2ba0d96d1990a68055635e" => return Some("K022"),
        "ccb67e21ef0d81cc4142ee3af74a16702292623bad11ec7047dbd6c97be62eed" => return Some("K023"),
        _ => (),
    }
    let catalog = Catalog::builtin().ok()?;
    entry_reference(report, &catalog)
        .filter(|r| r.runner_revision.as_str() == super::renderer::RUNNER_REVISION)
        .map(|_| "K003")
}

pub(super) fn bundled_reference<'a>(
    catalog: &'a Catalog,
    binaries: &[Binary],
) -> Option<&'a crate::catalog::RunnerArtifacts> {
    let matches: Vec<_> = catalog
        .runner_artifacts
        .iter()
        .filter(|reference| {
            reference.files.iter().all(|expected| {
                // These roles are assigned only to the two known alternate-component directories.
                let role = if expected.relative.ends_with("/d3d12core.dll") {
                    "low_latency_d3d12core"
                } else {
                    "low_latency_d3d12"
                };
                let candidates: Vec<_> = binaries
                    .iter()
                    .filter(|b| {
                        b.area == Area::Runner
                            && b.role == role
                            && b.result
                                .evidence
                                .as_ref()
                                .is_some_and(|e| e.architecture == expected.architecture)
                    })
                    .collect();
                matches!(candidates.as_slice(), [b] if b.result.issue.is_none()
                && b.result.sha256.as_ref() == Some(&expected.sha256)
                && b.result.identity.as_ref().is_some_and(|i| i.size == expected.size)
                && b.result.evidence.as_ref().is_some_and(|e| matches!(
                    (e.architecture, e.format),
                    (crate::inspection::Architecture::X86, crate::inspection::PeFormat::Pe32)
                    | (crate::inspection::Architecture::X86_64, crate::inspection::PeFormat::Pe32Plus)
                )))
            })
        })
        .collect();
    match matches.as_slice() {
        [reference] => Some(*reference),
        _ => None,
    }
}

const MAX_PROTONFIX_BYTES: u64 = 64 * 1024;

/// Bounded, read-only scan of per-AppID `VKD3D_CONFIG` defaults in protonfixes or the
/// runner's `proton` entry script. Never executes Python or retains arbitrary script text.
pub(super) fn collect_app_defaults<H: Host>(
    c: &mut Collector<'_, H>,
    root: &Path,
    steam_app_id: u32,
    config: &mut Configuration,
) {
    // 1. Check exact per-AppID protonfix file if bundled with GE-Proton / CachyOS Proton.
    for relative in [
        format!("protonfixes/gamefixes-steam/{steam_app_id}.py"),
        format!("files/share/protonfixes/gamefixes-steam/{steam_app_id}.py"),
        format!("protonfixes/gamefixes/{steam_app_id}.py"),
        format!("files/share/protonfixes/gamefixes/{steam_app_id}.py"),
    ] {
        let path = root.join(relative);
        match c.host.read(&path, MAX_PROTONFIX_BYTES) {
            Ok(data) => {
                c.observations.push(Observation {
                    source: "runner.protonfixes".into(),
                    method: Method::Configuration,
                    kind: FactKind::Included,
                    sha256: Some(data.hash),
                });
                if let Ok(text) = std::str::from_utf8(&data.bytes) {
                    let tokens = parse_protonfix_vkd3d_tokens(text);
                    if !tokens.is_empty() {
                        config.runner_app_defaults = Some(RunnerAppDefaults {
                            source: "runner.protonfixes".into(),
                            vkd3d_config_tokens: tokens,
                        });
                        return;
                    }
                }
            }
            Err(CollectionIssue::Missing) => (),
            Err(issue) => gap(&mut c.gaps, Area::Runner, "runner.protonfixes", issue),
        }
    }

    // 2. Check the runner's `proton` script for static per-AppID `VKD3D_CONFIG` defaults.
    if let Ok(data) = c.host.read(&root.join("proton"), super::io::MAX_CONFIG)
        && let Ok(text) = std::str::from_utf8(&data.bytes)
    {
        let tokens = parse_proton_script_app_vkd3d_tokens(text, steam_app_id);
        if !tokens.is_empty() {
            config.runner_app_defaults = Some(RunnerAppDefaults {
                source: "runner.entry_script".into(),
                vkd3d_config_tokens: tokens,
            });
        }
    }
}

fn extract_quoted_vkd3d_tokens(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(pos) = rest.find(['\'', '"']) {
        let quote = rest.as_bytes()[pos] as char;
        rest = &rest[pos + 1..];
        let Some(end) = rest.find(quote) else {
            break;
        };
        let literal = &rest[..end];
        rest = &rest[end + 1..];
        if literal == "VKD3D_CONFIG" {
            continue;
        }
        for part in literal.split(',') {
            let part = part.trim();
            if super::graphics_config::is_vkd3d_token(part) {
                found.push(part.to_owned());
            }
        }
    }
    found
}

/// Extract allowlisted `VKD3D_CONFIG` tokens from a single per-AppID protonfix script.
pub(crate) fn parse_protonfix_vkd3d_tokens(script: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for line in script.lines().take(2048) {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || !trimmed.contains("VKD3D_CONFIG") {
            continue;
        }
        // Only match explicit setter patterns, ignoring reads/deletions.
        if trimmed.contains("set_environment")
            || trimmed.contains("append_argument")
            || trimmed.contains("os.environ")
            || trimmed.contains("env[")
        {
            if trimmed.contains("del ") || trimmed.contains(".pop(") {
                continue;
            }
            tokens.extend(extract_quoted_vkd3d_tokens(trimmed));
        }
    }
    tokens.sort();
    tokens.dedup();
    tokens
}

/// Extract allowlisted `VKD3D_CONFIG` tokens statically mapped to `steam_app_id` in a `proton` script.
pub(crate) fn parse_proton_script_app_vkd3d_tokens(script: &str, steam_app_id: u32) -> Vec<String> {
    let id_str = steam_app_id.to_string();
    let id_double = format!("\"{id_str}\"");
    let id_single = format!("'{id_str}'");
    let mut tokens = Vec::new();
    let lines: Vec<_> = script.lines().take(8192).collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('#')
            || !(trimmed.contains(&id_double) || trimmed.contains(&id_single))
        {
            continue;
        }
        // Inspect the matching line, and if it opens a multi-line block (no closing brace on
        // the same line), inspect up to 6 following lines until the block closes or another
        // App ID / branch begins.
        let single_line_closed = trimmed.contains('}') && !trimmed.ends_with('{');
        let max_lines = if single_line_closed { 1 } else { 7 };
        for (offset, candidate) in lines.iter().skip(idx).take(max_lines).enumerate() {
            let cand = candidate.trim();
            if offset > 0
                && (cand.starts_with("elif ")
                    || cand.starts_with("else:")
                    || cand.starts_with('}')
                    || (cand.starts_with(['"', '\'']) && cand.contains(':')))
            {
                break;
            }
            if cand.starts_with('#') {
                continue;
            }
            if cand.contains("VKD3D_CONFIG") {
                tokens.extend(extract_quoted_vkd3d_tokens(cand));
            }
            if cand.contains("vkd3d_descriptor_heap")
                || cand.contains("\"descriptor_heap\"")
                || cand.contains("'descriptor_heap'")
            {
                tokens.push("descriptor_heap".into());
            }
            if offset > 0 && cand.ends_with("},") {
                break;
            }
        }
    }
    tokens.sort();
    tokens.dedup();
    tokens
}

/// Bounded, read-only scan of the selected `proton` entry script for allowlisted
/// `PROTON_*` environment variable references. Never executes Python or exports text.
pub(crate) fn scan_supported_proton_vars(script: &str) -> Vec<String> {
    let mut found = std::collections::BTreeSet::new();
    for line in script.lines().take(16_384) {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || !trimmed.contains("PROTON_") {
            continue;
        }
        // Strip inline comments outside quotes conservatively by splitting at " #".
        let code = trimmed.split(" #").next().unwrap_or(trimmed);
        for token in code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if token.starts_with("PROTON_") && super::proton_config::Key::from_name(token).is_some()
            {
                found.insert(token.to_owned());
            }
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod app_defaults_tests {
    use super::*;

    #[test]
    fn scans_supported_proton_variables_and_ignores_comments_and_unknown_names() {
        let script = r#"
# PROTON_ENABLE_NVAPI is deprecated here
if self.check_environment("PROTON_USE_NTSYNC", ""):
    pass
if os.environ.get('PROTON_ENABLE_WAYLAND') == '1':
    pass
if "PROTON_DLSS_UPGRADE" in env: # PROTON_FSR4_UPGRADE in comment
    pass
if "PROTON_SECRET_CUSTOM_VAR" in env:
    pass
"#;
        assert_eq!(
            scan_supported_proton_vars(script),
            vec![
                "PROTON_DLSS_UPGRADE".to_owned(),
                "PROTON_ENABLE_WAYLAND".to_owned(),
                "PROTON_USE_NTSYNC".to_owned(),
            ]
        );
    }

    #[test]
    fn parses_protonfix_and_proton_script_vkd3d_defaults() {
        let fix = r#"
from protonfixes import util
def main():
    # VKD3D_CONFIG='no_upload_hvv'
    util.set_environment('VKD3D_CONFIG', 'descriptor_heap,dxr,unknown_secret')
"#;
        assert_eq!(
            parse_protonfix_vkd3d_tokens(fix),
            vec!["descriptor_heap".to_owned(), "dxr".to_owned()]
        );

        let proton_script = r#"
game_defaults = {
    "2183900": {"VKD3D_CONFIG": "descriptor_heap"},
    "1091500": {"VKD3D_CONFIG": "no_upload_hvv"},
}
"#;
        assert_eq!(
            parse_proton_script_app_vkd3d_tokens(proton_script, 2183900),
            vec!["descriptor_heap".to_owned()]
        );
        assert_eq!(
            parse_proton_script_app_vkd3d_tokens(proton_script, 1091500),
            vec!["no_upload_hvv".to_owned()]
        );
        assert!(parse_proton_script_app_vkd3d_tokens(proton_script, 730).is_empty());
    }

    #[test]
    fn metadata_scans_allowlisted_python_helpers_read_only_and_checks_gamefixes_fallbacks() {
        use crate::collection::io::{Data, Entry, Host};
        use std::{collections::BTreeMap, path::PathBuf};

        #[derive(Default)]
        struct TestHost(BTreeMap<PathBuf, Vec<u8>>);
        impl TestHost {
            fn put(&mut self, path: PathBuf, content: impl AsRef<[u8]>) {
                self.0.insert(path, content.as_ref().to_vec());
            }
        }
        impl Host for TestHost {
            fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
                let bytes = self.0.get(path).ok_or(CollectionIssue::Missing)?;
                if bytes.len() as u64 > limit {
                    return Err(CollectionIssue::TooLarge);
                }
                let hash = format!("{:x}", Sha256::digest(bytes));
                Ok(Data {
                    bytes: bytes.clone(),
                    hash,
                })
            }
            fn list(&self, _path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
                Ok(Vec::new())
            }
            fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
                Ok(path.to_path_buf())
            }
        }

        let mut host = TestHost::default();
        let root = Path::new("/fixture/runner");
        host.put(root.join("version"), "1700000000 cachyos-10.0-20260101-slr");
        host.put(
            root.join("proton"),
            "if os.environ.get('PROTON_USE_NTSYNC'): pass\n",
        );
        host.put(
            root.join("utilities.py"),
            "if os.environ.get('PROTON_NVIDIA_LIBS'): pass\n# PROTON_SECRET_IGNORED\n",
        );
        host.put(
            root.join("protonfixes/util.py"),
            "if os.environ.get('PROTON_DXVK_D3D8'): pass\nif os.environ.get('PROTON_UNKNOWN_FAKE'): pass\n",
        );
        host.put(
            root.join("files/share/protonfixes/config.py"),
            "if os.environ.get('PROTON_USE_OPTISCALER'): pass\n",
        );
        // Arbitrary gamefixes directory must NOT be crawled during runner::metadata.
        host.put(
            root.join("protonfixes/gamefixes-steam/12345.py"),
            "if os.environ.get('PROTON_ENABLE_HDR'): pass\n",
        );
        // Oversized helper triggers a gap without breaking entry-script capabilities.
        host.put(
            root.join("protonfixes/fix.py"),
            "x".repeat((MAX_HELPER_BYTES as usize) + 16),
        );

        let mut c = Collector::new(&host);
        let mut config = Configuration::default();
        metadata(&mut c, root, &mut config);

        let caps = config.runner_capabilities.as_ref().unwrap();
        assert!(caps.script_scanned);
        assert_eq!(
            caps.supported_vars,
            vec![
                "PROTON_DXVK_D3D8".to_owned(),
                "PROTON_NVIDIA_LIBS".to_owned(),
                "PROTON_USE_NTSYNC".to_owned(),
                "PROTON_USE_OPTISCALER".to_owned(),
            ]
        );
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "runner.helper_script" && g.issue == CollectionIssue::TooLarge)
        );

        // Older protonfixes/gamefixes/{app_id}.py fallback for per-AppID defaults.
        host.put(
            root.join("protonfixes/gamefixes/999999.py"),
            "util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n",
        );
        let mut c2 = Collector::new(&host);
        let mut cfg2 = Configuration::default();
        collect_app_defaults(&mut c2, root, 999_999, &mut cfg2);
        let defaults = cfg2.runner_app_defaults.unwrap();
        assert_eq!(defaults.source, "runner.protonfixes");
        assert_eq!(defaults.vkd3d_config_tokens, vec!["descriptor_heap"]);
    }
}
