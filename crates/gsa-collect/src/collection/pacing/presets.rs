//! Selected custom preset sections, kept separate from current declarations.
use super::*;
use crate::collection::{
    adapters::{Collector, Configuration},
    discovery::Paths,
    io::{Host, MAX_CONFIG},
    model::*,
};
use std::collections::BTreeMap;

fn parse(
    bytes: &[u8],
    wanted: &BTreeSet<i32>,
    source: Source,
) -> Result<Vec<Layer>, CollectionIssue> {
    if bytes.len() as u64 > MAX_CONFIG {
        return Err(CollectionIssue::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    if text.contains('\0') {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let headers: BTreeMap<_, _> = wanted
        .iter()
        .map(|n| (format!("[preset {n}]"), *n))
        .collect();
    let mut sections: BTreeMap<i32, (String, bool)> = BTreeMap::new();
    let mut selected = None;
    for (index, raw) in text.lines().enumerate() {
        if index >= collect::MAX_LINES {
            return Err(CollectionIssue::Limit);
        }
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            // The upstream format reads the first matching section and stops at
            // the next header. Never merge duplicate sections or private names.
            selected = headers
                .get(line)
                .copied()
                .filter(|n| !sections.contains_key(n));
            if let Some(number) = selected {
                sections.insert(number, (String::new(), false));
            }
        } else if let Some(number) = selected
            && let Some((body, inherits)) = sections.get_mut(&number)
        {
            *inherits |= line == "inherit";
            body.push_str(raw);
            body.push('\n');
        }
    }
    let mut total = 0;
    wanted
        .iter()
        .map(|number| {
            let (declarations, inherits_builtin, issue) = match sections.get(number) {
                Some((text, inherits)) => {
                    let (mut declarations, _) = collect::parse(text, source, None)?;
                    // A nested `preset=` option does not select another file/section.
                    declarations.retain(|d| d.option != OptionKey::MangoPreset);
                    total += declarations.len();
                    if total > collect::MAX_DECLARATIONS {
                        return Err(CollectionIssue::Limit);
                    }
                    (declarations, *inherits, None)
                }
                None => (Vec::new(), false, Some(CollectionIssue::Missing)),
            };
            Ok(Layer {
                source,
                origin: None,
                preset: Some(Preset {
                    number: *number,
                    inherits_builtin,
                }),
                selection: Selection::Candidate,
                declarations,
                issue,
            })
        })
        .collect()
}

pub(super) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) {
    const KEY: &str = "MANGOHUD_PRESETSFILE";
    let explicit = config.tool_sources.contains_key(KEY);
    let source = if explicit {
        Source::MangoPresetExplicit
    } else {
        Source::MangoPresetCandidate
    };
    // Host defaults are not container defaults. An explicit host-visible file is
    // still a candidate in Flatpak/Snap; no container path or environment is guessed.
    if !explicit
        && matches!(
            game.instance.installation,
            InstallationKind::Flatpak | InstallationKind::Snap
        )
    {
        return;
    }
    let mango: Vec<_> = config
        .pacing
        .iter()
        .filter(|l| {
            l.source.mango()
                && !l.source.preset()
                && !matches!(l.selection, Selection::Bypassed | Selection::Disabled)
        })
        .collect();
    if !explicit
        && mango.is_empty()
        && !config.chain.wrappers.contains(&Wrapper::Mangohud)
        && !config.chain.gamescope.iter().any(|g| g.mangoapp_requested)
    {
        return;
    }
    let selected = setting(OptionKey::MangoPreset, &config.pacing);
    let wanted: BTreeSet<_> = if let Some(Value::Integers(ids)) = selected.resolved {
        ids.into_iter().collect()
    } else {
        mango
            .iter()
            .flat_map(|l| &l.declarations)
            .filter(|d| d.option == OptionKey::MangoPreset)
            .filter_map(|d| match &d.value {
                Value::Integers(ids) => Some(ids),
                _ => None,
            })
            .flatten()
            .copied()
            .collect()
    };
    let requested = mango.iter().any(|l| {
        l.declarations
            .iter()
            .any(|d| d.option == OptionKey::MangoPreset)
    });
    let wanted = if wanted.is_empty() && !requested {
        // C016's default cycle. All remain candidates; the active choice and
        // the installed version's actual defaults are not established.
        BTreeSet::from([-1, 0, 1, 2, 3, 4])
    } else {
        wanted
    };
    let result = (|| {
        if wanted.is_empty() {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if wanted.len() > 32 || wanted.iter().any(|n| !(-1..=65536).contains(n)) {
            return Err(CollectionIssue::Limit);
        }
        if let Some(issue) = config.path_issues.get(KEY) {
            return Err(*issue);
        }
        let config_root = c
            .host
            .resolve_root(&paths.config)
            .unwrap_or_else(|_| paths.config.clone());
        let default_path = config_root.join("MangoHud/presets.conf");
        if explicit && !config.tool_paths.contains_key(KEY) {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        let path = config.tool_paths.get(KEY).unwrap_or(&default_path);
        let bytes = if explicit {
            c.bytes(path, Area::Tools, source.id()).map(Some)?
        } else {
            c.optional_bytes(path, Area::Tools, source.id())?
        };
        bytes
            .as_deref()
            .map(|bytes| parse(bytes, &wanted, source))
            .transpose()
    })();
    match result {
        Ok(Some(layers)) => config.pacing.extend(layers),
        Ok(None) => (),
        Err(issue) => {
            gap(&mut c.gaps, Area::Tools, source.id(), issue);
            config.pacing.push(Layer {
                source,
                origin: None,
                preset: None,
                selection: Selection::Candidate,
                declarations: Vec::new(),
                issue: Some(issue),
            });
        }
    }
}
