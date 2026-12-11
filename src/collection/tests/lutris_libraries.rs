use super::*;

fn lutris_database(rows: &[(&str, &str, i64)]) -> Vec<u8> {
    lutris_database_with_hidden(rows, &[])
}

fn lutris_database_with_hidden(rows: &[(&str, &str, i64)], hidden: &[&str]) -> Vec<u8> {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE games(id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER); CREATE TABLE categories(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE games_categories(game_id INTEGER, category_id INTEGER); INSERT INTO categories VALUES (1,'.hidden');").unwrap();
    for (name, config, installed) in rows {
        db.execute(
            "INSERT INTO games(name,configpath,installed) VALUES (?1,?2,?3)",
            rusqlite::params![name, config, installed],
        )
        .unwrap();
    }
    for config in hidden {
        db.execute(
            "INSERT INTO games_categories SELECT id,1 FROM games WHERE configpath=?1",
            [config],
        )
        .unwrap();
    }
    db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
}

#[test]
fn lutris_reads_the_installed_runner_and_revalidates_it_before_using_game_settings() {
    let mut host = Memory::default();
    let db = "/fixture/data/lutris/pga.db";
    let yaml = "/fixture/data/lutris/games/active.yml";
    for (runner, yaml_runner, expected) in [
        ("wine", "", LaunchPlatform::Windows),
        ("linux", "runner: wine\n", LaunchPlatform::NativeLinux),
        ("other", "runner: wine\n", LaunchPlatform::Unknown),
    ] {
        host.put(db, lutris_runner_database(runner));
        host.put(
            yaml,
            format!("{yaml_runner}game:\n  exe: /fixture/game/Example.exe\n"),
        );
        let game = selected(&host, "lutris-native");
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        assert_eq!(config.execution.platform, expected);
        if expected != LaunchPlatform::Unknown {
            assert_eq!(
                config.execution.source.as_deref(),
                Some("lutris.library.runner")
            );
            assert!(config.launcher_configuration.unwrap().complete);
        }
        host.put(db, lutris_runner_database("changed"));
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        if runner != "other" {
            assert!(config.identity_changed);
        }
    }
}

#[test]
fn lutris_library_excludes_orphans_and_uninstalled_entries_without_title_deduplication() {
    let mut host = Memory::default();
    let root = "/fixture/data/lutris";
    host.put(
        format!("{root}/pga.db"),
        lutris_database(&[
            ("World of Warcraft", "wow-current", 1),
            ("Battle.net", "battlenet", 1),
            ("World of Warcraft", "wow-other-install", 1),
            ("Uninstalled", "old", 0),
        ]),
    );
    for name in [
        "wow-current",
        "wow-other-install",
        "wow-orphan",
        "battlenet",
        "old",
    ] {
        host.put(
            format!("{root}/games/{name}.yml"),
            format!("runner: wine\ngame:\n  exe: /fixture/{name}/Game.exe\n"),
        );
    }
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 3, "{:?}", report.coverage);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World of Warcraft")
            .count(),
        2,
        "same title can legitimately describe distinct installed entries"
    );
    assert!(games.iter().any(|g| g.title == "Battle.net"));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("wow-orphan.yml") || p.ends_with("old.yml"))
    );
    assert!(games.iter().all(|g| g.library_index.is_some()));
    host.put(
        format!("{root}/pga.db"),
        lutris_database(&[
            ("World of Warcraft", "wow-current", 1),
            ("Battle.net", "battlenet", 1),
        ]),
    );
    let (games, _) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 2);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World of Warcraft")
            .count(),
        1
    );
}

