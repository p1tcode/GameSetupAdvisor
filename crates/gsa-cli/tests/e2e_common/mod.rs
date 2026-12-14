//! Shared opaque-box helpers for GameSetupAdvisor Rust E2E tests.
//! Strictly avoids importing `gamesetupadvisor::*`; interacts only via
//! compiled CLI binaries, environment variables, files, and JSON schemas.
#![allow(dead_code)]

use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

pub const BIN_MAIN: &str = env!("CARGO_BIN_EXE_gamesetupadvisor");
pub const BIN_ALIAS: &str = env!("CARGO_BIN_EXE_gsadvisor");
pub const BINARIES: [&str; 2] = [BIN_MAIN, BIN_ALIAS];

pub const SAMPLE_REV_A: &str = "26827b131c93a1ef9e29f27e0260f1051fccbff5";
pub const SAMPLE_REV_B: &str = "0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506";
pub const SAMPLE_LOCAL_INSTANCE: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

pub struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    pub fn new() -> Self {
        let dir = TempDir::new().expect("create isolated TempDir");
        let root = dir.path();
        fs::create_dir_all(root.join("home")).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("games")).unwrap();
        Self { dir }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn home(&self) -> PathBuf {
        self.root().join("home")
    }

    pub fn config_home(&self) -> PathBuf {
        self.root().join("config")
    }

    pub fn data_home(&self) -> PathBuf {
        self.root().join("data")
    }

    pub fn state_home(&self) -> PathBuf {
        self.root().join("state")
    }

    pub fn games_dir(&self) -> PathBuf {
        self.root().join("games")
    }

    pub fn run(&self, binary: &str, args: &[&str]) -> Output {
        self.run_with_env(binary, args, &[])
    }

    pub fn run_with_env(&self, binary: &str, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(binary);
        cmd.args(args)
            .env_clear()
            .env("HOME", self.home())
            .env("XDG_CONFIG_HOME", self.config_home())
            .env("XDG_DATA_HOME", self.data_home())
            .env("XDG_STATE_HOME", self.state_home())
            .env("PATH", "")
            .current_dir(self.root());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", profile);
        }
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().expect("execute compiled CLI binary")
    }

    pub fn run_raw_env(&self, binary: &str, args: &[&str], env_vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(binary);
        cmd.args(args).env_clear().current_dir(self.root());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", profile);
        }
        for (k, v) in env_vars {
            cmd.env(k, v);
        }
        cmd.output().expect("execute compiled CLI binary")
    }
}

pub fn require_live_host() -> bool {
    std::env::var("GSA_REQUIRE_LIVE_HOST").as_deref() == Ok("1")
}

/// Checks whether `analyze` / `inspect` / `snapshot save` failed closed due to
/// `HostVisibility` (exit `4`). Fails the test if `GSA_REQUIRE_LIVE_HOST=1`.
pub fn is_host_visibility_blocked(output: &Output, json: Option<&Value>) -> bool {
    let reason = json.and_then(|v| {
        v.get("guard")
            .and_then(|g| g.get("reason"))
            .or_else(|| {
                v.get("capture")
                    .and_then(|c| c.get("report"))
                    .and_then(|r| r.get("guard"))
                    .and_then(|g| g.get("reason"))
            })
            .and_then(Value::as_str)
    });
    if output.status.code() == Some(4) && reason == Some("host_visibility") {
        assert!(
            !require_live_host(),
            "GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility fallback (got exit 4, reason=host_visibility)"
        );
        return true;
    }
    false
}

pub fn stdout_str(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout must be valid UTF-8")
}

pub fn stderr_str(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr must be valid UTF-8")
}

pub fn parse_json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON stdout ({e}):\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

pub fn schema_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("schemas")
        .join(format!("{name}.json"))
}

pub fn load_schema(name: &str) -> Value {
    let raw = fs::read_to_string(schema_path(name)).expect("read checked-in schema");
    serde_json::from_str(&raw).expect("parse checked-in schema JSON")
}

pub fn assert_matches_schema(schema_name: &str, instance: &Value) {
    let schema = load_schema(schema_name);
    let validator = jsonschema::validator_for(&schema).expect("compile JSON schema");
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .map(|e| format!("{e}"))
        .collect();
    assert!(
        errors.is_empty(),
        "JSON failed schema `{schema_name}`:\n{}",
        errors.join("\n")
    );
}

fn sort_json_keys(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                sort_json_keys(item);
            }
        }
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            for (key, mut child) in entries {
                sort_json_keys(&mut child);
                map.insert(key, child);
            }
        }
        _ => {}
    }
}

