//! Single-account, version-scoped saved video declarations, not active graphics state.
use super::{
    adapters::{Collector, Configuration},
    formats,
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::SettingValue;
use std::collections::BTreeMap;

const SOURCE: &str = "cs2.saved_video";

pub(super) fn parse(bytes: &[u8]) -> Result<BTreeMap<String, SettingValue>, CollectionIssue> {
    let doc = formats::vdf_strict(bytes)?;
    let video = doc
        .get("video.cfg")
        .and_then(|v| v.as_object())
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if video.get("version").and_then(|v| v.as_str()) != Some("16") {
        return Err(CollectionIssue::UnknownVersion);
    }
    let mut result = BTreeMap::new();
    for (key, max) in [
        ("vendorid", 65535),
        ("deviceid", 65535),
        ("setting.defaultres", 65536),
        ("setting.defaultresheight", 65536),
        ("setting.fullscreen", 1),
        ("setting.mat_vsync", 1),
        ("setting.r_low_latency", 2),
        ("setting.refreshrate_numerator", 1_000_000),
        ("setting.refreshrate_denominator", 1_000_000),
    ] {
        if let Some(value) = video.get(key) {
            let number = value
                .as_str()
                .and_then(|s| s.parse::<i32>().ok())
                .filter(|n| (0..=max).contains(n))
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            result.insert(format!("cs2.saved.{key}"), SettingValue::Integer(number));
        }
    }
    Ok(result)
}

pub(super) fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
    let Some(spec) = super::tools::match_game_probe("cs2", game) else {
        return;
    };
    if game.instance.launcher == Launcher::Steam
        && spec
            .identifiers
            .steam
            .iter()
            .any(|id| id.to_string() == game.local_id)
    {
        let rel_cfg = spec
            .probes
            .steam_userdata_cfg
            .as_deref()
            .unwrap_or("730/local/cfg/cs2_video.txt");
        let result = (|| {
            let users = game.launcher_root.join("userdata");
            let accounts = c.host.list(&users)?;
            let numeric = |e: &&super::io::Entry| {
                !e.name.is_empty() && e.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
            };
            let accounts: Vec<_> = accounts.iter().filter(numeric).collect();
            let [account] = accounts.as_slice() else {
                return Err(CollectionIssue::Ambiguous);
            };
            if account.kind != Kind::Directory {
                return Err(CollectionIssue::UnsafePath);
            }
            let bytes = c.bytes(&users.join(&account.name).join(rel_cfg), Area::Game, SOURCE)?;
            let facts = parse(&bytes)?;
            let current = c.host.list(&users)?;
            let current: Vec<_> = current.iter().filter(numeric).collect();
            if !matches!(current.as_slice(), [entry] if entry.name == account.name && entry.kind == Kind::Directory)
            {
                return Err(CollectionIssue::Changed);
            }
            config.game_declarations.extend(facts);
            Ok(())
        })();
        if let Err(issue) = result {
            gap(&mut c.gaps, Area::Game, SOURCE, issue);
        }
        return;
    }

    for rel in &spec.probes.game_relative_cfgs {
        match c.optional_bytes(&game.installation.join(rel), Area::Game, SOURCE) {
            Ok(Some(bytes)) => match parse(&bytes) {
                Ok(facts) => {
                    config.game_declarations.extend(facts);
                    break;
                }
                Err(issue) => {
                    gap(&mut c.gaps, Area::Game, SOURCE, issue);
                    break;
                }
            },
            Ok(None) => {}
            Err(issue) => {
                gap(&mut c.gaps, Area::Game, SOURCE, issue);
                break;
            }
        }
    }
}