#[test]
fn lutris_uses_legacy_config_root_and_flatpak_library_locations() {
    for flatpak in [false, true] {
        let mut host = Memory::default();
        let (config, data, id) = if flatpak {
            (
                "/fixture/home/.var/app/net.lutris.Lutris/config/lutris",
                "/fixture/home/.var/app/net.lutris.Lutris/data/lutris",
                "lutris-flatpak",
            )
        } else {
            (
                "/fixture/config/lutris",
                "/fixture/data/lutris",
                "lutris-native",
            )
        };
        host.put(
            format!("{data}/pga.db"),
            lutris_database(&[("Current title", "active", 1)]),
        );
        host.put(
            format!("{config}/games/active.yml"),
            "runner: wine\ngame:\n  exe: /fixture/current/Game.exe\n",
        );
        host.put(
            format!("{data}/games/active.yml"),
            "runner: wine\ngame:\n  exe: /fixture/stale/Game.exe\n",
        );
        let game = selected(&host, id);
        assert_eq!(game.title, "Current title");
        assert_eq!(game.installation, Path::new("/fixture/current"));
        assert!(
            !host
                .opened
                .borrow()
                .iter()
                .any(|p| p == &PathBuf::from(format!("{data}/games/active.yml")))
        );
        assert_eq!(
            game.instance.installation,
            if flatpak {
                InstallationKind::Flatpak
            } else {
                InstallationKind::Native
            }
        );
    }
}

#[test]
fn lutris_library_membership_is_revalidated_before_game_configuration() {
    let mut host = Memory::default();
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database(&[("Current", "active", 1)]),
    );
    host.put(
        "/fixture/data/lutris/games/active.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    let game = selected(&host, "lutris-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert!(!config.identity_changed);
    assert!(
        c.observations
            .iter()
            .any(|s| s.source == "lutris.library_index")
    );
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database(&[("Current", "active", 0)]),
    );
    host.opened.borrow_mut().clear();
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert!(config.identity_changed);
    assert!(!host.opened.borrow().contains(&game.index));
}

#[test]
fn lutris_custom_index_and_missing_index_fallback_are_explicit() {
    let mut host = Memory::default();
    host.put(
        "/fixture/data/lutris/games/example-1700000000.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    let (_, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.source == "lutris.library_index_unavailable_config_fallback")
    );
    host.put(
        "/fixture/data/lutris/lutris.conf",
        "[lutris]\npga_path = /fixture/custom/library.db\nsecret=DO_NOT_EXPORT\n",
    );
    host.put(
        "/fixture/custom/library.db",
        lutris_database(&[("Authoritative title", "example-1700000000", 1)]),
    );
    let game = selected(&host, "lutris-native");
    assert_eq!(game.title, "Authoritative title");
    host.put(
        "/fixture/data/lutris/lutris.conf",
        "[lutris]\npga_path = relative.db\n",
    );
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert!(games.is_empty());
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsafePath)
    );
}

#[test]
fn lutris_ambiguous_or_unsupported_indexes_do_not_fall_back_to_orphan_files() {
    let mut host = Memory::default();
    let db = Path::new("/fixture/data/lutris/pga.db");
    host.put(
        "/fixture/data/lutris/games/active.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    host.put(db, lutris_database(&[("Current", "active", 1)]));
    // Empty WAL/SHM/journal sidecars allow read-only sqlite reads; dirty WAL sidecars fall back to games/*.yml.
    for suffix in ["-wal", "-journal"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db.display()));
        host.put(&sidecar, b"");
        let (games, _) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
        assert_eq!(games.len(), 1);
        host.put(&sidecar, b"dirty-wal");
        let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
        assert_eq!(games.len(), 1);
        assert!(
            report.coverage.iter().any(
                |g| g.source == "lutris.library_index" && g.issue == CollectionIssue::Ambiguous
            )
        );
        host.files.remove(&sidecar);
    }
    host.put(db, b"not sqlite");
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 1);
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsupportedFormat)
    );
    assert_eq!(
        super::super::lutris_library::decode(&lutris_database(&[
            ("A", "same", 1),
            ("B", "same", 1)
        ])),
        Err(CollectionIssue::Ambiguous)
    );
    for config in ["../escape", "/absolute", "bad/name", "", ".", ".."] {
        assert_eq!(
            super::super::lutris_library::decode(&lutris_database(&[("A", config, 1)])),
            Err(CollectionIssue::UnsafePath)
        );
    }
    let mut wal = lutris_database(&[("A", "active", 1)]);
    wal[18..20].copy_from_slice(&[2, 2]);
    assert!(
        super::super::lutris_library::decode(&wal)
            .unwrap()
            .contains_key("active.yml")
    );
    for ddl in [
        "CREATE VIEW games AS SELECT 'A' AS name,'active' AS configpath,1 AS installed",
        "CREATE TABLE games(name TEXT,configpath TEXT, installed INTEGER, bad TEXT GENERATED ALWAYS AS (name || 'x'))",
    ] {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(ddl).unwrap();
        assert_eq!(
            super::super::lutris_library::decode(&db.serialize(rusqlite::MAIN_DB).unwrap()),
            Err(CollectionIssue::UnsupportedFormat)
        );
    }
}

