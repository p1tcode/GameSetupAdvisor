//! Bounded, read-only inspection of Flatpak sandbox metadata and user/system overrides.
//! Never exports raw filesystem paths or Flatpak application IDs into reports.
use super::{
    adapters::{Collector, Configuration},
    discovery::Paths,
    io::Host,
    model::*,
};
use gsa_core::model::FactKind;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_OVERRIDE_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FlatpakOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_device_all: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_wayland_socket: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_dir_accessible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mangohud_configfile_accessible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dxvk_config_file_accessible: Option<bool>,
}

pub(crate) fn flatpak_app_id(launcher: Launcher) -> Option<&'static str> {
    match launcher {
        Launcher::Steam => Some("com.valvesoftware.Steam"),
        Launcher::Lutris => Some("net.lutris.Lutris"),
        Launcher::Heroic => Some("com.heroicgameslauncher.hgl"),
        Launcher::Bottles => Some("com.usebottles.bottles"),
        Launcher::Faugus => Some("io.github.Faugus.faugus-launcher"),
        Launcher::Itch => Some("io.itch.itch"),
        Launcher::Manual => None,
    }
}

#[derive(Clone, Debug, Default)]
struct ContextPermissions {
    device_all: bool,
    wayland_socket: bool,
    filesystems: Vec<String>,
}

fn parse_context_layer(text: &str, perms: &mut ContextPermissions) {
    let mut in_context = false;
    for raw_line in text.lines().take(2048) {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_context = line[1..line.len() - 1]
                .trim()
                .eq_ignore_ascii_case("Context");
            continue;
        }
        if !in_context {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let entries = v
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(256);
        match key.as_str() {
            "devices" => {
                for entry in entries {
                    if entry == "all" {
                        perms.device_all = true;
                    } else if entry == "!all" {
                        perms.device_all = false;
                    }
                }
            }
            "sockets" => {
                for entry in entries {
                    if entry == "wayland" {
                        perms.wayland_socket = true;
                    } else if entry == "!wayland" {
                        perms.wayland_socket = false;
                    }
                }
            }
            "filesystems" => {
                for entry in entries {
                    if perms.filesystems.len() < 512 {
                        perms.filesystems.push(entry.to_owned());
                    }
                }
            }
            _ => {}
        }
    }
}

fn strip_fs_mode(token: &str) -> &str {
    for suffix in [":ro", ":rw", ":create"] {
        if let Some(base) = token.strip_suffix(suffix) {
            return base;
        }
    }
    token
}

fn rule_matches_path(rule: &str, target: &Path, paths: &Paths) -> bool {
    let base = strip_fs_mode(rule);
    if base.is_empty() {
        return false;
    }
    if matches!(base, "host" | "host-os") {
        return target.is_absolute();
    }
    if matches!(base, "home" | "~") {
        return target.starts_with(&paths.home);
    }
    if let Some(rel) = base.strip_prefix("~/") {
        return !rel.contains("..") && target.starts_with(paths.home.join(rel));
    }
    if base == "xdg-config" {
        return target.starts_with(&paths.config);
    }
    if let Some(rel) = base.strip_prefix("xdg-config/") {
        return !rel.contains("..") && target.starts_with(paths.config.join(rel));
    }
    if base == "xdg-data" {
        return target.starts_with(&paths.data);
    }
    if let Some(rel) = base.strip_prefix("xdg-data/") {
        return !rel.contains("..") && target.starts_with(paths.data.join(rel));
    }
    if base == "xdg-cache" {
        return target.starts_with(paths.home.join(".cache"));
    }
    if let Some(rel) = base.strip_prefix("xdg-cache/") {
        return !rel.contains("..") && target.starts_with(paths.home.join(".cache").join(rel));
    }
    if base.starts_with('/') {
        let rule_path = Path::new(base);
        return gsa_storage::physical_syntax(rule_path) && target.starts_with(rule_path);
    }
    false
}

