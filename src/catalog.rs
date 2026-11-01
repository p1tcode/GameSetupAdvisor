//! Built-in, versioned catalog. Human review is recorded in metadata, never inferred.

use std::collections::BTreeSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::model::*;

pub const BUILTIN: &str = include_str!("../data/settings/catalog.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub version: u32,
    pub setting: SettingId,
    pub description: String,
    pub sources: Vec<String>,
    pub prerequisites: Vec<Requirement>,
    pub domain: ValueDomain,
    pub review: Option<Review>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: String,
    pub sources: Vec<Source>,
    pub rules: Vec<Rule>,
}

impl Catalog {
    pub fn builtin() -> Result<Self, &'static str> {
        let catalog: Self = toml::from_str(BUILTIN).map_err(|_| "invalid built-in catalog")?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let source_ids: BTreeSet<_> = self.sources.iter().map(|s| s.id.as_str()).collect();
        if source_ids.len() != self.sources.len() || self.rules.is_empty() || self.rules.len() > 64
        {
            return Err("invalid catalog identities");
        }
        let rule_ids: BTreeSet<_> = self.rules.iter().map(|r| &r.id).collect();
        if rule_ids.len() != self.rules.len() {
            return Err("duplicate catalog rules");
        }
        for source in &self.sources {
            if crate::versions::Revision::try_from(source.revision.clone()).is_err()
                || !source.url.contains(&source.revision)
                || source.location.is_empty()
                || source.checked.is_empty()
            {
                return Err("catalog source is not pinned");
            }
        }
        for rule in &self.rules {
            if rule.id.is_empty()
                || rule.id.len() > 128
                || !rule.id.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
                })
                || rule.version == 0
                || rule.sources.is_empty()
                || rule.sources.iter().collect::<BTreeSet<_>>().len() != rule.sources.len()
                || rule
                    .sources
                    .iter()
                    .any(|id| !source_ids.contains(id.as_str()))
            {
                return Err("catalog rule has missing sources");
            }
            let required: &[&str] = match rule.setting {
                SettingId::ProtonUseWined3d => &["S001"],
                _ => &["S002", "S003"],
            };
            if required
                .iter()
                .any(|id| !rule.sources.iter().any(|s| s == *id))
            {
                return Err("catalog rule omits evaluator sources");
            }
            if let Some(review) = &rule.review
                && (review.reviewer.trim().is_empty()
                    || review.date.is_empty()
                    || review.source_revisions.len() != rule.sources.len()
                    || rule.sources.iter().any(|id| {
                        !self.sources.iter().any(|source| {
                            &source.id == id
                                && review
                                    .source_revisions
                                    .get(id)
                                    .is_some_and(|revision| revision.as_str() == source.revision)
                        })
                    })
                    || review.frame_generation_variants.iter().any(|variant| {
                        matches!(
                            variant,
                            FrameGeneration::External | FrameGeneration::Disabled
                        )
                    }))
            {
                return Err("incomplete, stale or unsupported human review record");
            }
        }
        Ok(())
    }

    pub fn builtin_hash() -> String {
        format!("{:x}", Sha256::digest(BUILTIN.as_bytes()))
    }

    pub(crate) fn matches(
        &self,
        component: &ComponentIdentity,
        family: ComponentFamily,
        source: &str,
    ) -> bool {
        component.family == family
            && self.sources.iter().any(|s| {
                s.id == source
                    && component
                        .revision
                        .as_ref()
                        .is_some_and(|revision| revision.as_str() == s.revision)
            })
    }
}