#[test]
fn lutris_database_projection_is_bounded_and_rejects_truncation() {
    let bytes = lutris_database(&[("Current", "active", 1)]);
    for length in [0, 15, 100, 512, bytes.len() - 1] {
        assert!(super::super::lutris_library::decode(&bytes[..length]).is_err());
    }
    assert_eq!(
        super::super::lutris_library::decode(&vec![0; 16 * 1024 * 1024 + 1]),
        Err(CollectionIssue::TooLarge)
    );
    let names: Vec<_> = (0..4097).map(|i| format!("game-{i}")).collect();
    let rows: Vec<_> = names
        .iter()
        .map(|n| ("Same title", n.as_str(), 1))
        .collect();
    assert_eq!(
        super::super::lutris_library::decode(&lutris_database(&rows)),
        Err(CollectionIssue::Limit)
    );
}

#[test]
fn changing_lutris_library_snapshot_is_discarded() {
    struct Changing<'a> {
        first: &'a Memory,
        second: &'a Memory,
        reads: std::cell::Cell<usize>,
    }
    impl Host for Changing<'_> {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            let count = self.reads.get();
            self.reads.set(count + 1);
            if count == 0 {
                self.first.read(path, limit)
            } else {
                self.second.read(path, limit)
            }
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            self.first.list(path)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.first.resolve_root(path)
        }
    }
    let mut first = Memory::default();
    let mut second = Memory::default();
    let path = Path::new("/fixture/library/pga.db");
    first.put(path, lutris_database(&[("Old", "active", 1)]));
    second.put(path, lutris_database(&[("New", "active", 1)]));
    let host = Changing {
        first: &first,
        second: &second,
        reads: std::cell::Cell::new(0),
    };
    assert!(matches!(
        super::super::lutris_library::read(&host, path),
        Err(CollectionIssue::Changed)
    ));
}

#[test]
fn lutris_hidden_library_entries_are_excluded_and_visibility_is_revalidated() {
    let mut host = Memory::default();
    let rows = [
        ("World Of Warcraft", "wow-visible", 1),
        ("World Of Warcraft", "wow-hidden", 1),
        ("Battle.net", "battlenet", 1),
    ];
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database_with_hidden(&rows, &["wow-hidden"]),
    );
    for config in ["wow-visible", "wow-hidden", "battlenet"] {
        host.put(
            format!("/fixture/data/lutris/games/{config}.yml"),
            format!("runner: wine\ngame:\n  exe: /fixture/{config}/Game.exe\n"),
        );
    }
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 2, "{:?}", report.coverage);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World Of Warcraft")
            .count(),
        1
    );
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("wow-hidden.yml"))
    );
    let game = games
        .iter()
        .find(|g| g.local_id == "wow-visible.yml")
        .unwrap();
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database_with_hidden(&rows, &["wow-hidden", "wow-visible"]),
    );
    host.opened.borrow_mut().clear();
    let config = adapters::collect(&mut Collector::new(&host), &paths(), game);
    assert!(config.identity_changed);
    assert!(!host.opened.borrow().contains(&game.index));
}