fn is_path_accessible(
    target: &Path,
    perms: &ContextPermissions,
    app_var_dir: &Path,
    paths: &Paths,
) -> bool {
    if target.starts_with(app_var_dir) {
        return true;
    }
    let mut allowed = false;
    for rule in &perms.filesystems {
        if let Some(negated) = rule.strip_prefix('!') {
            if rule_matches_path(negated, target, paths) {
                allowed = false;
            }
        } else if rule_matches_path(rule, target, paths) {
            allowed = true;
        }
    }
    allowed
}

pub(crate) fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &Configuration,
) -> Option<FlatpakOverrides> {
    if game.instance.installation != InstallationKind::Flatpak {
        return None;
    }
    let app_id = flatpak_app_id(game.instance.launcher)?;
    let candidates = [
        PathBuf::from(format!(
            "/var/lib/flatpak/app/{app_id}/current/active/metadata"
        )),
        paths
            .data
            .join(format!("flatpak/app/{app_id}/current/active/metadata")),
        paths.etc.join("flatpak/overrides/global"),
        paths.etc.join(format!("flatpak/overrides/{app_id}")),
        PathBuf::from("/var/lib/flatpak/overrides/global"),
        PathBuf::from(format!("/var/lib/flatpak/overrides/{app_id}")),
        paths.data.join("flatpak/overrides/global"),
        paths.data.join(format!("flatpak/overrides/{app_id}")),
    ];

    let mut perms = ContextPermissions::default();
    let mut any_read = false;
    for path in candidates {
        let resolved = match c.host.resolve_root(&path) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(&mut c.gaps, Area::System, "flatpak.overrides", issue);
                continue;
            }
        };
        match c.host.read(&resolved, MAX_OVERRIDE_BYTES) {
            Ok(data) => {
                let Ok(text) = std::str::from_utf8(&data.bytes) else {
                    gap(
                        &mut c.gaps,
                        Area::System,
                        "flatpak.overrides",
                        CollectionIssue::UnsupportedFormat,
                    );
                    continue;
                };
                any_read = true;
                parse_context_layer(text, &mut perms);
                c.observations.push(Observation {
                    source: "flatpak.overrides".into(),
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(data.hash),
                });
            }
            Err(CollectionIssue::Missing) => {}
            Err(issue) => {
                gap(&mut c.gaps, Area::System, "flatpak.overrides", issue);
            }
        }
    }

    if !any_read {
        return None;
    }

    let app_var_dir = paths.home.join(".var/app").join(app_id);
    let game_dir_accessible = Some(is_path_accessible(
        &game.installation,
        &perms,
        &app_var_dir,
        paths,
    ));
    let mangohud_configfile_accessible = config
        .tool_paths
        .get("MANGOHUD_CONFIGFILE")
        .map(|p| is_path_accessible(p, &perms, &app_var_dir, paths));
    let dxvk_config_file_accessible = config
        .tool_paths
        .get("DXVK_CONFIG_FILE")
        .map(|p| is_path_accessible(p, &perms, &app_var_dir, paths));

    Some(FlatpakOverrides {
        has_device_all: Some(perms.device_all),
        has_wayland_socket: Some(perms.wayland_socket),
        game_dir_accessible,
        mangohud_configfile_accessible,
        dxvk_config_file_accessible,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::test_fixtures::{Memory, paths};
    use std::collections::BTreeMap;

    fn flatpak_steam_game(install_dir: &Path) -> Game {
        Game {
            key: "steam-flatpak-123".into(),
            title: "Test".into(),
            instance: Instance {
                id: "steam-flatpak".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Flatpak,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-keyvalues1-subset".into(),
            },
            installation: install_dir.to_path_buf(),
            launcher_root: PathBuf::from(
                "/fixture/home/.var/app/com.valvesoftware.Steam/data/Steam",
            ),
            config_root: PathBuf::from("/fixture/home/.var/app/com.valvesoftware.Steam/data/Steam"),
            index: PathBuf::from(
                "/fixture/home/.var/app/com.valvesoftware.Steam/data/Steam/steamapps/appmanifest_123.acf",
            ),
            local_id: "123".into(),
            executable: None,
            build: None,
            support_tool: false,
            library_index: None,
        }
    }

    #[test]
    fn detects_missing_device_all_wayland_and_filesystems_and_respects_overrides() {
        let mut host = Memory::default();
        let p = paths();
        host.put(
            "/var/lib/flatpak/app/com.valvesoftware.Steam/current/active/metadata",
            "[Context]\nshared=network;ipc;\nsockets=x11;pulseaudio;\ndevices=dri;\nfilesystems=xdg-music:ro;\n",
        );
        host.put(
            p.data.join("flatpak/overrides/com.valvesoftware.Steam"),
            "[Context]\nfilesystems=/mnt/games;xdg-config/MangoHud:ro;\n",
        );

        let game = flatpak_steam_game(Path::new("/mnt/other_drive/Games/MyGame"));
        let mut cfg = Configuration::default();
        cfg.tool_paths.insert(
            "MANGOHUD_CONFIGFILE".into(),
            p.config.join("MangoHud/MangoHud.conf"),
        );
        cfg.tool_paths.insert(
            "DXVK_CONFIG_FILE".into(),
            PathBuf::from("/mnt/other_drive/dxvk.conf"),
        );

        let mut c = Collector::with_paths(&host, &p, &game.key);
        let res = collect(&mut c, &p, &game, &cfg).expect("overrides collected");
        assert_eq!(res.has_device_all, Some(false));
        assert_eq!(res.has_wayland_socket, Some(false));
        assert_eq!(res.game_dir_accessible, Some(false));
        assert_eq!(res.mangohud_configfile_accessible, Some(true));
        assert_eq!(res.dxvk_config_file_accessible, Some(false));

        // Now add user global override granting device=all, wayland, and !host then /mnt/other_drive
        host.put(
            p.data.join("flatpak/overrides/global"),
            "[Context]\ndevices=all;\nsockets=wayland;\nfilesystems=/mnt/other_drive;\n",
        );
        let mut c2 = Collector::with_paths(&host, &p, &game.key);
        let res2 = collect(&mut c2, &p, &game, &cfg).expect("overrides collected");
        assert_eq!(res2.has_device_all, Some(true));
        assert_eq!(res2.has_wayland_socket, Some(true));
        assert_eq!(res2.game_dir_accessible, Some(true));
        assert_eq!(res2.dxvk_config_file_accessible, Some(true));

        // Ensure zero raw paths leak in serialized output
        let json = serde_json::to_string(&res2).unwrap();
        assert!(!json.contains("other_drive"));
        assert!(!json.contains("com.valvesoftware"));
        assert!(!json.contains("MangoHud"));

        // Verify backward-compatible deserialization of empty JSON
        let empty: FlatpakOverrides = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, FlatpakOverrides::default());
        let _ = BTreeMap::<String, String>::new();
    }

    #[test]
    fn readonly_host_resolves_flatpak_ostree_symlinks() {
        use super::super::io::ReadOnly;
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let data = root.join("data");
        let etc = root.join("etc");

        // Ostree layout: data/flatpak/app/com.valvesoftware.Steam/current -> v1,
        // v1/active -> commit_abc, commit_abc/metadata (regular file).
        let app_dir = data.join("flatpak/app/com.valvesoftware.Steam");
        let commit_dir = app_dir.join("v1/commit_abc");
        std::fs::create_dir_all(&commit_dir).unwrap();
        std::fs::write(
            commit_dir.join("metadata"),
            "[Context]\nshared=network;ipc;\nsockets=x11;pulseaudio;\nfilesystems=xdg-music;\n",
        )
        .unwrap();
        symlink("commit_abc", app_dir.join("v1/active")).unwrap();
        symlink("v1", app_dir.join("current")).unwrap();

        let paths = Paths {
            home: root.join("home"),
            config: root.join("config"),
            data,
            sys: root.join("sys"),
            proc: root.join("proc"),
            share: root.join("share"),
            etc,
        };
        let host = ReadOnly::new(None);
        let game = flatpak_steam_game(&root.join("games/Test"));
        let cfg = Configuration::default();
        let mut c = Collector::with_paths(&host, &paths, &game.key);
        let res = collect(&mut c, &paths, &game, &cfg).expect("ostree symlink metadata collected");
        assert_eq!(res.has_device_all, Some(false));
        assert_eq!(res.has_wayland_socket, Some(false));
        assert_eq!(res.game_dir_accessible, Some(false));
    }
}