pub fn canonical_json_bytes(value: &Value) -> Vec<u8> {
    // Recursively sort object keys so canonical bytes match `snapshots::canonical()`
    // and Python `sort_keys=True` even with `serde_json/preserve_order` enabled.
    let mut sorted = value.clone();
    sort_json_keys(&mut sorted);
    serde_json::to_vec(&sorted).expect("serialize canonical JSON")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn assert_no_leaks(text: &str, forbidden: &[&str]) {
    for needle in forbidden {
        assert!(
            !text.contains(needle),
            "forbidden secret/private string `{needle}` leaked in output:\n{text}"
        );
    }
}

pub fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

pub fn fingerprint_tree(root: &Path) -> BTreeMap<PathBuf, (u64, String)> {
    let mut out = BTreeMap::new();
    collect_fingerprint(root, root, &mut out);
    out
}

fn is_llvm_profraw(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("profraw")
}

pub fn fingerprint_tree_with_mtimes(root: &Path) -> BTreeMap<PathBuf, (bool, u64, i128, String)> {
    use std::os::unix::fs::MetadataExt;
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, (bool, u64, i128, String)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_llvm_profraw(&path) {
                continue;
            }
            let rel = path.strip_prefix(base).unwrap().to_path_buf();
            let meta = fs::symlink_metadata(&path).unwrap();
            let mtime_ns = i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
            if meta.is_dir() {
                out.insert(rel, (true, 0, mtime_ns, String::new()));
                walk(base, &path, out);
            } else if meta.is_file() {
                let bytes = fs::read(&path).unwrap();
                out.insert(rel, (false, meta.len(), mtime_ns, sha256_hex(&bytes)));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn collect_fingerprint(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, (u64, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_llvm_profraw(&path) {
            continue;
        }
        let rel = path.strip_prefix(base).unwrap().to_path_buf();
        let meta = fs::symlink_metadata(&path).unwrap();
        if meta.is_dir() {
            collect_fingerprint(base, &path, out);
        } else if meta.is_file() {
            let bytes = fs::read(&path).unwrap();
            out.insert(rel, (meta.len(), sha256_hex(&bytes)));
        }
    }
}

/// Deterministic minimal PE32 (`bits = 32`) or PE32+ (`bits = 64`) binary with
/// configurable imported DLL/symbol, exported symbol, and numeric RT_VERSION.
pub fn build_pe_fixture(
    bits: u16,
    import_dll: &str,
    import_symbol: &str,
    export_symbol: &str,
) -> Vec<u8> {
    assert!(bits == 32 || bits == 64);
    assert!(import_dll.len() < 32);
    assert!(import_symbol.len() < 44);
    assert!(export_symbol.len() < 64);

    let mut data = vec![0u8; 0xA00];
    let put_u16 = |buf: &mut [u8], at: usize, v: u16| {
        buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
    };
    let put_u32 = |buf: &mut [u8], at: usize, v: u32| {
        buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put_u64 = |buf: &mut [u8], at: usize, v: u64| {
        buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
    };
    let put_bytes = |buf: &mut [u8], at: usize, src: &[u8]| {
        buf[at..at + src.len()].copy_from_slice(src);
    };

    put_bytes(&mut data, 0, b"MZ");
    put_u32(&mut data, 0x3C, 0x80);
    put_bytes(&mut data, 0x80, b"PE\0\0");

    let optional_size: u16 = if bits == 32 { 0xE0 } else { 0xF0 };
    let machine: u16 = if bits == 32 { 0x14C } else { 0x8664 };
    put_u16(&mut data, 0x84, machine);
    put_u16(&mut data, 0x86, 1); // NumberOfSections
    put_u16(&mut data, 0x94, optional_size);
    put_u16(&mut data, 0x96, 0x2102); // Characteristics

    let opt = 0x98usize;
    put_u16(&mut data, opt, if bits == 32 { 0x10B } else { 0x20B });
    if bits == 32 {
        put_u32(&mut data, opt + 28, 0x1000_0000);
    } else {
        put_u64(&mut data, opt + 24, 0x1_8000_0000);
    }
    put_u32(&mut data, opt + 32, 0x1000); // SectionAlignment
    put_u32(&mut data, opt + 36, 0x200); // FileAlignment
    put_u32(&mut data, opt + 56, 0x2000); // SizeOfImage
    put_u32(&mut data, opt + 60, 0x200); // SizeOfHeaders
    put_u16(&mut data, opt + 68, 3); // Subsystem: CUI

    let directory = opt + if bits == 32 { 96 } else { 112 };
    put_u32(&mut data, directory - 4, 16); // NumberOfRvaAndSizes
    put_u32(&mut data, directory, 0x1200); // Export RVA
    put_u32(&mut data, directory + 4, 0x100); // Export Size
    put_u32(&mut data, directory + 8, 0x1100); // Import RVA
    put_u32(&mut data, directory + 12, 40); // Import Size
    put_u32(&mut data, directory + 16, 0x1300); // Resource RVA
    put_u32(&mut data, directory + 20, 0x200); // Resource Size

    let section = opt + optional_size as usize;
    put_bytes(&mut data, section, b".rdata\0\0");
    put_u32(&mut data, section + 8, 0x800); // VirtualSize
    put_u32(&mut data, section + 12, 0x1000); // VirtualAddress
    put_u32(&mut data, section + 16, 0x800); // SizeOfRawData
    put_u32(&mut data, section + 20, 0x200); // PointerToRawData
    put_u32(&mut data, section + 36, 0x4000_0040);

    // Import table at file offset 0x300 (RVA 0x1100)
    put_u32(&mut data, 0x300, 0x1140); // OriginalFirstThunk
    put_u32(&mut data, 0x300 + 12, 0x1180); // Name RVA
    put_u32(&mut data, 0x300 + 16, 0x1160); // FirstThunk
    if bits == 32 {
        put_u32(&mut data, 0x340, 0x11A0);
        put_u32(&mut data, 0x360, 0x11A0);
    } else {
        put_u64(&mut data, 0x340, 0x11A0);
        put_u64(&mut data, 0x360, 0x11A0);
    }
    put_bytes(&mut data, 0x380, import_dll.as_bytes());
    put_bytes(&mut data, 0x3A2, import_symbol.as_bytes());

    // Export table at file offset 0x400 (RVA 0x1200)
    put_u32(&mut data, 0x400 + 12, 0x1260); // Name RVA
    put_u32(&mut data, 0x400 + 16, 1); // Base
    put_u32(&mut data, 0x400 + 20, 1); // NumberOfFunctions
    put_u32(&mut data, 0x400 + 24, 1); // NumberOfNames
    put_u32(&mut data, 0x400 + 28, 0x1230); // AddressOfFunctions
    put_u32(&mut data, 0x400 + 32, 0x1234); // AddressOfNames
    put_u32(&mut data, 0x400 + 36, 0x1238); // AddressOfNameOrdinals
    put_u32(&mut data, 0x430, 0x1000);
    put_u32(&mut data, 0x434, 0x1280);
    put_u16(&mut data, 0x438, 0);
    put_bytes(&mut data, 0x460, b"PRIVATE-FIXTURE-NAME.dll\0");
    put_bytes(&mut data, 0x480, export_symbol.as_bytes());

    // RT_VERSION resource at 0x500 (RVA 0x1300)
    for table in [0x500usize, 0x520, 0x540] {
        put_u16(&mut data, table + 14, 1);
    }
    put_u32(&mut data, 0x510, 16);
    put_u32(&mut data, 0x514, 0x8000_0020);
    put_u32(&mut data, 0x530, 1);
    put_u32(&mut data, 0x534, 0x8000_0040);
    put_u32(&mut data, 0x550, 0x409);
    put_u32(&mut data, 0x554, 0x60);
    put_u32(&mut data, 0x560, 0x1380);
    put_u32(&mut data, 0x564, 92);
    put_u16(&mut data, 0x580, 92);
    put_u16(&mut data, 0x582, 52);
    let vs_utf16: Vec<u8> = "VS_VERSION_INFO\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put_bytes(&mut data, 0x586, &vs_utf16);
    let fixed_info: [u32; 13] = [
        0xFEEF_04BD,
        0x1_0000,
        0x1_0002,
        0x3_0004,
        0x5_0006,
        0x7_0008,
        0,
        0,
        0x4_0004,
        2,
        0,
        0,
        0,
    ];
    for (idx, word) in fixed_info.iter().enumerate() {
        put_u32(&mut data, 0x5A8 + idx * 4, *word);
    }

    data
}

/// Minimal Valve `appinfo.vdf` v28 encoder for Steam support-tool & mapping fixtures.
pub fn encode_appinfo_v28(records: &[(u32, Value)]) -> Vec<u8> {
    fn encode_object(out: &mut Vec<u8>, obj: &serde_json::Map<String, Value>) {
        for (k, v) in obj {
            match v {
                Value::Object(map) => {
                    out.push(0);
                    out.extend_from_slice(k.as_bytes());
                    out.push(0);
                    encode_object(out, map);
                }
                Value::Number(n) => {
                    out.push(2);
                    out.extend_from_slice(k.as_bytes());
                    out.push(0);
                    let val = n.as_i64().unwrap_or(0) as i32;
                    out.extend_from_slice(&val.to_le_bytes());
                }
                Value::String(s) => {
                    out.push(1);
                    out.extend_from_slice(k.as_bytes());
                    out.push(0);
                    out.extend_from_slice(s.as_bytes());
                    out.push(0);
                }
                _ => panic!("unsupported appinfo value type"),
            }
        }
        out.push(0x08);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&0x0756_4428u32.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    for (app_id, value) in records {
        let mut record = vec![0u8; 60];
        let mut root_map = serde_json::Map::new();
        let mut inner = value.as_object().expect("appinfo entry object").clone();
        inner.insert("appid".into(), json!(*app_id));
        root_map.insert("appinfo".into(), Value::Object(inner));
        encode_object(&mut record, &root_map);
        out.extend_from_slice(&app_id.to_le_bytes());
        out.extend_from_slice(&(record.len() as u32).to_le_bytes());
        out.extend_from_slice(&record);
    }
    out.extend_from_slice(&[0u8; 4]);
    out
}

/// Steam native or Flatpak fixture setup.
pub fn create_steam_game(
    steam_root: &Path,
    app_id: u32,
    name: &str,
    install_dir: &str,
    launch_options: &str,
    compat_tool: Option<&str>,
) -> PathBuf {
    let apps = steam_root.join("steamapps");
    let game_dir = apps.join("common").join(install_dir);
    fs::create_dir_all(&game_dir).unwrap();
    write_file(
        &apps.join(format!("appmanifest_{app_id}.acf")),
        format!(
            "\"AppState\"\n{{\n  \"appid\" \"{app_id}\"\n  \"name\" \"{name}\"\n  \"installdir\" \"{install_dir}\"\n  \"buildid\" \"12345\"\n}}\n"
        ),
    );
    if !apps.join("libraryfolders.vdf").exists() {
        write_file(&apps.join("libraryfolders.vdf"), "\"libraryfolders\" {}\n");
    }
    let escaped_opts = serde_json::to_string(launch_options).unwrap();
    write_file(
        &steam_root.join("userdata/123456/config/localconfig.vdf"),
        format!(
            "\"UserLocalConfigStore\"\n{{\n  \"Software\"\n  {{\n    \"Valve\"\n    {{\n      \"Steam\"\n      {{\n        \"apps\"\n        {{\n          \"{app_id}\" {{ \"LaunchOptions\" {escaped_opts} }}\n        }}\n      }}\n    }}\n  }}\n}}\n"
        ),
    );
    if let Some(tool) = compat_tool {
        write_file(
            &steam_root.join("config/config.vdf"),
            format!(
                "\"InstallConfigStore\"\n{{\n  \"Software\"\n  {{\n    \"Valve\"\n    {{\n      \"Steam\"\n      {{\n        \"CompatToolMapping\"\n        {{\n          \"{app_id}\" {{ \"name\" \"{tool}\" }}\n        }}\n      }}\n    }}\n  }}\n}}\n"
            ),
        );
    }
    game_dir
}

pub fn create_steam_compat_tool(
    steam_root: &Path,
    tool_dir_name: &str,
    version: &str,
    proton_script: &str,
    dxvk_version_line: Option<&str>,
    vkd3d_version_line: Option<&str>,
) -> PathBuf {
    let runner = steam_root.join("compatibilitytools.d").join(tool_dir_name);
    write_file(
        &runner.join("compatibilitytool.vdf"),
        format!(
            "\"compatibilitytools\"\n{{\n  \"compat_tools\"\n  {{\n    \"{tool_dir_name}\" {{ \"install_path\" \".\" \"from_oslist\" \"windows\" \"to_oslist\" \"linux\" }}\n  }}\n}}\n"
        ),
    );
    write_file(&runner.join("version"), format!("{version}\n"));
    write_file(&runner.join("proton"), proton_script);
    if let Some(line) = dxvk_version_line {
        write_file(&runner.join("files/lib/wine/dxvk/version"), line);
    }
    if let Some(line) = vkd3d_version_line {
        write_file(&runner.join("files/lib/wine/vkd3d-proton/version"), line);
    }
    runner
}

pub fn create_faugus_game(
    data_root: &Path,
    config_root: &Path,
    game_id: &str,
    title: &str,
    exe_path: &Path,
    launch_args: &str,
    runner: &str,
) {
    write_file(
        exe_path,
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &data_root.join("games.json"),
        serde_json::to_string_pretty(&json!([{
            "gameid": game_id,
            "title": title,
            "path": exe_path,
            "launch_arguments": launch_args,
            "runner": runner,
            "gamemode": false,
            "mangohud": false
        }]))
        .unwrap(),
    );
    write_file(
        &config_root.join("config.json"),
        serde_json::to_string_pretty(&json!({
            "default-runner": runner,
            "wayland-driver": "False",
            "wow64-enabled": "False"
        }))
        .unwrap(),
    );
}

pub fn create_lutris_game(
    config_root: &Path,
    data_root: &Path,
    slug: &str,
    title: &str,
    exe_path: &Path,
    runner: &str,
    hidden: bool,
) {
    write_file(
        exe_path,
        build_pe_fixture(
            64,
            "d3d11.dll",
            "D3D11CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &config_root.join(format!("games/{slug}.yml")),
        format!(
            "runner: {runner}\ngame:\n  exe: {}\n  working_dir: {}\n",
            exe_path.display(),
            exe_path.parent().unwrap().display()
        ),
    );
    fs::create_dir_all(data_root).unwrap();
    let db_path = data_root.join("pga.db");
    let conn = Connection::open(&db_path).expect("create synthetic pga.db");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS games(id INTEGER PRIMARY KEY, name TEXT, runner TEXT, slug TEXT, configpath TEXT, installed INTEGER);
         CREATE TABLE IF NOT EXISTS categories(id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE IF NOT EXISTS games_categories(game_id INTEGER, category_id INTEGER);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO games(name, runner, slug, configpath, installed) VALUES(?1, ?2, ?3, ?4, 1)",
        (title, runner, slug, slug),
    )
    .unwrap();
    let game_id = conn.last_insert_rowid();
    if hidden {
        conn.execute(
            "INSERT OR IGNORE INTO categories(id, name) VALUES(1, '.hidden')",
            (),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games_categories(game_id, category_id) VALUES(?1, 1)",
            (game_id,),
        )
        .unwrap();
    }
    drop(conn);
    // Ensure no leftover WAL/SHM sidecars exist from fixture setup.
    let _ = fs::remove_file(data_root.join("pga.db-wal"));
    let _ = fs::remove_file(data_root.join("pga.db-shm"));
}

pub fn create_heroic_game(
    config_root: &Path,
    app_name: &str,
    title: &str,
    install_dir: &Path,
    exe_rel: &str,
) {
    write_file(
        &install_dir.join(exe_rel),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &config_root.join("legendaryConfig/legendary/installed.json"),
        serde_json::to_string_pretty(&json!({
            app_name: {
                "app_name": app_name,
                "title": title,
                "install_path": install_dir,
                "executable": exe_rel
            }
        }))
        .unwrap(),
    );
    write_file(
        &config_root.join("config.json"),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "defaultSettings": {
                "enviromentOptions": [],
                "useGameMode": false,
                "showMangohud": false
            }
        }))
        .unwrap(),
    );
    write_file(
        &config_root.join(format!("GamesConfig/{app_name}.json")),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            app_name: {
                "enviromentOptions": []
            }
        }))
        .unwrap(),
    );
}

