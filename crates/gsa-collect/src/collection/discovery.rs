use super::{
    formats,
    io::{Host, MAX_CONFIG},
    model::*,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub struct Paths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
    pub sys: PathBuf,
    pub proc: PathBuf,
    pub share: PathBuf,
    pub etc: PathBuf,
}
impl Paths {
    pub fn environment() -> Result<Self, &'static str> {
        let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        if [&home, &config, &data].iter().any(|p| !p.is_absolute()) {
            return Err("HOME and XDG paths must be absolute");
        }
        Ok(Self {
            home,
            config,
            data,
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        })
    }
}
pub const INSTANCE_IDS: [&str; 13] = [
    "steam-native",
    "steam-flatpak",
    "steam-snap",
    "faugus-native",
    "faugus-flatpak",
    "lutris-native",
    "lutris-flatpak",
    "heroic-native",
    "heroic-flatpak",
    "bottles-native",
    "bottles-flatpak",
    "itch-native",
    "itch-flatpak",
];
pub type Policies = BTreeMap<String, IntegrationPolicy>;

pub(crate) fn document(
    host: &(impl Host + ?Sized),
    path: &Path,
    format: &str,
) -> Result<Value, CollectionIssue> {
    let data = host.read(path, MAX_CONFIG)?;
    match format {
        "vdf" => formats::vdf(&data.bytes),
        "yaml" => formats::yaml(&data.bytes),
        _ => formats::json(&data.bytes),
    }
}

pub(crate) fn steam_roots(paths: &Paths, installation: InstallationKind) -> Vec<PathBuf> {
    match installation {
        InstallationKind::Flatpak => {
            let base = paths.home.join(".var/app/com.valvesoftware.Steam");
            vec![
                base.join("data/Steam"),
                base.join("data/steam"),
                base.join(".local/share/Steam"),
                base.join(".local/share/steam"),
            ]
        }
        InstallationKind::Snap => {
            let base = paths.home.join("snap/steam/common");
            vec![
                base.join(".local/share/Steam"),
                base.join(".local/share/steam"),
                base.join(".steam/steam"),
            ]
        }
        InstallationKind::Native | InstallationKind::Manual => {
            let mut roots = Vec::new();
            if let Some(steam_dir) = std::env::var_os("STEAM_DIR").filter(|v| !v.is_empty()) {
                let p = PathBuf::from(steam_dir);
                if gsa_storage::physical_syntax(&p) {
                    roots.push(p);
                }
            }
            roots.extend([
                paths.data.join("Steam"),
                paths.home.join(".local/share/Steam"),
                paths.home.join(".local/share/steam"),
                paths.home.join(".steam/debian-installation"),
                paths.home.join(".steam/root"),
                paths.home.join(".steam/steam"),
            ]);
            roots
        }
    }
}

#[doc(hidden)]
pub fn discover(
    host: &impl Host,
    paths: &Paths,
    policies: &Policies,
) -> (Vec<Game>, DiscoveryReport) {
    let mut games = Vec::new();
    let mut instances = Vec::new();
    let mut gaps = Vec::new();
    for provider in crate::providers::all() {
        provider.discover(host, paths, policies, &mut games, &mut instances, &mut gaps);
    }
    games.sort_by(|a, b| a.key.cmp(&b.key));
    games.dedup_by(|a, b| a.key == b.key);
    if games.len() > 4096 {
        games.truncate(4096);
        gap(
            &mut gaps,
            Area::Discovery,
            "game_index",
            CollectionIssue::Limit,
        );
    }
    let support_tools = games
        .iter()
        .filter(|g| g.support_tool)
        .map(GameSummary::from)
        .collect();
    games.retain(|g| !g.support_tool);
    let report = DiscoveryReport {
        schema_version: gsa_core::model::SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: gsa_core::model::Tool::Gamesetupadvisor,
        tool_version: gsa_core::VERSION.into(),
        instances,
        games: games.iter().map(GameSummary::from).collect(),
        support_tools,
        coverage: gaps,
    };
    (games, report)
}

