//! Pluggable `LauncherProvider` registry across discovery, config collection,
//! and artwork resolution.

pub mod bottles;
pub mod faugus;
pub mod heroic;
pub mod itch;
pub mod lutris;
pub mod steam;

use crate::collection::{
    adapters::{Collector, Configuration},
    discovery::{Paths, Policies},
    host_snapshot::HostSnapshot,
    io::Host,
    model::*,
};
#[cfg(any(feature = "desktop", test))]
use std::path::Path;
#[cfg(feature = "desktop")]
use std::path::PathBuf;

/// Contract implemented by each supported game launcher backend.
pub trait LauncherProvider: Sync {
    /// Launcher enum variant handled by this provider.
    fn launcher(&self) -> Launcher;

    /// Discover installed games and launcher instance metadata for this provider.
    fn discover(
        &self,
        host: &dyn Host,
        paths: &Paths,
        policies: &Policies,
        games: &mut Vec<Game>,
        instances: &mut Vec<Instance>,
        gaps: &mut Vec<Gap>,
    );

    /// Collect saved configuration, launch chain, runner, and prefix details for `game`.
    fn collect_config<'a>(
        &self,
        c: &mut Collector<'a, dyn Host + 'a>,
        paths: &Paths,
        game: &Game,
        config: &mut Configuration,
        snapshot: Option<&HostSnapshot>,
    ) -> Result<(), CollectionIssue>;

    /// Return candidate cover artwork paths in preference order for `game`.
    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf>;

    /// Return candidate landscape banner artwork paths in preference order,
    /// falling back to portrait cover artwork when no dedicated banner exists.
    #[cfg(feature = "desktop")]
    fn banner_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        self.artwork_candidates(host, root, id)
    }
}

static STEAM_PROVIDER: steam::SteamProvider = steam::SteamProvider;
static FAUGUS_PROVIDER: faugus::FaugusProvider = faugus::FaugusProvider;
static LUTRIS_PROVIDER: lutris::LutrisProvider = lutris::LutrisProvider;
static HEROIC_PROVIDER: heroic::HeroicProvider = heroic::HeroicProvider;
static BOTTLES_PROVIDER: bottles::BottlesProvider = bottles::BottlesProvider;
static ITCH_PROVIDER: itch::ItchProvider = itch::ItchProvider;

const PROVIDERS: [&'static dyn LauncherProvider; 6] = [
    &STEAM_PROVIDER,
    &FAUGUS_PROVIDER,
    &LUTRIS_PROVIDER,
    &HEROIC_PROVIDER,
    &BOTTLES_PROVIDER,
    &ITCH_PROVIDER,
];

/// Return all registered launcher providers in deterministic discovery order.
pub fn all() -> &'static [&'static dyn LauncherProvider] {
    &PROVIDERS
}