/// Builder for schema-valid `snapshot-v1` JSON documents written directly to
/// `$XDG_DATA_HOME/gamesetupadvisor/snapshots/<id>.json` with `0o600` perms,
/// enabling deterministic offline CLI testing of `snapshot show/compare/mark/reassess`
/// across all proactive rules, diagnostics, and redaction boundaries.
pub struct SnapshotBuilder {
    pub report: Value,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
}

impl SnapshotBuilder {
    pub fn windows_steam(game_key: &str, steam_app_id: u32) -> Self {
        let mut proton_vars = Vec::<String>::new();
        for v in [
            "PROTON_USE_NTSYNC",
            "PROTON_NO_NTSYNC",
            "PROTON_NO_FSYNC",
            "PROTON_NO_ESYNC",
            "PROTON_ENABLE_WAYLAND",
            "PROTON_USE_WAYLAND",
            "PROTON_ENABLE_HDR",
            "PROTON_DLSS_UPGRADE",
            "PROTON_FSR4_UPGRADE",
            "PROTON_FSR4_RDNA3_UPGRADE",
            "PROTON_XESS_UPGRADE",
            "PROTON_LOCAL_SHADER_CACHE",
            "PROTON_USE_WOW64",
            "PROTON_USE_PIPEWIRE",
            "PROTON_DXVK_D3D8",
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
        ] {
            proton_vars.push(v.to_string());
        }
        let report = json!({
            "schema_version": "v3",
            "envelope": "automatic_assessment",
            "tool": "gamesetupadvisor",
            "tool_version": env!("CARGO_PKG_VERSION"),
            "status": "partial",
            "game": {
                "key": game_key,
                "title": "Synthetic E2E Game",
                "instance": "steam-native",
                "build": "100"
            },
            "integration": {
                "id": "steam-native",
                "launcher": "steam",
                "installation": "native",
                "policy": "auto",
                "detected": true,
                "format": "steam-keyvalues1-subset"
            },
            "level1_while_running": "block",
            "guard": {
                "state": "completed",
                "reason": null,
                "transitions": [],
                "partial_insight_processes": 0,
                "poll_ms": 100,
                "stale_ms": 250,
                "maximum_scan_ms": 1
            },
            "system": {
                "gpus": [],
                "kernel": "6.14.0",
                "session": "wayland",
                "vulkan_manifest_api_versions": ["1.4.303"],
                "vulkan_devices": [],
                "host_capabilities": {
                    "distro": "cachyos",
                    "ntsync_device": true,
                    "sched_ext_active": true,
                    "pipewire_present": true,
                    "game_performance_installed": true,
                    "gamemoderun_installed": false,
                    "mangohud_installed": true,
                    "gamescope_installed": true
                }
            },
            "runner": {
                "selection": {
                    "name": "proton-cachyos",
                    "source": "steam.global_mapping",
                    "installation_found": true
                },
                "execution": {
                    "platform": "windows",
                    "compatibility": "windows_compatibility",
                    "source": "runner.compatibilitytool",
                    "steam_runtime": null
                },
                "components": [
                    {
                        "component": "dxvk",
                        "revision": SAMPLE_REV_A,
                        "tag": { "major": 3, "minor": 1, "patch": 1, "commits_after_tag": null },
                        "checkout": "recorded"
                    },
                    {
                        "component": "vkd3d_proton",
                        "revision": SAMPLE_REV_B,
                        "tag": { "major": 3, "minor": 1, "patch": 0, "commits_after_tag": null },
                        "checkout": "recorded"
                    }
                ],
                "capabilities": {
                    "script_scanned": true,
                    "supported_vars": proton_vars
                }
            },
            "launch": {
                "facts": {
                    "environment": {},
                    "diagnostics": [],
                    "runner": {
                        "family": "cachyos_proton",
                        "version": "10.0.20261101-slr",
                        "revision": null,
                        "origin": "runner_metadata"
                    },
                    "vkd3d": {
                        "family": "unknown",
                        "version": "unknown",
                        "revision": null,
                        "origin": "unavailable"
                    },
                    "features": {
                        "graphics_api": { "value": null, "origin": "unavailable", "kind": "configured" },
                        "frame_generation": { "value": null, "origin": "unavailable", "kind": "configured" },
                        "low_latency_component": { "value": null, "origin": "unavailable", "kind": "included" },
                        "low_latency_integration": { "value": null, "origin": "unavailable", "kind": "included" },
                        "observed_low_latency": { "value": null, "origin": "unavailable", "kind": "historically_observed" }
                    },
                    "system": {
                        "gpu_vendor": { "value": null, "origin": "unavailable", "kind": "included" }
                    },
                    "runner_script": {
                        "family": "cachyos_proton",
                        "version": "unknown",
                        "revision": SAMPLE_REV_A,
                        "origin": "runner_metadata"
                    }
                },
                "chain": {
                    "status": "supported",
                    "wrappers": []
                },
                "setting_sources": {},
                "environment_layers": [],
                "goverlay_profiles": []
            },
            "configuration": {
                "tools": {},
                "game_declarations": {},
                "nvapi": {
                    "catalog_version": "0.1.0",
                    "catalog_sha256": "0".repeat(64),
                    "reference_release": "0.9.3",
                    "copies": [],
                    "declarations": {},
                    "features": [],
                    "effective_copy": "unknown",
                    "runtime_use": "unknown",
                    "recommendation": "insufficient_basis"
                }
            },
            "inspection": {
                "binaries": []
            },
            "evidence": {
                "observations": [
                    {
                        "source": "steam.launch_options",
                        "method": "configuration",
                        "kind": "configured",
                        "sha256": "0".repeat(64)
                    }
                ],
                "coverage": []
            },
            "knowledge": {
                "version": "0.4.0",
                "sha256": "0".repeat(64),
                "sources": []
            },
            "assessment": {
                "settings": [],
                "advice_context": {
                    "steam_app_id": steam_app_id,
                    "proton_options_checked": true,
                    "environment": {}
                }
            }
        });
        Self {
            report,
            started_unix_ms: 1_700_000_000_000,
            finished_unix_ms: 1_700_000_001_000,
        }
    }