fn sanitize_shortcut_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(24));
    let mut prev_dash = false;
    for ch in raw.chars() {
        let mapped = if ch.is_ascii_alphanumeric() {
            prev_dash = false;
            ch.to_ascii_lowercase()
        } else if ch == '_' {
            prev_dash = false;
            '_'
        } else {
            if prev_dash || out.is_empty() {
                continue;
            }
            prev_dash = true;
            '-'
        };
        out.push(mapped);
        if out.len() >= 24 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push('x');
    }
    out
}

pub(crate) fn key(instance: &Instance, id: &str, path: &Path) -> String {
    let digest = format!(
        "{:x}",
        Sha256::digest([id.as_bytes(), path.as_os_str().as_encoded_bytes()].concat())
    );
    let public = if instance.launcher == Launcher::Steam {
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && id.len() <= 12 {
            format!("{id}-")
        } else if let Some(sc) = id.strip_prefix("shortcut:") {
            format!("shortcut-{}-", sanitize_shortcut_id(sc))
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    format!("{}-{public}{}", instance.id, &digest[..12])
}
pub(crate) struct Candidate<'a> {
    pub(crate) id: &'a str,
    pub(crate) name: &'a str,
    pub(crate) installation: PathBuf,
    pub(crate) executable: Option<PathBuf>,
    pub(crate) build: Option<String>,
}
pub(crate) fn add(
    games: &mut Vec<Game>,
    instance: &Instance,
    root: &Path,
    config: &Path,
    index: &Path,
    candidate: Candidate<'_>,
) -> Result<(), CollectionIssue> {
    let Candidate {
        id,
        name,
        installation,
        executable,
        build,
    } = candidate;
    if !gsa_storage::physical_syntax(&installation)
        || installation == Path::new("/")
        || id.is_empty()
        || id.len() > 256
        || games.len() >= 4096
        || executable
            .as_ref()
            .is_some_and(|p| !gsa_storage::physical_syntax(p) || !p.starts_with(&installation))
    {
        return Err(CollectionIssue::UnsafePath);
    }
    games.push(Game {
        key: key(instance, id, &installation),
        title: title(name),
        instance: instance.clone(),
        installation,
        launcher_root: root.into(),
        config_root: config.into(),
        index: index.into(),
        local_id: id.into(),
        executable,
        build,
        support_tool: false,
        library_index: None,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::ReadOnly;
    use std::fs;

    fn write_test_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn test_paths(home: &Path) -> Paths {
        Paths {
            home: home.to_path_buf(),
            config: home.join(".config"),
            data: home.join(".local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        }
    }

    #[test]
    fn heroic_discovers_all_four_stores_across_native_and_flatpak() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let native_heroic = home.join(".config/heroic");
        let flatpak_heroic = home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic");

        // Native: Legendary + GOG (title from library.json) + Nile (title from library.json) + Sideload
        write_test_file(
            &native_heroic,
            "legendaryConfig/legendary/installed.json",
            &format!(
                r#"{{"EpicOne":{{"title":"Epic One","install_path":"{}/games/epic","executable":"Game.exe","is_dlc":false}},"EpicDlc":{{"title":"Epic DLC","install_path":"{}/games/epic","is_dlc":true}}}}"#,
                home.display(),
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"1234567890","install_path":"{}/games/gog","executable":"GogGame.exe","platform":"windows","is_dlc":false}},{{"appName":"1234567891","install_path":"{}/games/gog","is_dlc":true}}]}}"#,
                home.display(),
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "gog_store/library.json",
            r#"{"games":[{"app_name":"1234567890","title":"GOG Library Title"}]}"#,
        );
        write_test_file(
            &native_heroic,
            "nile_config/installed.json",
            &format!(
                r#"[{{"id":"amzn1.adg.product.demo-1","path":"{}/games/nile"}}]"#,
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "nile_config/library.json",
            r#"[{"product":{"id":"amzn1.adg.product.demo-1","title":"Amazon Nile Title"}}]"#,
        );
        let h = home.display();
        write_test_file(
            &native_heroic,
            "sideload_apps/library.json",
            &format!(
                r#"{{"games":[
                    {{"app_name":"sl-win","title":"Sideload Win","install":{{"executable":"{h}/games/sl/Win.exe","platform":"windows"}},"is_installed":true}},
                    {{"app_name":"sl-uninstalled","title":"Uninstalled","install":{{"executable":"{h}/games/sl2/Game.exe","platform":"windows"}},"is_installed":false}},
                    {{"app_name":"sl-browser","title":"Browser App","install":{{"platform":"Browser"}},"is_installed":true}},
                    {{"app_name":"../bad","title":"Traversal","install":{{"executable":"{h}/games/sl/Win.exe","platform":"windows"}},"is_installed":true}}
                ]}}"#,
            ),
        );

        // Flatpak: GOG + Sideload with folder_name
        write_test_file(
            &flatpak_heroic,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"99887766","title":"Flatpak GOG","install_path":"{}/games/fp-gog","platform":"linux"}}]}}"#,
                home.display()
            ),
        );
        write_test_file(
            &flatpak_heroic,
            "sideload_apps/library.json",
            &format!(
                r#"{{"games":[{{"app_name":"fp-sl","title":"Flatpak Sideload","folder_name":"{}/games/fp-sl","install":{{"executable":"bin/app","platform":"linux"}},"is_installed":true}}]}}"#,
                home.display()
            ),
        );

        let policies: Policies = [
            ("heroic-native".into(), IntegrationPolicy::Enabled),
            ("heroic-flatpak".into(), IntegrationPolicy::Enabled),
        ]
        .into_iter()
        .collect();
        let (games, report) = discover(&ReadOnly::new(None), &test_paths(home), &policies);

        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(games.len(), 6, "titles={titles:?}");
        assert!(titles.contains(&"Epic One"));
        assert!(titles.contains(&"GOG Library Title"));
        assert!(titles.contains(&"Amazon Nile Title"));
        assert!(titles.contains(&"Sideload Win"));
        assert!(titles.contains(&"Flatpak GOG"));
        assert!(titles.contains(&"Flatpak Sideload"));
        assert!(
            report
                .coverage
                .iter()
                .any(|g| g.source == "heroic.game" && g.issue == CollectionIssue::UnsafePath)
        );
        assert!(
            !report
                .coverage
                .iter()
                .any(|g| g.issue == CollectionIssue::Missing)
        );
    }

    #[test]
    fn heroic_corrupt_store_does_not_block_valid_sibling_stores() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let heroic_dir = home.join(".config/heroic");
        write_test_file(&heroic_dir, "gog_store/installed.json", "{not valid json");
        write_test_file(
            &heroic_dir,
            "nile_config/nile/installed.json",
            &format!(
                r#"[{{"id":"nile-fallback-1","title":"Nile Fallback","path":"{}/games/nile-fb"}}]"#,
                home.display()
            ),
        );
        let policies: Policies = [("heroic-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let (games, report) = discover(&ReadOnly::new(None), &test_paths(home), &policies);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Nile Fallback");
        assert!(
            report
                .coverage
                .iter()
                .any(|g| g.source == "heroic.gog" && g.issue == CollectionIssue::UnsupportedFormat)
        );
    }

    #[test]
    fn steam_shortcut_keys_preserve_shortcut_prefix_and_satisfy_game_id() {
        let path = Path::new("/games/non-steam");
        for inst_id in ["steam-native", "steam-flatpak", "steam-snap"] {
            let instance = Instance {
                id: inst_id.into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "keyvalues".into(),
            };
            for (local_id, expected_mid) in [
                ("shortcut:314159265", "-shortcut-314159265-"),
                ("shortcut:idx-0", "-shortcut-idx-0-"),
                ("shortcut:Slot Name/1!", "-shortcut-slot-name-1-"),
                ("shortcut:", "-shortcut-x-"),
                ("shortcut:---", "-shortcut-x-"),
                (
                    "shortcut:very_long_slot_name_exceeding_twenty_four_chars",
                    "-shortcut-very_long_slot_name_exce-",
                ),
            ] {
                let k = key(&instance, local_id, path);
                assert!(
                    k.contains(expected_mid),
                    "key {k} for {local_id} should contain {expected_mid}"
                );
                assert!(k.len() <= 64, "key {k} exceeds 64 bytes: {}", k.len());
                assert!(
                    gsa_core::model::GameId::try_from(k.clone()).is_ok(),
                    "key {k} must be a valid GameId"
                );
                assert!(
                    gsa_launch::launch_profile::validate_profile_id(&k).is_ok(),
                    "key {k} must be a valid launch profile id"
                );
            }
        }
    }
}