/// Look up the provider responsible for `launcher` (`None` for `Launcher::Manual`).
pub fn for_launcher(launcher: Launcher) -> Option<&'static dyn LauncherProvider> {
    PROVIDERS.iter().copied().find(|p| p.launcher() == launcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{INSTANCE_IDS, adapters::collect, discovery, io::ReadOnly};
    use gsa_core::model::{EnvironmentKey, SettingValue};
    use std::fs;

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

    fn write_file(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn push_b_str(buf: &mut Vec<u8>, key: &str, val: &str) {
        buf.push(0x01);
        buf.extend_from_slice(key.as_bytes());
        buf.push(0);
        buf.extend_from_slice(val.as_bytes());
        buf.push(0);
    }

    fn push_b_u32(buf: &mut Vec<u8>, key: &str, val: u32) {
        buf.push(0x02);
        buf.extend_from_slice(key.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&val.to_le_bytes());
    }

    #[test]
    fn providers_discover_snap_steam_shortcuts_bottles_and_itch() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let paths = test_paths(home);
        let host = ReadOnly::new(None);

        // 1. Snap Steam appmanifest + shortcuts.vdf
        let snap_steam = home.join("snap/steam/common/.local/share/Steam");
        write_file(
            &snap_steam.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                snap_steam.display()
            )
            .as_bytes(),
        );
        let snap_game = home.join("games/snap_game");
        fs::create_dir_all(&snap_game).unwrap();
        write_file(
            &snap_steam.join("steamapps/appmanifest_730.acf"),
            b"\"AppState\" { \"appid\" \"730\" \"name\" \"Counter-Strike 2\" \"installdir\" \"cs2\" \"StateFlags\" \"4\" }",
        );
        fs::create_dir_all(snap_steam.join("steamapps/common/cs2")).unwrap();

        let mut sc = Vec::new();
        sc.push(0x00);
        sc.extend_from_slice(b"shortcuts\0");
        sc.push(0x00);
        sc.extend_from_slice(b"0\0");
        push_b_u32(&mut sc, "appid", 0x9988_7766);
        push_b_str(&mut sc, "AppName", "Non-Steam Shortcut");
        let sc_exe = home.join("games/shortcut/game.exe");
        write_file(&sc_exe, b"MZ");
        push_b_str(&mut sc, "Exe", &format!("\"{}\"", sc_exe.display()));
        push_b_str(
            &mut sc,
            "StartDir",
            &home.join("games/shortcut").display().to_string(),
        );
        push_b_str(
            &mut sc,
            "LaunchOptions",
            "PROTON_USE_WINED3D=1 gamemoderun %command%",
        );
        sc.push(0x08);
        sc.push(0x08);
        sc.push(0x08);
        write_file(&snap_steam.join("userdata/1001/config/shortcuts.vdf"), &sc);

        // 2. Native + Flatpak Bottles
        let bottle_exe = home.join("games/bottle_game/app.exe");
        write_file(&bottle_exe, b"MZ");
        let native_bottle = home.join(".local/share/bottles/bottles/Gaming");
        write_file(
            &native_bottle.join("bottle.yml"),
            format!(
                concat!(
                    "Name: Gaming\n",
                    "Runner: soda-9.0-1\n",
                    "Environment: Gaming\n",
                    "Parameters:\n",
                    "  dxvk: true\n",
                    "  vkd3d: true\n",
                    "  gamemode: true\n",
                    "  mangohud: false\n",
                    "Environment_Variables:\n",
                    "  MANGOHUD_CONFIG: fps\n",
                    "  PROTON_USE_WINED3D: '1'\n",
                    "External_Programs:\n",
                    "  prog1:\n",
                    "    id: prog1\n",
                    "    name: My Bottle Game\n",
                    "    path: {}\n",
                    "    arguments: -dx12\n",
                ),
                bottle_exe.display()
            )
            .as_bytes(),
        );
        let fp_exe = home.join("games/fp_bottle/game.exe");
        write_file(&fp_exe, b"MZ");
        write_file(
            &home.join(".var/app/com.usebottles.bottles/data/bottles/bottles/FPBottle/bottle.yml"),
            format!(
                "Name: FPBottle\nRunner: wine-ge\nExternal_Programs:\n  p2:\n    id: p2\n    name: Flatpak Bottle Game\n    path: {}\n",
                fp_exe.display()
            )
            .as_bytes(),
        );

        // 3. itch.io manifest fallback
        let itch_dir = home.join("itch/my-indie");
        let itch_exe = itch_dir.join("game.x86_64");
        write_file(&itch_exe, b"\x7fELF");
        write_file(
            &home.join(".config/itch/apps/cave-1.json"),
            format!(
                r#"{{"id":"cave-1","title":"Indie Cave","install_path":"{}","executable":"game.x86_64"}}"#,
                itch_dir.display()
            )
            .as_bytes(),
        );

        let policies: discovery::Policies = INSTANCE_IDS
            .iter()
            .map(|id| ((*id).to_owned(), IntegrationPolicy::Enabled))
            .collect();
        let (games, report) = discovery::discover(&host, &paths, &policies);
        assert_eq!(report.instances.len(), INSTANCE_IDS.len());

        let snap_cs2 = games
            .iter()
            .find(|g| g.instance.id == "steam-snap" && g.local_id == "730")
            .expect("Snap Steam game discovered");
        assert_eq!(snap_cs2.instance.installation, InstallationKind::Snap);

        let shortcut = games
            .iter()
            .find(|g| g.title == "Non-Steam Shortcut")
            .expect("Steam shortcuts.vdf game discovered");
        assert_eq!(shortcut.steam_app_id(), None);
        let sc_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &shortcut.key),
            &paths,
            shortcut,
        );
        assert_eq!(
            sc_cfg.tools.get("gamemode.launcher_requested"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            sc_cfg
                .sources
                .get(&EnvironmentKey::UseWined3d)
                .map(String::as_str),
            Some("steam.shortcuts_launch_options")
        );

        let bottle = games
            .iter()
            .find(|g| g.instance.id == "bottles-native" && g.title == "My Bottle Game")
            .expect("Native Bottles game discovered");
        assert_eq!(bottle.instance.launcher, Launcher::Bottles);
        let bottle_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &bottle.key),
            &paths,
            bottle,
        );
        assert_eq!(bottle_cfg.prefix.as_deref(), Some(native_bottle.as_path()));
        assert_eq!(
            bottle_cfg.tools.get("bottles.dxvk"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            bottle_cfg.tools.get("bottles.vkd3d"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            bottle_cfg
                .tool_environment
                .get("MANGOHUD_CONFIG")
                .map(String::as_str),
            Some("fps")
        );
        assert!(
            bottle_cfg
                .environment_layers
                .iter()
                .any(|l| l.source == crate::collection::environment::Source::BottlesEnvironment)
        );

        assert!(
            games
                .iter()
                .any(|g| g.instance.id == "bottles-flatpak" && g.title == "Flatpak Bottle Game")
        );

        let itch_game = games
            .iter()
            .find(|g| g.instance.id == "itch-native" && g.title == "Indie Cave")
            .expect("itch.io game discovered");
        assert_eq!(itch_game.instance.launcher, Launcher::Itch);
        let itch_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &itch_game.key),
            &paths,
            itch_game,
        );
        assert_eq!(itch_cfg.execution.platform, LaunchPlatform::NativeLinux);
    }

    #[test]
    fn collects_heroic_fps_limit_lutris_gamescope_wine_toggles_bottles_config_and_steam_shortcut_global_mapping()
     {
        use crate::collection::gamescope::GamescopeLimitKind;
        use crate::collection::launcher_config::{
            ControlSource, EnvironmentOrder, LauncherControl,
        };
        use crate::collection::proton_config::Key as PKey;

        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let paths = test_paths(home);
        let host = ReadOnly::new(None);

        // 1. Heroic Gamescope fpsLimit -> RefreshDivisor (--framerate-limit)
        write_file(
            &home.join(".config/heroic/config.json"),
            br#"{"version":"v0","defaultSettings":{}}"#,
        );
        write_file(
            &home.join(".config/heroic/gog_store/installed.json"),
            format!(
                r#"{{"installed":[{{"appName":"9001","title":"Heroic GS","install_path":"{}/games/hgs","executable":"game.exe","platform":"windows","is_dlc":false}}]}}"#,
                home.display()
            )
            .as_bytes(),
        );
        write_file(
            &home.join(".config/heroic/GamesConfig/9001.json"),
            br#"{"version":"v0","9001":{"gamescope":{"enable":true,"enableLimiter":true,"fpsLimit":90,"r":144}}}"#,
        );

        // 2. Lutris gamescope_* + wine toggles (esync/fsync/nvapi/eac/battleye/wayland/hdr)
        let lutris_exe = home.join("games/lutris_gs/game.exe");
        write_file(&lutris_exe, b"MZ");
        write_file(
            &home.join(".config/lutris/games/lutris-gs-1700000000.yml"),
            format!(
                concat!(
                    "name: Lutris GS\n",
                    "runner: wine\n",
                    "game:\n",
                    "  exe: {}\n",
                    "system:\n",
                    "  gamescope: true\n",
                    "  gamescope_output_res: 2560x1440\n",
                    "  gamescope_game_res: 1920x1080\n",
                    "  gamescope_fps_limiter: '120'\n",
                    "  gamescope_hdr: true\n",
                    "wine:\n",
                    "  version: GE-Proton9-27\n",
                    "  esync: false\n",
                    "  fsync: false\n",
                    "  nvapi: false\n",
                    "  eac: false\n",
                    "  battleye: true\n",
                    "  wayland: true\n",
                    "  hdr: true\n",
                ),
                lutris_exe.display()
            )
            .as_bytes(),
        );

        // 3. Bottles launcher_configuration, ntsync, Arch: win32
        let bottle_exe = home.join("games/b32/game.exe");
        write_file(&bottle_exe, b"MZ");
        write_file(
            &home.join(".local/share/bottles/bottles/Win32Bottle/bottle.yml"),
            format!(
                concat!(
                    "Name: Win32Bottle\n",
                    "Arch: win32\n",
                    "Runner: soda-9.0-1\n",
                    "Parameters:\n",
                    "  sync: ntsync\n",
                    "  gamemode: true\n",
                    "  mangohud: true\n",
                    "  gamescope: false\n",
                    "External_Programs:\n",
                    "  p1:\n",
                    "    id: p1\n",
                    "    name: Win32 Bottle Game\n",
                    "    path: {}\n",
                ),
                bottle_exe.display()
            )
            .as_bytes(),
        );

        // 4. Steam non-Steam shortcut falling back to compattoolmapping["0"]
        let steam_root = home.join(".local/share/Steam");
        write_file(
            &steam_root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                steam_root.display()
            )
            .as_bytes(),
        );
        let sc_exe = home.join("games/sc_global/app.exe");
        write_file(&sc_exe, b"MZ");
        let mut sc = Vec::new();
        sc.push(0x00);
        sc.extend_from_slice(b"shortcuts\0");
        sc.push(0x00);
        sc.extend_from_slice(b"0\0");
        push_b_u32(&mut sc, "appid", 0x8123_4567);
        push_b_str(&mut sc, "AppName", "Shortcut Global Mapping");
        push_b_str(&mut sc, "Exe", &format!("\"{}\"", sc_exe.display()));
        push_b_str(
            &mut sc,
            "StartDir",
            &home.join("games/sc_global").display().to_string(),
        );
        sc.push(0x08);
        sc.push(0x08);
        sc.push(0x08);
        write_file(&steam_root.join("userdata/1001/config/shortcuts.vdf"), &sc);
        write_file(
            &steam_root.join("config/config.vdf"),
            b"\"InstallConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"CompatToolMapping\" { \"0\" { \"name\" \"proton_experimental\" } } } } } }",
        );

        let policies: discovery::Policies = INSTANCE_IDS
            .iter()
            .map(|id| ((*id).to_owned(), IntegrationPolicy::Enabled))
            .collect();
        let (games, _) = discovery::discover(&host, &paths, &policies);

        let h_game = games
            .iter()
            .find(|g| g.instance.id == "heroic-native" && g.local_id == "9001")
            .unwrap();
        let h_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &h_game.key),
            &paths,
            h_game,
        );
        assert!(h_cfg.chain.gamescope.iter().any(|gs| {
            gs.limits
                .iter()
                .any(|l| l.kind == GamescopeLimitKind::RefreshDivisor && l.value == 90)
        }));

        let l_game = games
            .iter()
            .find(|g| g.instance.id == "lutris-native")
            .unwrap();
        let l_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &l_game.key),
            &paths,
            l_game,
        );
        assert_eq!(l_cfg.chain.gamescope.len(), 1);
        let gs = &l_cfg.chain.gamescope[0];
        assert!(
            gs.limits
                .iter()
                .any(|l| { l.kind == GamescopeLimitKind::RefreshDivisor && l.value == 120 })
        );
        assert!(gs.flags.contains(&"--hdr-enabled".to_owned()));
        assert!(gs.flags.contains(&"-W".to_owned()) && gs.flags.contains(&"2560".to_owned()));
        assert!(gs.flags.contains(&"-w".to_owned()) && gs.flags.contains(&"1920".to_owned()));
        for (key, expected) in [
            ("lutris.wine.esync", false),
            ("lutris.wine.fsync", false),
            ("lutris.wine.nvapi", false),
            ("lutris.wine.eac", false),
            ("lutris.wine.battleye", true),
            ("lutris.wine.wayland", true),
            ("lutris.wine.hdr", true),
        ] {
            assert_eq!(
                l_cfg.tools.get(key),
                Some(&SettingValue::Boolean(expected)),
                "{key}"
            );
        }
        for pk in [
            PKey::NoEsync,
            PKey::NoFsync,
            PKey::EnableWayland,
            PKey::EnableHdr,
        ] {
            assert!(
                l_cfg
                    .proton_configuration
                    .iter()
                    .any(|d| d.key == pk && d.value.as_deref() == Some("1")),
                "expected {pk:?}=1"
            );
        }

        let b_game = games
            .iter()
            .find(|g| g.instance.id == "bottles-native")
            .unwrap();
        let b_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &b_game.key),
            &paths,
            b_game,
        );
        let lc = b_cfg.launcher_configuration.as_ref().unwrap();
        assert_eq!(lc.environment_order, EnvironmentOrder::BottlesBottle);
        assert!(lc.complete);
        assert!(lc.controls.iter().any(|c| {
            c.key == LauncherControl::GameMode
                && c.value == Some(true)
                && c.source == ControlSource::BottlesBottle
        }));
        assert!(
            lc.controls
                .iter()
                .any(|c| { c.key == LauncherControl::MangoHud && c.value == Some(true) })
        );
        assert!(
            lc.controls
                .iter()
                .any(|c| { c.key == LauncherControl::Gamescope && c.value == Some(false) })
        );
        assert!(
            b_cfg
                .proton_configuration
                .iter()
                .any(|d| { d.key == PKey::UseNtsync && d.value.as_deref() == Some("1") })
        );
        assert_eq!(
            b_cfg.game_declarations.get("bottles.arch"),
            Some(&SettingValue::Integer(32))
        );
        assert_eq!(
            b_cfg.tools.get("bottles.arch_win32"),
            Some(&SettingValue::Boolean(true))
        );

        let sc_game = games
            .iter()
            .find(|g| g.title == "Shortcut Global Mapping")
            .unwrap();
        let sc_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &sc_game.key),
            &paths,
            sc_game,
        );
        let sel = sc_cfg.runner_selection.as_ref().unwrap();
        assert_eq!(sel.name, "Proton Experimental");
        assert_eq!(sel.source, "steam.global_mapping");
    }
}