    pub fn set_launcher(
        mut self,
        launcher: &str,
        installation: &str,
        instance_id: &str,
        game_key: &str,
    ) -> Self {
        let obj = self.report.as_object_mut().unwrap();
        obj.get_mut("game").unwrap()["key"] = json!(game_key);
        obj.get_mut("game").unwrap()["instance"] = json!(instance_id);
        let integ = obj.get_mut("integration").unwrap();
        integ["id"] = json!(instance_id);
        integ["launcher"] = json!(launcher);
        integ["installation"] = json!(installation);
        if launcher != "steam" {
            let assess = obj.get_mut("assessment").unwrap();
            assess["advice_context"]["steam_app_id"] = Value::Null;
            assess["advice_context"]["proton_options_checked"] = json!(false);
            if launcher != "manual" {
                let env_order = match launcher {
                    "lutris" => "lutris_cascade",
                    "heroic" => "heroic_game_list",
                    "faugus" => "faugus_global_last",
                    _ => "lutris_cascade",
                };
                obj.get_mut("launch")
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .insert(
                        "launcher_configuration".into(),
                        json!({
                            "complete": true,
                            "environment_order": env_order,
                            "launch_unresolved": false,
                            "controls": []
                        }),
                    );
            }
            if launcher == "lutris" {
                obj.get_mut("runner").unwrap()["execution"]["source"] =
                    json!("lutris.library.runner");
                let obs = obj.get_mut("evidence").unwrap()["observations"]
                    .as_array_mut()
                    .unwrap();
                obs.push(json!({
                    "source": "lutris.library_index",
                    "method": "index",
                    "kind": "included",
                    "sha256": "0".repeat(64)
                }));
                obs.push(json!({
                    "source": "lutris.game",
                    "method": "configuration",
                    "kind": "configured",
                    "sha256": "0".repeat(64)
                }));
            }
        }
        self
    }

