//! Narrow saved-setting projection. Binary cfgs and account identifiers are never exported.
use super::{
    adapters::{Collector, Configuration},
    formats,
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::*;

const SOURCE: &str = "space_marine_2.platform_user_settings";

pub(super) fn parse(bytes: &[u8]) -> Result<Option<bool>, CollectionIssue> {
    let doc = formats::json(bytes)?;
    let video = doc
        .get("PlatformUserSettings")
        .and_then(|s| s.get("Video"))
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if video.get("json_version").and_then(|v| v.as_u64()) != Some(2) {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let Some(flag) = video.get("frameGenerationRef").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    if flag.get("json_version").and_then(|v| v.as_u64()) != Some(1) {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    flag.get("flag")
        .and_then(|v| v.as_bool())
        .map(Some)
        .ok_or(CollectionIssue::UnsupportedFormat)
}

pub(super) fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
    let Some(spec) = super::tools::match_game_probe("space_marine_2", game) else {
        return;
    };
    if config.native_scope() {
        return;
    }
    let storage_rel = spec
        .probes
        .prefix_appdata_user_cfg
        .as_deref()
        .unwrap_or("Saber/Space Marine 2/storage/user");
    let cfg_suffix = spec
        .probes
        .user_cfg_suffix
        .as_deref()
        .unwrap_or("MainLocal/config/platform_usr_settings.cfg");
    let result = (|| {
        let prefix = config.prefix.as_ref().ok_or(CollectionIssue::Missing)?;
        let prefix = c.host.resolve_root(prefix)?;
        let steam_users = prefix
            .join("drive_c/users/steamuser/AppData/Local")
            .join(storage_rel);
        let users =
            if game.instance.launcher == Launcher::Steam || c.host.list(&steam_users).is_ok() {
                steam_users
            } else {
                let users_dir = prefix.join("drive_c/users");
                let mut matched = None;
                if let Ok(profiles) = c.host.list(&users_dir) {
                    for user in profiles
                        .into_iter()
                        .filter(|e| e.kind == Kind::Directory && e.name != "Public")
                        .take(8)
                    {
                        let candidate = users_dir
                            .join(&user.name)
                            .join("AppData/Local")
                            .join(storage_rel);
                        if c.host.list(&candidate).is_ok() {
                            if matched.is_some() {
                                return Err(CollectionIssue::Ambiguous);
                            }
                            matched = Some(candidate);
                        }
                    }
                }
                matched.unwrap_or(steam_users)
            };
        let entries = c.host.list(&users)?;
        let accounts: Vec<_> = entries
            .iter()
            .filter(|e| {
                !e.name.is_empty() && e.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
            })
            .collect();
        let [account] = accounts.as_slice() else {
            return Err(CollectionIssue::Ambiguous);
        };
        if account.kind != Kind::Directory {
            return Err(CollectionIssue::UnsafePath);
        }
        let path = users.join(&account.name).join(cfg_suffix);
        let bytes = c.bytes(&path, Area::Game, SOURCE)?;
        let enabled = parse(&bytes)?;
        // Account membership is part of the selection basis; detect changes before using it.
        let current = c.host.list(&users)?;
        let current: Vec<_> = current
            .iter()
            .filter(|e| {
                !e.name.is_empty() && e.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
            })
            .collect();
        if !matches!(current.as_slice(), [entry] if entry.name == account.name && entry.kind == Kind::Directory)
        {
            return Err(CollectionIssue::Changed);
        }
        if let Some(enabled) = enabled {
            config.profile.features.saved_frame_generation_enabled = Some(Fact {
                value: Some(enabled),
                origin: Origin::GameConfig,
                kind: FactKind::Configured,
            });
            config.game_declarations.insert(
                "space_marine_2.saved.frame_generation_enabled".into(),
                SettingValue::Boolean(enabled),
            );
        }
        Ok(())
    })();
    if let Err(issue) = result {
        gap(&mut c.gaps, Area::Game, SOURCE, issue);
    }
}
