//! Selected runner's component metadata. Never an authenticated or loaded build.
use super::{
    adapters::{Collector, Configuration},
    io::Host,
    model::*,
};
use gsa_core::{model::FactKind, versions::Revision};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod artifacts;
mod session;
pub(crate) use session::described_revision;
pub use session::{SessionComponent, session_component};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", schemars(rename = "RunnerGraphicsComponent"))]
pub enum Component {
    Dxvk,
    Vkd3dProton,
    DxvkNvapi,
}
impl Component {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dxvk => "DXVK",
            Self::Vkd3dProton => "VKD3D-Proton",
            Self::DxvkNvapi => "DXVK-NVAPI",
        }
    }
    fn directory(self) -> &'static str {
        match self {
            Self::Dxvk => "dxvk",
            Self::Vkd3dProton => "vkd3d-proton",
            Self::DxvkNvapi => "nvapi",
        }
    }
    fn module(self) -> &'static str {
        match self {
            Self::Dxvk => "dxvk",
            Self::Vkd3dProton => "vkd3d-proton",
            Self::DxvkNvapi => "dxvk-nvapi",
        }
    }
    #[doc(hidden)]
    pub fn source(self) -> &'static str {
        match self {
            Self::Dxvk => "runner.dxvk_version",
            Self::Vkd3dProton => "runner.vkd3d_version",
            Self::DxvkNvapi => "runner.nvapi_version",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", schemars(rename = "RunnerComponentStatus"))]
pub enum Checkout {
    Recorded,
    DifferentRevision,
    Uninitialized,
    Conflicted,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "RunnerComponentTag"))]
pub struct Tag {
    pub major: u16,
    pub minor: u16,
    pub patch: Option<u16>,
    /// Distance from the named tag, not a later released version.
    pub commits_after_tag: Option<u32>,
}
impl std::fmt::Display for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)?;
        if let Some(patch) = self.patch {
            write!(f, ".{patch}")?;
        }
        if let Some(n) = self.commits_after_tag {
            write!(f, " + {n} commits")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "RunnerComponentMetadata"))]
pub struct Metadata {
    pub component: Component,
    pub revision: Revision,
    pub tag: Option<Tag>,
    pub checkout: Checkout,
}

fn tag(text: &str, revision: &str) -> Option<Tag> {
    let text = text
        .strip_prefix('(')?
        .strip_suffix(')')?
        .strip_prefix('v')?;
    let mut parts = text.split('-');
    let numbers = parts.next()?;
    let mut numbers = numbers.split('.');
    let parse_number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    let major = parse_number(numbers.next()?)?;
    let minor = parse_number(numbers.next()?)?;
    let patch = match numbers.next() {
        Some(s) => Some(parse_number(s)?),
        None => None,
    };
    if numbers.next().is_some() {
        return None;
    }
    let commits_after_tag = if let Some(distance) = parts.next() {
        let prefix = parts.next()?.strip_prefix('g')?;
        if !(7..=40).contains(&prefix.len())
            || !revision.starts_with(prefix)
            || parts.next().is_some()
        {
            return None;
        }
        if distance.is_empty() || !distance.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(distance.parse().ok()?)
    } else {
        None
    };
    Some(Tag {
        major,
        minor,
        patch,
        commits_after_tag,
    })
}

#[doc(hidden)]
pub fn parse(bytes: &[u8], component: Component) -> Result<Metadata, CollectionIssue> {
    if bytes.len() > 512 {
        return Err(CollectionIssue::TooLarge);
    }
    let line = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let line = line.strip_suffix('\n').unwrap_or(line);
    if line.contains(['\n', '\r', '\0']) {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let checkout = match line.as_bytes().first() {
        Some(b' ') => Checkout::Recorded,
        Some(b'+') => Checkout::DifferentRevision,
        Some(b'-') => Checkout::Uninitialized,
        Some(b'U') => Checkout::Conflicted,
        _ => return Err(CollectionIssue::UnsupportedFormat),
    };
    let mut fields = line[1..].split_whitespace();
    let revision: Revision = fields
        .next()
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .to_owned()
        .try_into()
        .map_err(|_| CollectionIssue::UnsupportedFormat)?;
    if fields.next() != Some(component.module()) {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    // Branch descriptions and unknown custom labels are private and are omitted.
    let tag = fields.next().and_then(|s| tag(s, revision.as_str()));
    if fields.next().is_some() {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    Ok(Metadata {
        component,
        revision,
        tag,
        checkout,
    })
}

#[doc(hidden)]
pub fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    root: &Path,
    config: &mut Configuration,
) {
    config.runner_components.clear();
    if config.native_scope() {
        return;
    }
    for component in [
        Component::Dxvk,
        Component::Vkd3dProton,
        Component::DxvkNvapi,
    ] {
        let path = root
            .join("files/lib/wine")
            .join(component.directory())
            .join("version");
        // This exact shared metadata location is documented by the pinned Proton
        // build. Do not guess architecture-specific or distribution-specific files.
        match c.host.read(&path, 512) {
            Ok(data) => {
                c.observations.push(Observation {
                    source: component.source().into(),
                    method: Method::Configuration,
                    kind: FactKind::Included,
                    sha256: Some(data.hash),
                });
                match parse(&data.bytes, component) {
                    Ok(metadata) => config.runner_components.push(metadata),
                    Err(issue) => gap(&mut c.gaps, Area::Runner, component.source(), issue),
                }
            }
            Err(issue) => gap(&mut c.gaps, Area::Runner, component.source(), issue),
        }
    }
}

impl Metadata {
    pub fn value(&self) -> String {
        if matches!(
            self.checkout,
            Checkout::Uninitialized | Checkout::Conflicted
        ) {
            return "Build metadata unresolved".into();
        }
        self.tag.as_ref().map_or_else(
            || format!("Revision {}", &self.revision.as_str()[..12]),
            ToString::to_string,
        )
    }
    pub fn facts(&self) -> Vec<String> {
        vec![
            format!("Component: {} · Source: {}", self.component.label(), self.component.source()),
            format!("Runner-reported source revision: {}", self.revision.as_str()),
            format!("Runner-reported tag: {}", self.tag.as_ref().map_or_else(|| "No supported release tag".into(), ToString::to_string)),
            match self.checkout {
                Checkout::Recorded => "The packaged status line records the submodule revision. This is not a verification of the installed DLLs.",
                Checkout::DifferentRevision => "The packaged status marks a source revision different from the containing repository's index. It does not by itself establish dirty files or a broken build.",
                Checkout::Uninitialized => "The packaged source status is uninitialized; do not infer a built component from this record.",
                Checkout::Conflicted => "The packaged source status is conflicted; do not infer a built component from this record.",
            }.into(),
            "Runner metadata does not authenticate binaries or establish the game's selected renderer, DLL overrides or loaded version. It never enables version-dependent recommendations on its own. PE fixed-version fields alone do not authenticate a DXVK or VKD3D release.".into(),
            "C026 · Proton component version-file format\nhttps://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/Makefile.in\nRevision: bc896217ffcd67f892f952b010f898fe7bd0f0a1\nStatus markers: https://git-scm.com/docs/git-submodule#Documentation/git-submodule.txt-statuscachedrecursivepath82308203".into(),
        ]
    }
}