    pub fn with_gpu(
        mut self,
        vendor: &str,
        pci_device: &str,
        driver: &str,
        vk_driver_id: Option<&str>,
        extensions: &[&str],
    ) -> Self {
        let sys = self.report.get_mut("system").unwrap();
        sys["gpus"].as_array_mut().unwrap().push(json!({
            "vendor": vendor,
            "pci_device": pci_device,
            "driver": driver,
            "driver_version": "25.0.0"
        }));
        if let Some(id) = vk_driver_id {
            sys["vulkan_devices"].as_array_mut().unwrap().push(json!({
                "vendor": vendor,
                "pci_device": pci_device,
                "api_version": "1.4.357",
                "driver_id": id,
                "driver_version": "25.0.0",
                "extensions": extensions
            }));
        }
        self
    }

    pub fn with_proton_var(mut self, key: &str, value: &str, source: &str) -> Self {
        let origin = match source {
            "steam.launch_options" => "steam_launch_options",
            "goverlay.selected_config" => "goverlay_config",
            "lutris.game" => "lutris_game",
            "heroic.game" => "heroic_game",
            "faugus.launch_arguments" => "faugus_arguments",
            _ => "steam_launch_options",
        };
        let snake_key: String = match key {
            "PROTON_FORCE_LARGE_ADDRESS_AWARE" => "large_address_aware".into(),
            "PROTON_HIDE_NVIDIA_GPU" => "hide_nvidia".into(),
            other => other
                .strip_prefix("PROTON_")
                .unwrap_or(other)
                .to_ascii_lowercase(),
        };
        let arr = self.report["configuration"]
            .as_object_mut()
            .unwrap()
            .entry("proton")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap();
        arr.push(json!({
            "key": snake_key,
            "value": value,
            "origin": origin,
            "selection": "configured",
            "issue": null
        }));
        self.with_context_env(key, value, source)
    }

    pub fn with_graphics_var(mut self, key: &str, value: &str, source: &str) -> Self {
        let origin = match source {
            "steam.launch_options" => "steam_launch_options",
            "goverlay.selected_config" => "goverlay_config",
            "lutris.game" => "lutris_game",
            "heroic.game" => "heroic_game",
            "faugus.launch_arguments" => "faugus_arguments",
            _ => "steam_launch_options",
        };
        let snake_key = match key {
            "VKD3D_CONFIG" => "vkd3d_config",
            "VKD3D_SHADER_CACHE_PATH" => "vkd3d_cache",
            "DRI_PRIME" => "dri_prime",
            "MESA_VK_DEVICE_SELECT" => "mesa_device",
            "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE" => "mesa_only",
            "__NV_PRIME_RENDER_OFFLOAD" => "nvidia_offload",
            "__VK_LAYER_NV_optimus" => "nvidia_order",
            "__GLX_VENDOR_LIBRARY_NAME" => "glx_vendor",
            "MESA_SHADER_CACHE_DISABLE" => "mesa_cache",
            "LIBGL_ALWAYS_SOFTWARE" => "software",
            "VKD3D_VULKAN_DEVICE" => "vkd3d_device",
            "VK_LOADER_DRIVERS_DISABLE" => "vulkan_disable",
            "VK_LOADER_DRIVERS_SELECT" => "vulkan_select",
            "VK_DRIVER_FILES" => "vulkan_files",
            "VK_ICD_FILENAMES" => "vulkan_legacy_files",
            "VK_ADD_DRIVER_FILES" => "vulkan_add_files",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP" => "nvidia_cache_skip_cleanup",
            "__GL_SHADER_DISK_CACHE_SIZE" => "nvidia_cache_size",
            "MESA_SHADER_CACHE_MAX_SIZE" => "mesa_cache_max_size",
            "AMD_VULKAN_ICD" => "amd_vulkan_icd",
            "RADV_PERFTEST" => "radv_perftest",
            "RADV_DEBUG" => "radv_debug",
            "DXVK_ASYNC" => "dxvk_async",
            "DXVK_STATE_CACHE" => "dxvk_state_cache",
            "DXVK_HDR" => "dxvk_hdr",
            "DXVK_HUD" => "dxvk_hud",
            other => other,
        };
        let arr = self.report["configuration"]
            .as_object_mut()
            .unwrap()
            .entry("graphics")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap();
        arr.push(json!({
            "key": snake_key,
            "value": value,
            "origin": origin,
            "selection": "configured",
            "issue": null
        }));
        self.with_context_env(key, value, source)
    }

    pub fn with_context_env(mut self, key: &str, raw_value: &str, source: &str) -> Self {
        let val_json = if let Ok(n) = raw_value.parse::<i32>() {
            json!({ "kind": "integer", "value": n })
        } else if raw_value == "true" {
            json!({ "kind": "boolean", "value": true })
        } else if raw_value == "false" {
            json!({ "kind": "boolean", "value": false })
        } else {
            let tokens: Vec<&str> = raw_value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if tokens.is_empty() {
                json!({ "kind": "unknown" })
            } else {
                json!({ "kind": "tokens", "value": tokens })
            }
        };
        self.report["assessment"]["advice_context"]["environment"]
            .as_object_mut()
            .unwrap()
            .insert(
                key.into(),
                json!({
                    "value": val_json,
                    "source": source,
                    "kind": "configured"
                }),
            );
        self
    }

    pub fn with_binary(
        mut self,
        slot: u32,
        role: &str,
        format: &str,
        arch: &str,
        libs: &[&str],
    ) -> Self {
        self.report["inspection"]["binaries"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "area": "game",
                "role": role,
                "result": {
                    "slot": slot,
                    "identity": null,
                    "sha256": null,
                    "evidence": {
                        "format": format,
                        "architecture": arch,
                        "kind": "included",
                        "import_count": libs.len() as u32,
                        "export_count": 0,
                        "imported_libraries": libs,
                        "imported_symbols": [],
                        "exported_symbols": [],
                        "fixed_version": { "file": [1, 2, 3, 4], "product": [5, 6, 7, 8] },
                        "configured_use": "unknown",
                        "runtime_use": "unknown",
                        "component_identity": "unknown"
                    },
                    "issue": null
                }
            }));
        self
    }

    pub fn with_role_marker(mut self, slot: u32, role: &str) -> Self {
        self.report["inspection"]["binaries"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "area": "game",
                "role": role,
                "result": {
                    "slot": slot,
                    "identity": null,
                    "sha256": null,
                    "evidence": null,
                    "issue": null
                }
            }));
        self
    }

    pub fn with_mod_hygiene(mut self, engines: &[&str], artifacts: &[(&str, &str, bool)]) -> Self {
        let insp = self.report["inspection"].as_object_mut().unwrap();
        insp.insert("anti_cheat_hints".into(), json!(engines));
        let art_json: Vec<Value> = artifacts
            .iter()
            .map(|(kind, rel, is_dir)| {
                json!({
                    "kind": kind,
                    "relative_path": rel,
                    "is_directory": is_dir
                })
            })
            .collect();
        insp.insert(
            "mod_hygiene".into(),
            json!({
                "conflict_detected": !artifacts.is_empty(),
                "anti_cheat_engines": engines,
                "artifacts": art_json
            }),
        );
        self
    }

    pub fn with_local_protonfix(
        mut self,
        source_kind: &str,
        app_id: u32,
        workarounds: Value,
    ) -> Self {
        let arr = self.report["runner"]
            .as_object_mut()
            .unwrap()
            .entry("local_protonfixes")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap();
        arr.push(json!({
            "source_kind": source_kind,
            "app_id": app_id,
            "workarounds": workarounds
        }));
        self
    }

    pub fn write_to_sandbox(&self, sandbox: &Sandbox) -> String {
        let dir = sandbox.data_home().join("gamesetupadvisor/snapshots");
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::set_permissions(dir.parent().unwrap(), fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();

        let inst_path = dir.join("local-instance.json");
        if !inst_path.exists() {
            let mut f = fs::File::create(&inst_path).unwrap();
            f.write_all(&canonical_json_bytes(&json!(SAMPLE_LOCAL_INSTANCE)))
                .unwrap();
            fs::set_permissions(&inst_path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let local_instance: String =
            serde_json::from_slice(&fs::read(&inst_path).unwrap()).unwrap();

        let game_key = self.report["game"]["key"].as_str().unwrap().to_owned();
        let mut normalized_report = self.report.clone();
        strip_skipped_fields(&mut normalized_report);
        let capture = json!({
            "key": {
                "local_instance": local_instance,
                "game": game_key,
                "profile": "automatic"
            },
            "started_unix_ms": self.started_unix_ms,
            "finished_unix_ms": self.finished_unix_ms,
            "report": normalized_report
        });
        let id = sha256_hex(&canonical_json_bytes(&capture));
        let snapshot = json!({
            "schema_version": "v1",
            "envelope": "snapshot",
            "id": id,
            "capture": capture
        });
        let snap_path = dir.join(format!("{id}.json"));
        let mut f = fs::File::create(&snap_path).unwrap();
        f.write_all(&canonical_json_bytes(&snapshot)).unwrap();
        fs::set_permissions(&snap_path, fs::Permissions::from_mode(0o600)).unwrap();
        id
    }

    /// Writes an initial snapshot, runs `gsadvisor snapshot reassess --json` to let the
    /// compiled binary compute genuine `advice`, embeds that `advice` into a second
    /// valid `snapshot-v1` on disk, and returns the second snapshot ID so `snapshot show`
    /// exercises `SuggestedLaunch` and presentation formatting offline.
    pub fn write_with_binary_advice(&mut self, sandbox: &Sandbox) -> (String, Value) {
        let initial_id = self.write_to_sandbox(sandbox);
        let out = sandbox.run(BIN_ALIAS, &["snapshot", "reassess", &initial_id, "--json"]);
        assert_eq!(
            out.status.code(),
            Some(3),
            "reassess failed: {}",
            stderr_str(&out)
        );
        let reassessment = parse_json(&out);
        let advice = reassessment
            .get("advice")
            .cloned()
            .expect("reassessment must include advice");
        self.report["assessment"]
            .as_object_mut()
            .unwrap()
            .insert("advice".into(), advice);
        self.finished_unix_ms += 1;
        let final_id = self.write_to_sandbox(sandbox);
        (final_id, reassessment)
    }
}

fn remove_if_null(obj: &mut serde_json::Map<String, Value>, key: &str) {
    if obj.get(key).is_some_and(Value::is_null) {
        obj.remove(key);
    }
}

fn remove_if_empty_arr(obj: &mut serde_json::Map<String, Value>, key: &str) {
    if obj
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        obj.remove(key);
    }
}

fn remove_if_false(obj: &mut serde_json::Map<String, Value>, key: &str) {
    if obj.get(key).and_then(Value::as_bool) == Some(false) {
        obj.remove(key);
    }
}

fn strip_skipped_fields(report: &mut Value) {
    let Some(obj) = report.as_object_mut() else {
        return;
    };
    if let Some(guard) = obj.get_mut("guard").and_then(Value::as_object_mut) {
        remove_if_null(guard, "insight");
    }
    if let Some(sys) = obj.get_mut("system").and_then(Value::as_object_mut) {
        remove_if_null(sys, "pci_inventory");
        remove_if_empty_arr(sys, "vulkan_devices");
        remove_if_null(sys, "host_capabilities");
        if let Some(hc) = sys
            .get_mut("host_capabilities")
            .and_then(Value::as_object_mut)
        {
            remove_if_null(hc, "distro");
            for b in [
                "ntsync_device",
                "sched_ext_active",
                "pipewire_present",
                "game_performance_installed",
                "gamemoderun_installed",
                "mangohud_installed",
                "gamescope_installed",
            ] {
                remove_if_false(hc, b);
            }
        }
        if let Some(vds) = sys.get_mut("vulkan_devices").and_then(Value::as_array_mut) {
            for vd in vds {
                if let Some(m) = vd.as_object_mut() {
                    remove_if_null(m, "driver_version");
                    remove_if_empty_arr(m, "extensions");
                }
            }
        }
        if let Some(gpus) = sys.get_mut("gpus").and_then(Value::as_array_mut) {
            for gpu in gpus {
                if let Some(m) = gpu.as_object_mut() {
                    remove_if_null(m, "name");
                }
            }
        }
    }
    if let Some(runner) = obj.get_mut("runner").and_then(Value::as_object_mut) {
        for key in ["selection", "execution", "app_defaults", "capabilities"] {
            remove_if_null(runner, key);
        }
        for key in ["components", "local_protonfixes"] {
            remove_if_empty_arr(runner, key);
        }
        if let Some(rc) = runner
            .get_mut("capabilities")
            .and_then(Value::as_object_mut)
        {
            remove_if_empty_arr(rc, "supported_vars");
        }
        if let Some(rad) = runner
            .get_mut("app_defaults")
            .and_then(Value::as_object_mut)
        {
            remove_if_empty_arr(rad, "vkd3d_config_tokens");
        }
        if let Some(pfs) = runner
            .get_mut("local_protonfixes")
            .and_then(Value::as_array_mut)
        {
            for pf in pfs {
                if let Some(w) = pf
                    .as_object_mut()
                    .and_then(|m| m.get_mut("workarounds"))
                    .and_then(Value::as_object_mut)
                {
                    for key in [
                        "vkd3d_config_tokens",
                        "env_vars",
                        "protontricks",
                        "winedll_overrides",
                        "flags",
                    ] {
                        remove_if_empty_arr(w, key);
                    }
                }
            }
        }
    }
    if let Some(launch) = obj.get_mut("launch").and_then(Value::as_object_mut) {
        remove_if_null(launch, "launcher_configuration");
        for key in ["environment_layers", "goverlay_profiles", "wrapper_files"] {
            remove_if_empty_arr(launch, key);
        }
        if let Some(facts) = launch.get_mut("facts").and_then(Value::as_object_mut) {
            remove_if_null(facts, "runner_script");
            remove_if_null(facts, "bundled_low_latency");
            if let Some(features) = facts.get_mut("features").and_then(Value::as_object_mut) {
                remove_if_null(features, "saved_frame_generation_enabled");
            }
        }
        if let Some(lc) = launch.get_mut("chain").and_then(Value::as_object_mut) {
            remove_if_empty_arr(lc, "gamescope");
            remove_if_null(lc, "steam_wrapper_argument");
            remove_if_empty_arr(lc, "trailing_args");
            remove_if_false(lc, "omitted_trailing_args");
            remove_if_null(lc, "fgmod_invocation");
            if let Some(gs) = lc.get_mut("gamescope").and_then(Value::as_array_mut) {
                for item in gs {
                    if let Some(m) = item.as_object_mut() {
                        remove_if_empty_arr(m, "flags");
                    }
                }
            }
        }
        if let Some(lc) = launch
            .get_mut("launcher_configuration")
            .and_then(Value::as_object_mut)
        {
            remove_if_null(lc, "wine");
        }
    }
    if let Some(cfg) = obj.get_mut("configuration").and_then(Value::as_object_mut) {
        for key in ["pacing", "graphics", "proton"] {
            remove_if_empty_arr(cfg, key);
        }
    }
    if let Some(insp) = obj.get_mut("inspection").and_then(Value::as_object_mut) {
        for key in [
            "mod_hygiene",
            "d3d12_crash_evidence",
            "controllers",
            "session_log",
        ] {
            remove_if_null(insp, key);
        }
        remove_if_empty_arr(insp, "anti_cheat_hints");
        if insp
            .get("game_probes")
            .and_then(Value::as_object)
            .is_some_and(|m| m.is_empty())
        {
            insp.remove("game_probes");
        }
        if let Some(goal) = insp.get_mut("goal").and_then(Value::as_object_mut) {
            remove_if_null(goal, "target_fps");
            remove_if_false(goal, "maximum_fps");
        }
        if insp
            .get("goal")
            .and_then(Value::as_object)
            .is_some_and(|m| m.is_empty())
        {
            insp.remove("goal");
        }
        if let Some(ctrl) = insp.get_mut("controllers").and_then(Value::as_object_mut) {
            remove_if_empty_arr(ctrl, "name_only");
            remove_if_empty_arr(ctrl, "ananicy_configs");
            remove_if_null(ctrl, "game_rules");
            remove_if_null(ctrl, "power");
            remove_if_null(ctrl, "falcond");
        }
        if let Some(mh) = insp.get_mut("mod_hygiene").and_then(Value::as_object_mut) {
            remove_if_empty_arr(mh, "anti_cheat_engines");
            remove_if_empty_arr(mh, "artifacts");
            if let Some(arts) = mh.get_mut("artifacts").and_then(Value::as_array_mut) {
                for art in arts {
                    if let Some(m) = art.as_object_mut() {
                        remove_if_false(m, "is_directory");
                    }
                }
            }
        }
    }
    if let Some(assess) = obj.get_mut("assessment").and_then(Value::as_object_mut) {
        remove_if_null(assess, "advice_context");
        remove_if_null(assess, "advice");
        if let Some(ctx) = assess
            .get_mut("advice_context")
            .and_then(Value::as_object_mut)
        {
            remove_if_false(ctx, "proton_options_checked");
        }
        if let Some(adv) = assess.get_mut("advice").and_then(Value::as_object_mut)
            && let Some(findings) = adv.get_mut("findings").and_then(Value::as_array_mut)
        {
            for f in findings {
                if let Some(m) = f.as_object_mut() {
                    remove_if_null(m, "proposed_action");
                }
            }
        }
    }
}
