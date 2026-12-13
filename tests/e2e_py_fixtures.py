"""Opaque-box E2E Python test fixtures, process/inotify helpers, and Xvfb/AT-SPI2 bridge.

Compatible with `python3 -I -B` (no implicit sys.path imports; loaded via
`importlib.util.spec_from_file_location`). Interacts exclusively with compiled
binaries (`gamesetupadvisor`, `gsadvisor`, `gsadvisor-desktop`) via argv,
environment variables, stdin/stdout/stderr, exit codes, synthetic filesystems,
inotify, AT-SPI2, X11, and PNG screenshot capture.
"""

from __future__ import annotations

import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
PRIVATE_MARKERS = (
    "SYNTHETIC_SECRET_DO_NOT_EXPORT",
    "PRIVATE-INSTALL",
    "PRIVATE-GAME-PATH",
    "76561199999999999",
)
GUARD_RECOVERY = {
    "target-running": "The selected game is running. Close the game, then choose Retry.",
    "startup-abort": "A game process was detected during collection. Close the game, then choose Retry. Advice from this attempt is withheld.",
    "visibility-incomplete": "A process could not be read consistently, so collection stopped. Choose Retry; if it repeats, copy Assessment details.",
    "host-visibility": "Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then choose Retry.",
    "monitor-stale": "Game monitoring stopped updating, so collection stopped. Choose Retry to start a new guarded attempt. Advice from this attempt is withheld.",
    "invalid-guard-target": "The selected installation could not be validated. Choose Refresh library and select it again.",
    "invalid-target": "Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged.",
}
ALLOWED_STDERR_PREFIXES = (
    "GSA_DISPLAY_BACKEND=",
    "GSA_DISPLAY_UNAVAILABLE",
    "MESA-EGL: warning: DRI3 error:",
    "MESA-EGL: warning: Ensure your X server supports DRI3",
)
ALLOWED_STDERR_SUBSTRINGS = (
    "gdk_frame_timings_submitted() called on submitted frame.",
)
CRITICAL_OR_WARNING_TOKENS = (
    "Gtk-CRITICAL",
    "Gtk-WARNING",
    "Adwaita-CRITICAL",
    "Adwaita-WARNING",
    "GLib-GObject-CRITICAL",
    "GLib-GObject-WARNING",
    "GLib-CRITICAL",
    "GLib-WARNING",
    "Gdk-CRITICAL",
    "Gdk-WARNING",
    "Pango-CRITICAL",
    "Pango-WARNING",
    "FATAL-CRITICALS",
)
WORKER_FLAG = b"--__inspection-worker-v1"


class RequiredUnavailable(Exception):
    """A required prerequisite/positive was not exercised; never a passing skip."""


def temp_parent() -> Path | None:
    """Prefer target/ (matching existing scripts) when writable so /tmp stays clean."""
    target = ROOT / "target"
    if target.is_dir() and os.access(target, os.W_OK | os.X_OK):
        return target
    return None


def make_temp_dir(prefix: str = "gsa-e2e-") -> tempfile.TemporaryDirectory[str]:
    parent = temp_parent()
    return tempfile.TemporaryDirectory(prefix=prefix, dir=str(parent) if parent else None)


def require_live_host() -> bool:
    return os.environ.get("GSA_REQUIRE_LIVE_HOST") == "1"


def resolve_binary(name: str) -> Path:
    candidates: list[Path] = []
    cargo_target = os.environ.get("CARGO_TARGET_DIR")
    if cargo_target:
        candidates.append(Path(cargo_target) / "debug" / name)
        candidates.append(Path(cargo_target) / "release" / name)
    candidates.append(ROOT / "target" / "debug" / name)
    candidates.append(ROOT / "target" / "release" / name)
    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            return cand.resolve()
    cargo = shutil.which("cargo")
    if cargo:
        meta = subprocess.run(
            [cargo, "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if meta.returncode == 0:
            tdir = Path(json.loads(meta.stdout)["target_directory"])
            for profile in ("debug", "release"):
                cand = tdir / profile / name
                if cand.is_file() and os.access(cand, os.X_OK):
                    return cand.resolve()
    raise FileNotFoundError(
        f"Compiled binary '{name}' not found; run `cargo build --locked --workspace --all-features --bins`"
    )


def isolated_env(
    sandbox: Path,
    *,
    path: str = "",
    session_type: str = "wayland",
    extra: dict[str, str] | None = None,
) -> dict[str, str]:
    dirs = {}
    for var, sub in (
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_RUNTIME_DIR", "runtime"),
    ):
        d = sandbox / sub
        d.mkdir(parents=True, mode=0o700, exist_ok=True)
        dirs[var] = str(d)
    env = {
        **dirs,
        "PATH": path,
        "LANG": "C.UTF-8",
        "TMPDIR": dirs["XDG_RUNTIME_DIR"],
        "XDG_SESSION_TYPE": session_type,
    }
    if extra:
        env.update(extra)
    return env


def run_cli(
    binary: Path,
    args: list[str],
    env: dict[str, str],
    cwd: Path,
    *,
    timeout: int = 30,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(binary), *args],
        env=env,
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def terminate_proc(proc: subprocess.Popen[object] | None) -> None:
    if proc is None:
        return
    if proc.poll() is None:
        proc.kill()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        pass


def fingerprint(root: Path) -> dict[str, tuple[int, int, int, int, str | None]]:
    entries: dict[str, tuple[int, int, int, int, str | None]] = {}
    for path in [root, *sorted(root.rglob("*"))]:
        try:
            info = path.lstat()
        except FileNotFoundError:
            continue
        digest = None
        if path.is_file() and not path.is_symlink():
            with path.open("rb") as f:
                digest = hashlib.file_digest(f, "sha256").hexdigest()
        entries[str(path.relative_to(root))] = (
            info.st_mode,
            info.st_size,
            info.st_mtime_ns,
            info.st_ctime_ns,
            digest,
        )
    return entries


def outside_xdg_fingerprint(sandbox: Path) -> dict[str, tuple[int, int, int, int, str | None]]:
    return {
        name: val
        for name, val in fingerprint(sandbox).items()
        if name not in ("config", "data", "state", "cache", "runtime")
        and Path(name).parts[:2]
        not in (
            ("config", "gamesetupadvisor"),
            ("data", "gamesetupadvisor"),
            ("state", "gamesetupadvisor"),
        )
    }


def install_path_traps(trap_dir: Path) -> Path:
    trap_dir.mkdir(parents=True, exist_ok=True)
    log = trap_dir / "invocations.log"
    for tool in ("sudo", "pkexec", "su"):
        script = trap_dir / tool
        script.write_text(
            f"#!/bin/sh\necho {tool} >> {json.dumps(str(log))}\nexit 99\n"
        )
        script.chmod(0o755)
    return log


class ReadWatch:
    """Inotify IN_OPEN (0x20) watcher proving files were never opened."""

    def __init__(self, game: Path | list[Path] | None = None, *, paths: list[Path] | None = None):
        libc = ctypes.CDLL(None, use_errno=True)
        self.fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
        if self.fd < 0:
            raise RequiredUnavailable("Cannot observe fixture read boundary")
        self.watches: dict[int, Path] = {}
        if paths is not None:
            targets = list(paths)
        elif isinstance(game, Path):
            targets = list(game.iterdir())
        elif game is not None:
            targets = list(game)
        else:
            self.close()
            raise ValueError("ReadWatch requires game or paths")
        for path in targets:
            wd = libc.inotify_add_watch(self.fd, os.fsencode(path), 0x20)
            if wd < 0:
                self.close()
                raise RequiredUnavailable("Cannot watch synthetic content")
            self.watches[wd] = path

    def opened_paths(self) -> list[Path]:
        found: list[Path] = []
        while True:
            try:
                events = os.read(self.fd, 65536)
            except BlockingIOError:
                break
            if not events:
                break
            offset = 0
            while offset < len(events):
                if len(events) - offset < 16:
                    raise AssertionError("Incomplete inotify evidence")
                wd, mask, _, size = struct.unpack_from("iIII", events, offset)
                if mask & 0x4000:
                    raise AssertionError("Inotify observation overflow")
                if wd not in self.watches:
                    raise AssertionError("Unowned inotify event")
                if mask & 0x20:
                    found.append(self.watches[wd])
                offset += 16 + size
            if offset != len(events):
                raise AssertionError("Invalid inotify evidence")
            if len(events) < 32768:
                break
        return found

    def opened(self) -> bool:
        return bool(self.opened_paths())

    def close(self) -> None:
        if self.fd >= 0:
            os.close(self.fd)
            self.fd = -1


def private_environment(sandbox: Path, endpoint: str | None = None) -> dict[str, str]:
    env = {
        "PATH": "",
        "LANG": "C.UTF-8",
        "GSETTINGS_BACKEND": "memory",
        "GSK_RENDERER": "cairo",
        # Documented AT-SPI selection: a private bus has no systemd user manager.
        "ATSPI_DBUS_IMPLEMENTATION": "dbus-daemon",
    }
    for name, directory in (
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_RUNTIME_DIR", "runtime"),
    ):
        path = sandbox / directory
        path.mkdir(mode=0o700, exist_ok=True)
        env[name] = str(path)
    if endpoint:
        env["WAYLAND_DISPLAY"] = endpoint
    return env


def _resolve_atspi_bus_launcher() -> str:
    for candidate in (
        "/usr/libexec/at-spi-bus-launcher",
        "/usr/lib/at-spi-bus-launcher",
        "/usr/lib/at-spi2-core/at-spi-bus-launcher",
    ):
        if Path(candidate).is_file():
            return candidate
    service = Path("/usr/share/dbus-1/services/org.a11y.Bus.service")
    if service.is_file():
        for line in service.read_text(errors="ignore").splitlines():
            if line.startswith("Exec="):
                exe = line.split("=", 1)[1].strip().split()[0]
                if Path(exe).is_file():
                    return exe
    return "/usr/lib/at-spi-bus-launcher"


def private_bus_config(sandbox: Path) -> Path:
    """Only activate accessibility, not desktop portals or user autostart services."""
    runtime = sandbox / "runtime"
    runtime.mkdir(mode=0o700, exist_ok=True)
    services = runtime / "services"
    services.mkdir(mode=0o700, exist_ok=True)
    launcher = _resolve_atspi_bus_launcher()
    (services / "org.a11y.Bus.service").write_text(
        f"[D-BUS Service]\nName=org.a11y.Bus\nExec={launcher}\n"
    )
    config = runtime / "session.conf"
    config.write_text(
        "<busconfig><type>session</type><auth>EXTERNAL</auth>"
        f"<listen>unix:path={runtime}/session-bus</listen>"
        f"<servicedir>{services}</servicedir>"
        '<policy context="default"><allow send_destination="*"/>'
        '<allow receive_sender="*"/><allow own="*"/></policy></busconfig>'
    )
    return config


def process_identity(pid: int) -> dict[str, int | bytes] | None:
    try:
        data = Path(f"/proc/{pid}/stat").read_bytes()
        fields = data[data.rindex(b")") + 2 :].split()
        return {
            "state": fields[0],
            "parent": int(fields[1]),
            "group": int(fields[2]),
            "start": int(fields[19]),
        }
    except (FileNotFoundError, ProcessLookupError, ValueError):
        return None


class OwnedWorker:
    def __init__(self, pid: int, identity: dict[str, int | bytes]):
        self.pid = pid
        self.identity = identity
        self.fd = os.pidfd_open(pid)

    def same_process(self) -> dict[str, int | bytes] | None:
        cur = process_identity(self.pid)
        return cur if cur and cur["start"] == self.identity["start"] else None

    def live(self) -> bool:
        cur = self.same_process()
        return bool(cur and cur["state"] != b"Z")

    def send(self, sig: int) -> None:
        signal.pidfd_send_signal(self.fd, sig)

    def wait_dead(self, *, timeout: float = 3.0) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            cur = self.same_process()
            if cur is None or cur["state"] == b"Z":
                return True
            time.sleep(0.005)
        return False

    def close(self) -> None:
        try:
            if self.live():
                signal.pidfd_send_signal(self.fd, signal.SIGKILL)
        except OSError:
            pass
        finally:
            os.close(self.fd)


def wait_worker(parent: subprocess.Popen[object], binary: Path, *, timeout: float = 10.0) -> OwnedWorker | None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline and parent.poll() is None:
        try:
            tasks = list(Path(f"/proc/{parent.pid}/task").iterdir())
        except (FileNotFoundError, ProcessLookupError):
            break
        pids: set[int] = set()
        for task in tasks:
            try:
                pids.update(int(p) for p in (task / "children").read_bytes().split())
            except (FileNotFoundError, ProcessLookupError):
                continue
        for pid in pids:
            cur = process_identity(pid)
            if not cur or cur["state"] == b"Z":
                continue
            try:
                cmd = Path(f"/proc/{pid}/cmdline").read_bytes()
                if WORKER_FLAG in cmd and Path(f"/proc/{pid}/exe").samefile(binary):
                    return OwnedWorker(pid, cur)
            except (FileNotFoundError, ProcessLookupError, OSError):
                continue
        time.sleep(0.003)
    return None


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def encode_appinfo_v28(records: dict[int, dict]) -> bytes:
    def object_bytes(value: dict) -> bytes:
        out = bytearray()
        for key, item in value.items():
            tag = 0 if isinstance(item, dict) else 2 if isinstance(item, int) else 1
            out += bytes([tag]) + key.encode() + b"\0"
            if tag == 0:
                out += object_bytes(item)
            elif tag == 2:
                out += struct.pack("<i", item)
            else:
                out += item.encode() + b"\0"
        return bytes(out) + b"\x08"

    result = bytearray(struct.pack("<II", 0x07564428, 1))
    for app_id, value in records.items():
        record = bytes(60) + object_bytes({"appinfo": {"appid": app_id, **value}})
        result += struct.pack("<II", app_id, len(record)) + record
    return bytes(result + bytes(4))


def compute_steam_key(app_id: str, install_dir: Path, *, flatpak: bool = False) -> str:
    prefix = "steam-flatpak" if flatpak else "steam-native"
    digest = hashlib.sha256(app_id.encode() + os.fsencode(install_dir)).hexdigest()[:12]
    return f"{prefix}-{app_id}-{digest}"


def build_steam_minimal(sandbox: Path, *, title: str = "Synthetic Observatory Ω") -> tuple[Path, str, str]:
    steam = sandbox / "data/Steam"
    apps = steam / "steamapps"
    game = apps / "common/PRIVATE-INSTALL"
    game.mkdir(parents=True, exist_ok=True)
    write_text(apps / "libraryfolders.vdf", '"libraryfolders" {}')
    write_text(
        apps / "appmanifest_900000001.acf",
        f'"AppState" {{ "appid" "900000001" "name" {json.dumps(title, ensure_ascii=False)} '
        '"installdir" "PRIVATE-INSTALL" "buildid" "100" }',
    )
    write_text(
        steam / "userdata/76561199999999999/config/localconfig.vdf",
        '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { '
        '"900000001" { "LaunchOptions" "TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT %command%" } } } } } }',
    )
    write_text(game / "dxvk.conf", "dxgi.maxFrameLatency = 2\nTOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT\n")
    pe = (ROOT / "tests/fixtures/pe/pe64.bin").read_bytes()
    (game / "synthetic.exe").write_bytes(pe)
    key = compute_steam_key("900000001", game)
    return game, key, hashlib.sha256(pe).hexdigest()


def build_steam_game(
    sandbox: Path,
    *,
    app_id: str = "900000001",
    title: str = "Synthetic Observatory",
    installdir: str = "PRIVATE-INSTALL",
    launch_options: str = "TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT %command%",
    compat_tool: str = "synthetic",
    flatpak: bool = False,
    proton_vars: list[str] | None = None,
    with_eac: bool = False,
    with_battleye: bool = False,
    with_dlss: bool = False,
    with_xess: bool = False,
    with_fsr: bool = False,
    with_cover: bool = False,
    bits: int = 64,
    extra_dxvk_conf: str = "dxgi.maxFrameLatency = 2\n",
) -> tuple[Path, str, str]:
    if flatpak:
        steam = sandbox / "home/.var/app/com.valvesoftware.Steam/data/Steam"
    else:
        steam = sandbox / "data/Steam"
    apps = steam / "steamapps"
    game = apps / "common" / installdir
    game.mkdir(parents=True, exist_ok=True)
    write_text(apps / "libraryfolders.vdf", '"libraryfolders" {}')
    write_text(
        apps / f"appmanifest_{app_id}.acf",
        f'"AppState" {{ "appid" "{app_id}" "name" {json.dumps(title)} '
        f'"installdir" {json.dumps(installdir)} "buildid" "100" }}',
    )
    write_text(
        steam / "userdata/76561199999999999/config/localconfig.vdf",
        '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { '
        f'"{app_id}" {{ "LaunchOptions" {json.dumps(launch_options)} }} }} }} }} }} }}',
    )
    write_text(
        steam / "config/config.vdf",
        '"InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { '
        f'"0" {{ "name" {json.dumps(compat_tool)} }} }} }} }} }} }}',
    )
    (steam / "appcache").mkdir(parents=True, exist_ok=True)
    (steam / "appcache/appinfo.vdf").write_bytes(
        encode_appinfo_v28(
            {
                int(app_id): {"common": {"oslist": "windows", "type": "Game"}},
                891390: {"extended": {"app_mappings": {}, "compat_tools": {}}},
            }
        )
    )
    runner = steam / "compatibilitytools.d" / compat_tool
    write_text(
        runner / "compatibilitytool.vdf",
        f'"compatibilitytools" {{ "compat_tools" {{ {json.dumps(compat_tool)} {{ "install_path" "." }} }} }}',
    )
    write_text(runner / "version", "proton-10.0-cachyos")
    vars_list = proton_vars or [
        "PROTON_USE_NTSYNC",
        "PROTON_ENABLE_WAYLAND",
        "PROTON_ENABLE_HDR",
        "PROTON_DLSS_UPGRADE",
        "PROTON_FSR4_UPGRADE",
        "PROTON_XESS_UPGRADE",
        "PROTON_LOCAL_SHADER_CACHE",
        "PROTON_USE_WOW64",
        "PROTON_USE_PIPEWIRE",
        "PROTON_DXVK_D3D8",
    ]
    write_text(runner / "proton", "#!/bin/sh\n" + "\n".join(f"# {v}" for v in vars_list) + "\n")
    revision = "0123456789abcdef0123456789abcdef01234567"
    for comp, rec in (
        ("dxvk", f" {revision} dxvk (v3.1.1)\n"),
        ("vkd3d-proton", f"+{revision} vkd3d-proton (v3.1-7-g0123456)\n"),
        ("nvapi", f" {revision} dxvk-nvapi (v0.9.3)\n"),
    ):
        write_text(runner / f"files/lib/wine/{comp}/version", rec)

    pe_bytes = (ROOT / f"tests/fixtures/pe/pe{bits}.bin").read_bytes()
    exe = game / "synthetic.exe"
    exe.write_bytes(pe_bytes)
    if extra_dxvk_conf:
        write_text(game / "dxvk.conf", extra_dxvk_conf + "\nTOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT\n")
    if with_eac:
        eac = game / "EasyAntiCheat/EasyAntiCheat_EOS.exe"
        eac.parent.mkdir(parents=True, exist_ok=True)
        eac.write_bytes(pe_bytes)
    if with_battleye:
        be = game / "BattlEye/BEClient_x64.dll"
        be.parent.mkdir(parents=True, exist_ok=True)
        be.write_bytes(pe_bytes)
    if with_dlss:
        (game / "nvngx_dlss.dll").write_bytes(pe_bytes)
        (game / "sl.interposer.dll").write_bytes(pe_bytes)
    if with_xess:
        (game / "libxess.dll").write_bytes(pe_bytes)
    if with_fsr:
        (game / "amd_fidelityfx_dx12.dll").write_bytes(pe_bytes)
    if with_cover:
        cover_src = ROOT / "tests/fixtures/steam/library_capsule.jpg"
        if cover_src.is_file():
            cover_dst = steam / f"appcache/librarycache/{app_id}" / ("a" * 40) / "library_capsule.jpg"
            cover_dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(cover_src, cover_dst)
    key = compute_steam_key(app_id, game, flatpak=flatpak)
    return game, key, hashlib.sha256(pe_bytes).hexdigest()


def build_lutris_game(
    sandbox: Path,
    *,
    slug: str = "lutris-synth",
    title: str = "Lutris Synthetic",
    flatpak: bool = False,
    gamemode: bool = True,
    env_vars: dict[str, str] | None = None,
) -> Path:
    if flatpak:
        base_cfg = sandbox / "home/.var/app/net.lutris.Lutris/config/lutris"
        base_data = sandbox / "home/.var/app/net.lutris.Lutris/data/lutris"
    else:
        base_cfg = sandbox / "config/lutris"
        base_data = sandbox / "data/lutris"
    base_cfg.mkdir(parents=True, exist_ok=True)
    base_data.mkdir(parents=True, exist_ok=True)
    game_dir = sandbox / "games" / slug
    game_dir.mkdir(parents=True, exist_ok=True)
    pe = (ROOT / "tests/fixtures/pe/pe64.bin").read_bytes()
    (game_dir / "Game.exe").write_bytes(pe)
    env_block = ""
    if env_vars:
        env_block = "  env:\n" + "".join(f"    {k}: {json.dumps(v)}\n" for k, v in env_vars.items())
    sys_block = "system:\n  gamemode: true\n" if gamemode else "system:\n  gamemode: false\n"
    yml = (
        "runner: wine\n"
        "game:\n"
        f"  exe: {game_dir / 'Game.exe'}\n"
        + sys_block
        + env_block
    )
    write_text(base_cfg / f"games/{slug}.yml", yml)
    write_text(base_data / f"games/{slug}.yml", yml)
    db = sqlite3.connect(base_data / "pga.db")
    db.executescript(
        "CREATE TABLE IF NOT EXISTS games(id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER);"
        "CREATE TABLE IF NOT EXISTS categories(id INTEGER PRIMARY KEY, name TEXT);"
        "CREATE TABLE IF NOT EXISTS games_categories(game_id INTEGER, category_id INTEGER);"
    )
    db.execute(
        "INSERT INTO games(name, configpath, installed) VALUES (?, ?, 1)",
        (title, slug),
    )
    db.commit()
    db.close()
    return game_dir


def build_heroic_game(
    sandbox: Path,
    *,
    app_name: str = "HeroicSynth",
    title: str = "Heroic Synthetic",
    flatpak: bool = False,
    env_vars: dict[str, str] | None = None,
) -> Path:
    if flatpak:
        heroic = sandbox / "home/.var/app/com.heroicgameslauncher.hgl/config/heroic"
    else:
        heroic = sandbox / "config/heroic"
    game_dir = sandbox / "games" / app_name
    game_dir.mkdir(parents=True, exist_ok=True)
    (game_dir / "Game.exe").write_bytes((ROOT / "tests/fixtures/pe/pe64.bin").read_bytes())
    write_text(
        heroic / "legendaryConfig/legendary/installed.json",
        json.dumps(
            {
                app_name: {
                    "app_name": app_name,
                    "title": title,
                    "install_path": str(game_dir),
                    "executable": "Game.exe",
                    "platform": "Windows",
                }
            }
        ),
    )
    cfg = {
        app_name: {
            "enviromentOptions": [{"key": k, "value": v} for k, v in (env_vars or {}).items()],
            "useGameMode": True,
        }
    }
    write_text(heroic / f"GamesConfig/{app_name}.json", json.dumps(cfg))
    return game_dir


def build_faugus_game(
    sandbox: Path,
    *,
    game_id: str = "faugus-synth",
    title: str = "Faugus Synthetic",
    flatpak: bool = False,
    launch_args: str = "",
    env_vars: dict[str, str] | None = None,
) -> Path:
    if flatpak:
        faugus_cfg = sandbox / "home/.var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher"
        faugus_data = sandbox / "home/.var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher"
    else:
        faugus_cfg = sandbox / "config/faugus-launcher"
        faugus_data = sandbox / "data/faugus-launcher"
    game_dir = sandbox / "games" / game_id
    game_dir.mkdir(parents=True, exist_ok=True)
    (game_dir / "Game.exe").write_bytes((ROOT / "tests/fixtures/pe/pe64.bin").read_bytes())
    games_payload = [
        {
            "gameid": game_id,
            "title": title,
            "path": str(game_dir / "Game.exe"),
            "prefix": str(sandbox / "prefixes" / game_id),
            "runner": "Default",
            "launch_arguments": launch_args,
            "game_arguments": "",
            "pre_launch": "",
            "post_launch": "",
            "addapp": "",
        }
    ]
    write_text(faugus_cfg / "games.json", json.dumps(games_payload))
    write_text(faugus_data / "games.json", json.dumps(games_payload))
    write_text(
        faugus_cfg / "config.json",
        json.dumps({"default-runner": "Synthetic-Proton", "default-prefix": str(sandbox / "prefixes"), "mangohud": False, "gamemode": True}),
    )
    if env_vars:
        write_text(faugus_cfg / "envar.json", json.dumps({game_id: env_vars}))
    return game_dir


def canonical_json_bytes(value: object) -> bytes:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True).encode("utf-8")


def build_synthetic_snapshot(
    gsadvisor_bin: Path,
    env: dict[str, str],
    cwd: Path,
    game_key: str,
    *,
    started_ms: int = 1_700_000_000_000,
    finished_ms: int = 1_700_000_001_000,
    status: str = "partial",
    guard_state: str = "completed",
    guard_reason: str | None = None,
    session: str = "wayland",
    distro: str = "cachyos",
    gpus: list[dict] | None = None,
    vulkan_devices: list[dict] | None = None,
    host_capabilities: dict | None = None,
    runner_capabilities: dict | None = None,
    runner_components: list[dict] | None = None,
    runner_fact: dict | None = None,
    binaries: list[dict] | None = None,
    anti_cheat_hints: list[str] | None = None,
    launch_chain: dict | None = None,
    proton_configuration: list[dict] | None = None,
    graphics_configuration: list[dict] | None = None,
    observations: list[dict] | None = None,
    advice_context: dict | None = None,
    launcher_configuration: dict | None = None,
    execution_override: dict | None = None,
    integration_override: dict | None = None,
    run_reassess: bool = True,
) -> tuple[str, dict]:
    """Create a schema-valid, canonically hashed snapshot-v1.json in $XDG_DATA_HOME."""
    save_res = run_cli(gsadvisor_bin, ["snapshot", "save", game_key, "--json"], env, cwd)
    if save_res.returncode not in (0, 3, 4, 5):
        raise AssertionError(f"Base snapshot save failed ({save_res.returncode}): {save_res.stderr}")
    base_snap = json.loads(save_res.stdout)
    base_id = base_snap["id"]
    snap_dir = Path(env["XDG_DATA_HOME"]) / "gamesetupadvisor/snapshots"
    base_file = snap_dir / f"{base_id}.json"
    if base_file.exists():
        base_file.unlink()

    cap = base_snap["capture"]
    cap["started_unix_ms"] = started_ms
    cap["finished_unix_ms"] = finished_ms
    rep = cap["report"]
    rep["status"] = status
    rep["guard"] = {
        "state": guard_state,
        "reason": guard_reason,
        "transitions": [
            {"state": "preflight", "elapsed_ms": 1},
            {"state": "monitoring", "elapsed_ms": 2},
            {"state": guard_state, "elapsed_ms": 3},
        ],
        "partial_insight_processes": 0,
        "poll_ms": 100,
        "stale_ms": 250,
        "maximum_scan_ms": 500,
    }
    if integration_override is not None:
        rep["integration"] = integration_override
    runner_sec = rep.setdefault("runner", {})
    launch_sec = rep.setdefault("launch", {})
    config_sec = rep.setdefault("configuration", {})
    inspect_sec = rep.setdefault("inspection", {})
    evidence_sec = rep.setdefault("evidence", {})
    assess_sec = rep.setdefault("assessment", {})

    runner_sec["execution"] = execution_override or {
        "compatibility": "windows_compatibility",
        "platform": "windows",
        "source": None,
        "steam_runtime": None,
    }
    if launcher_configuration is not None:
        launch_sec["launcher_configuration"] = launcher_configuration
    launch_sec["chain"] = launch_chain or {"status": "supported", "wrappers": ["gamemode"]}
    evidence_sec["observations"] = observations if observations is not None else [
        {
            "source": "steam.launch_options",
            "method": "configuration",
            "kind": "configured",
            "sha256": "0" * 64,
        }
    ]
    ac_raw = dict(advice_context) if advice_context is not None else {
        "environment": {},
        "proton_options_checked": True,
        "steam_app_id": 900000001,
    }
    if not ac_raw.get("proton_options_checked"):
        ac_raw.pop("proton_options_checked", None)
    assess_sec["advice_context"] = ac_raw
    if proton_configuration:
        config_sec["proton"] = proton_configuration
    if graphics_configuration:
        config_sec["graphics"] = graphics_configuration
    rep["system"]["session"] = session
    rep["system"]["gpus"] = gpus if gpus is not None else [
        {
            "vendor": "nvidia",
            "pci_device": "2c02",
            "driver": "nvidia",
            "driver_version": "620.73.04",
        }
    ]
    vd = vulkan_devices if vulkan_devices is not None else [
        {
            "vendor": "nvidia",
            "pci_device": "2c02",
            "api_version": "1.4.357",
            "driver_id": "nvidia_proprietary",
            "driver_version": "620.73.4.0",
            "extensions": ["ext_descriptor_heap", "nv_low_latency2"],
        }
    ]
    if vd:
        clean_vd = []
        for dev in vd:
            d = {
                "vendor": dev["vendor"],
                "pci_device": dev["pci_device"],
                "api_version": dev["api_version"],
                "driver_id": dev["driver_id"],
                "driver_version": dev.get("driver_version"),
            }
            if dev.get("extensions"):
                d["extensions"] = dev["extensions"]
            clean_vd.append(d)
        rep["system"]["vulkan_devices"] = clean_vd
    else:
        rep["system"].pop("vulkan_devices", None)

    hc_raw = host_capabilities
    if hc_raw is None and distro:
        hc_raw = {
            "distro": distro,
            "ntsync_device": True,
            "sched_ext_active": True,
            "pipewire_present": True,
            "game_performance_installed": True,
            "gamemoderun_installed": True,
            "mangohud_installed": True,
            "gamescope_installed": True,
        }
    if hc_raw:
        hc_clean = {k: v for k, v in hc_raw.items() if (v is not None and v is not False)}
        if hc_clean:
            rep["system"]["host_capabilities"] = hc_clean
        else:
            rep["system"].pop("host_capabilities", None)
    else:
        rep["system"].pop("host_capabilities", None)

    if runner_capabilities is not None:
        rc_clean = {"script_scanned": bool(runner_capabilities["script_scanned"])}
        if runner_capabilities.get("supported_vars"):
            rc_clean["supported_vars"] = list(runner_capabilities["supported_vars"])
        runner_sec["capabilities"] = rc_clean
    else:
        runner_sec["capabilities"] = {
            "script_scanned": True,
            "supported_vars": [
                "PROTON_USE_NTSYNC",
                "PROTON_ENABLE_WAYLAND",
                "PROTON_DLSS_UPGRADE",
                "PROTON_LOCAL_SHADER_CACHE",
                "PROTON_USE_PIPEWIRE",
                "PROTON_USE_WOW64",
                "PROTON_DXVK_D3D8",
            ],
        }
    if runner_components:
        runner_sec["components"] = runner_components
    if runner_fact is not None:
        launch_sec.setdefault("facts", {})["runner"] = runner_fact
    if anti_cheat_hints:
        inspect_sec["anti_cheat_hints"] = anti_cheat_hints
    if binaries is not None:
        inspect_sec["binaries"] = binaries
    else:
        inspect_sec["binaries"] = [
            {
                "area": "game",
                "role": "executable",
                "result": {
                    "slot": 1,
                    "identity": None,
                    "sha256": None,
                    "issue": None,
                    "evidence": {
                        "format": "pe32_plus",
                        "architecture": "x86_64",
                        "kind": "included",
                        "import_count": 1,
                        "export_count": 0,
                        "imported_libraries": ["d3d12"],
                        "imported_symbols": ["d3d12_create_device"],
                        "exported_symbols": [],
                        "fixed_version": None,
                        "configured_use": "unknown",
                        "runtime_use": "unknown",
                        "component_identity": "unknown",
                    },
                },
            },
            {
                "area": "game",
                "role": "dlss_component",
                "result": {
                    "slot": 2,
                    "identity": None,
                    "sha256": None,
                    "evidence": None,
                    "issue": None,
                },
            },
        ]

    sid = hashlib.sha256(canonical_json_bytes(cap)).hexdigest()
    snap_obj = {"schema_version": "v1", "envelope": "snapshot", "id": sid, "capture": cap}
    snap_path = snap_dir / f"{sid}.json"
    snap_path.write_bytes(canonical_json_bytes(snap_obj))
    snap_path.chmod(0o600)

    if run_reassess:
        reass_res = run_cli(gsadvisor_bin, ["snapshot", "reassess", sid, "--json"], env, cwd)
        if reass_res.returncode != 3:
            raise AssertionError(f"Reassess failed ({reass_res.returncode}): {reass_res.stderr}")
        reass = json.loads(reass_res.stdout)
        snap_path.unlink()
        assess_sec["advice"] = reass.get("advice")
        sid = hashlib.sha256(canonical_json_bytes(cap)).hexdigest()
        snap_obj = {"schema_version": "v1", "envelope": "snapshot", "id": sid, "capture": cap}
        snap_path = snap_dir / f"{sid}.json"
        snap_path.write_bytes(canonical_json_bytes(snap_obj))
        snap_path.chmod(0o600)

    show_res = run_cli(gsadvisor_bin, ["snapshot", "show", sid, "--json"], env, cwd)
    if show_res.returncode != 0:
        raise AssertionError(f"Synthetic snapshot rejected by store ({show_res.returncode}): {show_res.stderr}")
    return sid, snap_obj


def validate_desktop_stderr(stderr_text: str, *, expected_backend: str = "x11", forbidden: tuple[str, ...] = ()) -> None:
    if len(stderr_text.encode("utf-8", errors="replace")) > 1024 * 1024:
        raise AssertionError("Desktop stderr exceeded 1 MiB limit")
    for marker in (*PRIVATE_MARKERS, *forbidden):
        if marker and marker in stderr_text:
            raise AssertionError(f"Private marker leaked to desktop stderr: {marker}")
    backends = [line for line in stderr_text.splitlines() if line.startswith("GSA_DISPLAY_BACKEND=")]
    if backends != [f"GSA_DISPLAY_BACKEND={expected_backend}"]:
        raise AssertionError(f"Unexpected GSA_DISPLAY_BACKEND lines: {backends!r}; full stderr={stderr_text!r}")
    for line in stderr_text.splitlines():
        if any(sub in line for sub in ALLOWED_STDERR_SUBSTRINGS):
            continue
        if any(tok in line for tok in CRITICAL_OR_WARNING_TOKENS):
            raise AssertionError(f"GTK/Adwaita/GLib critical or warning emitted: {line!r}")


def validate_png_file(path: Path, *, min_width: int = 300, min_height: int = 300) -> tuple[int, int, int]:
    if not path.is_file():
        raise AssertionError(f"Screenshot missing: {path}")
    data = path.read_bytes()
    if len(data) < 1024:
        raise AssertionError(f"Screenshot suspiciously small ({len(data)} bytes): {path}")
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise AssertionError(f"Invalid PNG header in {path}")
    if data[12:16] != b"IHDR":
        raise AssertionError(f"Missing IHDR chunk in {path}")
    width, height = struct.unpack(">II", data[16:24])
    if width < min_width or height < min_height:
        raise AssertionError(f"PNG dimensions too small: {width}x{height} (< {min_width}x{min_height})")
    return width, height, len(data)


_BRIDGE_SCRIPT = r'''
import ctypes
import json
import os
import socket
import subprocess
import sys
import time

import gi
gi.require_version("Atspi", "2.0")
gi.require_version("Gio", "2.0")
from gi.repository import Atspi, Gio, GLib

PRIVATE = (
    "SYNTHETIC_SECRET_DO_NOT_EXPORT",
    "PRIVATE-INSTALL",
    "PRIVATE-GAME-PATH",
    "76561199999999999",
)
MAX_NODES = 10000

sock_path = sys.argv[1]
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.connect(sock_path)
reader = sock.makefile("r", encoding="utf-8")
writer = sock.makefile("w", encoding="utf-8")

bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
a11y_addr = bus.call_sync(
    "org.a11y.Bus",
    "/org/a11y/bus",
    "org.a11y.Bus",
    "GetAddress",
    None,
    None,
    Gio.DBusCallFlags.NONE,
    15000,
    None,
).unpack()[0]
Atspi.set_timeout(800, 15000)

procs = {}
last_snapshot = {}
clipboard_holder = None

def stop_clipboard_holder():
    global clipboard_holder
    if clipboard_holder is not None:
        if clipboard_holder.poll() is None:
            clipboard_holder.terminate()
            try:
                clipboard_holder.wait(timeout=2)
            except subprocess.TimeoutExpired:
                clipboard_holder.kill()
                clipboard_holder.wait(timeout=2)
        for pipe in (clipboard_holder.stdout, clipboard_holder.stderr):
            if pipe is not None:
                pipe.close()
        clipboard_holder = None

def read_clipboard():
    helper = (
        "import os, time, gi\n"
        "os.environ['GTK_A11Y']='none'\n"
        "gi.require_version('Gdk','4.0'); gi.require_version('Gtk','4.0')\n"
        "from gi.repository import Gdk, GLib, Gtk\n"
        "assert Gtk.init_check()\n"
        "res = {}\n"
        "def on_read(c, r):\n"
        "    try:\n"
        "        res['t'] = c.read_text_finish(r) or ''\n"
        "    except Exception:\n"
        "        res['t'] = ''\n"
        "Gdk.Display.get_default().get_clipboard().read_text_async(None, on_read)\n"
        "d = time.monotonic() + 3\n"
        "while 't' not in res and time.monotonic() < d:\n"
        "    GLib.MainContext.default().iteration(False); time.sleep(0.005)\n"
        "print(res.get('t', ''), end='')\n"
    )
    r = subprocess.run(["/usr/bin/python3", "-I", "-c", helper], env=dict(os.environ, GTK_A11Y="none"), capture_output=True, text=True, timeout=6)
    if r.returncode != 0:
        raise RuntimeError(f"Clipboard read failed: {r.stderr}")
    return r.stdout

def walk_tree(pid):
    desktop = Atspi.get_desktop(0)
    desktop.clear_cache()
    roots = []
    count = desktop.get_child_count()
    for i in range(count):
        r = desktop.get_child_at_index(i)
        if r is None:
            return None
        if r.get_process_id() == pid:
            roots.append(r)
    seen = set()
    rows = []
    while roots:
        node = roots.pop()
        if node is None or node in seen:
            continue
        seen.add(node)
        if len(seen) > MAX_NODES:
            raise AssertionError("AT-SPI node bound exceeded")
        node.clear_cache()
        if node.get_process_id() != pid:
            raise AssertionError("Unowned AT-SPI node")
        states = node.get_state_set()
        if states is not None and states.contains(Atspi.StateType.DEFUNCT):
            return None
        try:
            name = node.get_name() or ""
            desc = node.get_description() or ""
            role = node.get_role()
            attrs = node.get_attributes() or {}
            for marker in PRIVATE:
                if marker in name or marker in desc:
                    raise AssertionError(f"Private marker {marker!r} leaked in AT-SPI: {name!r} / {desc!r}")
            text_val = None
            tif = node.get_text_iface()
            if tif is not None:
                cc = tif.get_character_count()
                if 0 <= cc <= 65536:
                    text_val = Atspi.Text.get_text(tif, 0, cc)
                    for marker in PRIVATE:
                        if marker in text_val:
                            raise AssertionError(f"Private marker {marker!r} leaked in Atspi.Text")
            editable = node.get_editable_text_iface() is not None
            state_editable = bool(states and states.contains(Atspi.StateType.EDITABLE))
            sensitive = bool(states and states.contains(Atspi.StateType.SENSITIVE))
            active = bool(states and states.contains(Atspi.StateType.ACTIVE))
            checked = bool(states and states.contains(Atspi.StateType.CHECKED))
            pressed = bool(states and states.contains(Atspi.StateType.PRESSED))
            focused = bool(states and states.contains(Atspi.StateType.FOCUSED))
            visible = bool(states and states.contains(Atspi.StateType.VISIBLE))
            showing = bool(states and states.contains(Atspi.StateType.SHOWING))
            rows.append((node, {
                "idx": len(rows),
                "name": name,
                "description": desc,
                "role": "ATSPI_ROLE_BUTTON" if role.value_name == "ATSPI_ROLE_PUSH_BUTTON" else role.value_name,
                "role_int": int(role),
                "level": attrs.get("level"),
                "sensitive": sensitive,
                "active": active,
                "checked": checked,
                "pressed": pressed,
                "focused": focused,
                "visible": visible,
                "showing": showing,
                "editable": editable,
                "state_editable": state_editable,
                "text": text_val,
            }))
            cc = node.get_child_count()
            if cc < 0:
                return None
            for i in range(cc - 1, -1, -1):
                roots.append(node.get_child_at_index(i))
        except GLib.Error:
            states = node.get_state_set()
            if states is not None and states.contains(Atspi.StateType.DEFUNCT):
                return None
            return None
    return rows

def get_snapshot(pid, timeout=10.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        rows = walk_tree(pid)
        if rows is not None and rows:
            last_snapshot[pid] = rows
            return [r[1] for r in rows]
        time.sleep(0.05)
    raise TimeoutError("AT-SPI snapshot deadline exceeded")

def match_pred(items, pred):
    kind = pred["kind"]
    if kind == "any_name":
        return any(it["name"] == pred["value"] for it in items)
    if kind == "substring":
        return any(pred["value"] in it["name"] or pred["value"] in (it["text"] or "") for it in items)
    if kind == "button_sensitive":
        desc_filter = pred.get("description")
        return any(
            it["name"] == pred["value"]
            and it["role"] == "ATSPI_ROLE_BUTTON"
            and it["sensitive"]
            and (desc_filter is None or it["description"] == desc_filter)
            for it in items
        )
    if kind == "all_names":
        names = {it["name"] for it in items}
        return all(v in names for v in pred["values"])
    if kind == "absent_name":
        return not any(it["name"] == pred["value"] for it in items)
    raise ValueError(f"Unknown predicate: {kind}")

def find_x11_window():
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    disp = x11.XOpenDisplay(None)
    if not disp:
        raise RuntimeError("XOpenDisplay failed")
    try:
        root = x11.XDefaultRootWindow(disp)
        root_ret = ctypes.c_ulong()
        parent_ret = ctypes.c_ulong()
        children_ret = ctypes.POINTER(ctypes.c_ulong)()
        nchildren = ctypes.c_uint()
        x11.XQueryTree(ctypes.c_void_p(disp), ctypes.c_ulong(root), ctypes.byref(root_ret), ctypes.byref(parent_ret), ctypes.byref(children_ret), ctypes.byref(nchildren))
        class Attr(ctypes.Structure):
            _fields_ = [
                ("x", ctypes.c_int), ("y", ctypes.c_int),
                ("width", ctypes.c_int), ("height", ctypes.c_int),
                ("border_width", ctypes.c_int), ("depth", ctypes.c_int),
                ("visual", ctypes.c_void_p), ("root", ctypes.c_ulong),
                ("c_class", ctypes.c_int), ("bit_gravity", ctypes.c_int),
                ("win_gravity", ctypes.c_int), ("backing_store", ctypes.c_int),
                ("backing_planes", ctypes.c_ulong), ("backing_pixel", ctypes.c_ulong),
                ("save_under", ctypes.c_int), ("colormap", ctypes.c_ulong),
                ("map_installed", ctypes.c_int), ("map_state", ctypes.c_int),
                ("all_event_masks", ctypes.c_long), ("your_event_mask", ctypes.c_long),
                ("do_not_propagate_mask", ctypes.c_long), ("override_redirect", ctypes.c_int),
                ("screen", ctypes.c_void_p),
            ]
        best = None
        best_area = 0
        for i in range(nchildren.value):
            wid = children_ret[i]
            attr = Attr()
            x11.XGetWindowAttributes(ctypes.c_void_p(disp), ctypes.c_ulong(wid), ctypes.byref(attr))
            # IsViewable == 2; prefer largest non-override-redirect top-level window
            if attr.map_state == 2 and attr.width >= 300 and attr.height >= 300:
                area = attr.width * attr.height
                if best is None or (not attr.override_redirect and area >= best_area):
                    best = (wid, attr.width, attr.height)
                    best_area = area
        return best
    finally:
        x11.XCloseDisplay(ctypes.c_void_p(disp))

def focus_x11_window():
    win = find_x11_window()
    if win is None:
        return
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    disp = x11.XOpenDisplay(None)
    if not disp:
        return
    try:
        # RevertToParent = 1, CurrentTime = 0
        x11.XRaiseWindow(ctypes.c_void_p(disp), ctypes.c_ulong(win[0]))
        x11.XSetInputFocus(ctypes.c_void_p(disp), ctypes.c_ulong(win[0]), ctypes.c_int(1), ctypes.c_ulong(0))
        x11.XSync(ctypes.c_void_p(disp), 0)
    finally:
        x11.XCloseDisplay(ctypes.c_void_p(disp))

def resize_x11(width, height):
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    disp = x11.XOpenDisplay(None)
    if not disp:
        raise RuntimeError("XOpenDisplay failed")
    try:
        win = find_x11_window()
        if win is None:
            raise RuntimeError("No top-level X11 window >= 300x300 found")
        wid = win[0]
        x11.XResizeWindow(ctypes.c_void_p(disp), ctypes.c_ulong(wid), int(width), int(height))
        x11.XSync(ctypes.c_void_p(disp), 0)
        time.sleep(0.25)
        class Attr(ctypes.Structure):
            _fields_ = [("x", ctypes.c_int), ("y", ctypes.c_int), ("width", ctypes.c_int), ("height", ctypes.c_int)] + [("pad", ctypes.c_ulong * 20)]
        attr = Attr()
        x11.XGetWindowAttributes(ctypes.c_void_p(disp), ctypes.c_ulong(wid), ctypes.byref(attr))
        return {"wid": wid, "width": attr.width, "height": attr.height}
    finally:
        x11.XCloseDisplay(ctypes.c_void_p(disp))

for raw in reader:
    raw = raw.strip()
    if not raw:
        continue
    req = json.loads(raw)
    cmd = req["cmd"]
    try:
        if cmd == "ping":
            resp = {"ok": True, "display": os.environ.get("DISPLAY", "")}
        elif cmd == "launch":
            app_env = dict(os.environ)
            app_env.update(req["env"])
            app_env["AT_SPI_BUS_ADDRESS"] = a11y_addr
            app_env["GTK_A11Y"] = "atspi"
            app_env["GDK_BACKEND"] = "x11"
            app_env["GSETTINGS_BACKEND"] = "memory"
            app_env["GSK_RENDERER"] = "cairo"
            app_env["G_DEBUG"] = "fatal-criticals"
            app_env["PATH"] = req["env"].get("PATH", "")
            app_env.pop("WAYLAND_DISPLAY", None)
            app_env.pop("WAYLAND_SOCKET", None)
            proc = subprocess.Popen(
                [req["binary"]],
                env=app_env,
                cwd=req["cwd"],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                close_fds=True,
            )
            procs[proc.pid] = proc
            resp = {"ok": True, "pid": proc.pid}
        elif cmd == "snapshot":
            items = get_snapshot(req["pid"], req.get("timeout", 10.0))
            resp = {"ok": True, "items": items}
        elif cmd == "wait_for":
            deadline = time.monotonic() + req.get("timeout", 10.0)
            matched = None
            while time.monotonic() < deadline:
                try:
                    items = get_snapshot(req["pid"], timeout=min(2.0, max(0.2, deadline - time.monotonic())))
                except TimeoutError:
                    items = []
                if items and match_pred(items, req["pred"]):
                    matched = items
                    break
                time.sleep(0.05)
            if matched is None:
                all_names = [r[1]["name"] for r in last_snapshot.get(req["pid"], []) if r[1]["name"]]
                last = all_names[:20] + (["..."] + all_names[-15:] if len(all_names) > 35 else all_names[20:])
                raise TimeoutError(f"Condition {req['pred']} not met; saw={last}")
            resp = {"ok": True, "items": matched}
        elif cmd == "activate":
            pid = req["pid"]
            name = req["name"]
            desc_filter = req.get("description")
            roles = set(req.get("roles", ["ATSPI_ROLE_BUTTON", "ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_PAGE_TAB", "ATSPI_ROLE_CHECK_BOX", "ATSPI_ROLE_LIST_ITEM"]))
            action_names = set(req.get("actions", ["click", "activate", "switch", "toggle"]))
            rows = walk_tree(pid) or last_snapshot.get(pid, [])
            def match_actionable(node, meta):
                if not (
                    meta["name"] == name
                    and meta["role"] in roles
                    and (desc_filter is None or meta["description"] == desc_filter)
                    and (req.get("allow_insensitive", False) or meta["sensitive"])
                ):
                    return None
                aif = node.get_action_iface()
                if aif is not None and aif.get_n_actions() > 0:
                    for i in range(min(aif.get_n_actions(), 32)):
                        if aif.get_action_name(i) in action_names:
                            return ("action", aif, i, node, meta["role"])
                    return None
                if meta["role"] in ("ATSPI_ROLE_CHECK_BOX", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_LIST_ITEM"):
                    return ("focus_space", None, 0, node, meta["role"])
                return None

            matches = [entry for node, meta in rows if (entry := match_actionable(node, meta)) is not None]
            if not matches:
                raise LookupError(f"Actionable control not found: {name!r} in roles {sorted(roles)}")
            idx = req.get("index", 0)
            kind, aif, act_idx, node, target_role = matches[idx]
            if kind == "action":
                if target_role == "ATSPI_ROLE_TOGGLE_BUTTON":
                    focus_x11_window()
                    time.sleep(0.05)
                ok = aif.do_action(act_idx)
                if not ok:
                    raise RuntimeError(f"do_action failed for {name!r}")
            else:
                def find_target():
                    r = walk_tree(pid)
                    if not r:
                        return None, []
                    t = [n for n, m in r if match_actionable(n, m) is not None]
                    return (t[idx] if -len(t) <= idx < len(t) else None), r

                _, initial_rows = find_target()
                if not any(n.get_state_set().contains(Atspi.StateType.FOCUSED) for n, _ in initial_rows):
                    focus_x11_window()
                    time.sleep(0.04)

                hit = False
                # For radio groups and list boxes, Up/Down moves between sibling items once focused in the group.
                keys_to_try = [0xff09] * 60
                for step in range(60):
                    target, rows_now = find_target()
                    if target is not None and rows_now:
                        focused = [n for n, _ in rows_now if n.get_state_set().contains(Atspi.StateType.FOCUSED)]
                        for fn in focused:
                            cur = fn
                            for _ in range(16):
                                if cur == target:
                                    hit = True
                                    break
                                cur = cur.get_parent()
                                if cur is None:
                                    break
                            if hit:
                                break
                        if hit:
                            break
                        if target_role == "ATSPI_ROLE_RADIO_BUTTON" and any(
                            fn.get_role() == Atspi.Role.RADIO_BUTTON for fn in focused
                        ):
                            t_pos = next((i for i, (n, _) in enumerate(rows_now) if n == target), 0)
                            f_pos = next(
                                (i for i, (n, _) in enumerate(rows_now) if n.get_role() == Atspi.Role.RADIO_BUTTON and n in focused),
                                0,
                            )
                            key_sym = 0xff52 if t_pos < f_pos else 0xff54
                            Atspi.generate_keyboard_event(key_sym, None, Atspi.KeySynthType.SYM)
                            time.sleep(0.04)
                            continue
                        if target_role == "ATSPI_ROLE_LIST_ITEM":
                            target_parent = target.get_parent()
                            focused_list_item = next(
                                (
                                    fn for fn in focused
                                    if fn.get_role() == Atspi.Role.LIST_ITEM and fn.get_parent() == target_parent
                                ),
                                None,
                            )
                            if focused_list_item is not None:
                                t_pos = next((i for i, (n, _) in enumerate(rows_now) if n == target), 0)
                                f_pos = next((i for i, (n, _) in enumerate(rows_now) if n == focused_list_item), 0)
                                key_sym = 0xff52 if t_pos < f_pos else 0xff54
                                Atspi.generate_keyboard_event(key_sym, None, Atspi.KeySynthType.SYM)
                                time.sleep(0.04)
                                continue
                    Atspi.generate_keyboard_event(keys_to_try[step], None, Atspi.KeySynthType.SYM)
                    time.sleep(0.04)
                if not hit:
                    raise RuntimeError(f"Could not keyboard-focus {name!r} ({target_role})")
                act_sym = 0xff0d if target_role == "ATSPI_ROLE_LIST_ITEM" else 0x20
                Atspi.generate_keyboard_event(act_sym, None, Atspi.KeySynthType.SYM)
                time.sleep(0.08)
            resp = {"ok": True}
        elif cmd == "set_text":
            pid = req["pid"]
            name = req["name"]
            value = req["value"]
            rows = walk_tree(pid) or last_snapshot.get(pid, [])
            target = None
            for node, meta in rows:
                if meta["name"] == name and meta["editable"]:
                    target = node
                    break
            if target is None:
                raise LookupError(f"Editable node not found: {name!r}")
            et = target.get_editable_text_iface()
            ok = et.set_text_contents(value)
            if not ok:
                raise RuntimeError(f"set_text_contents failed for {name!r}")
            resp = {"ok": True}
        elif cmd == "send_key":
            key_name = req["key"]
            ctrl = req.get("control", False)
            shift = req.get("shift", False)
            keymap = {
                "Escape": 0xff1b,
                "Return": 0xff0d,
                "Tab": 0xff09,
                "space": 0x20,
                "Up": 0xff52,
                "Down": 0xff54,
                "Left": 0xff51,
                "Right": 0xff53,
                "Home": 0xff50,
                "End": 0xff57,
                "BackSpace": 0xff08,
                "q": ord("q"),
            }
            mods = (1 if shift else 0) | (4 if ctrl else 0)
            try:
                if mods:
                    Atspi.generate_keyboard_event(mods, None, Atspi.KeySynthType.LOCKMODIFIERS)
                Atspi.generate_keyboard_event(keymap[key_name], None, Atspi.KeySynthType.SYM)
            finally:
                if mods:
                    Atspi.generate_keyboard_event(mods, None, Atspi.KeySynthType.UNLOCKMODIFIERS)
            time.sleep(0.06)
            resp = {"ok": True}
        elif cmd == "clipboard":
            resp = {"ok": True, "text": read_clipboard()}
        elif cmd == "set_clipboard":
            stop_clipboard_holder()
            target_text = req["text"]
            set_helper = (
                "import os, sys, gi\n"
                "os.environ['GTK_A11Y']='none'\n"
                "gi.require_version('Gdk','4.0'); gi.require_version('Gtk','4.0')\n"
                "from gi.repository import Gdk, GLib, Gtk\n"
                "assert Gtk.init_check()\n"
                "Gdk.Display.get_default().get_clipboard().set(sys.argv[1])\n"
                "GLib.MainLoop().run()\n"
            )
            clipboard_holder = subprocess.Popen(
                ["/usr/bin/python3", "-I", "-c", set_helper, target_text],
                env=dict(os.environ, GTK_A11Y="none"),
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
                close_fds=True,
            )
            deadline = time.monotonic() + 2.0
            ok_set = False
            while time.monotonic() < deadline:
                if clipboard_holder.poll() is not None:
                    err = clipboard_holder.stderr.read() if clipboard_holder.stderr else ""
                    raise RuntimeError(f"Clipboard holder exited early: {err}")
                if read_clipboard() == target_text:
                    ok_set = True
                    break
                time.sleep(0.03)
            if not ok_set:
                stop_clipboard_holder()
                raise RuntimeError("Timed out setting X11 clipboard canary")
            resp = {"ok": True}
        elif cmd == "resize":
            info = resize_x11(req["width"], req["height"])
            resp = {"ok": True, **info}
        elif cmd == "screenshot":
            out_path = req["path"]
            win = find_x11_window()
            target = str(win[0]) if (req.get("window_only", True) and win is not None) else "root"
            r = subprocess.run(["/usr/bin/import", "-window", target, out_path], env=dict(os.environ, PATH="/usr/bin:/bin"), capture_output=True, text=True, timeout=10)
            if r.returncode != 0 and target != "root":
                target = "root"
                r = subprocess.run(["/usr/bin/import", "-window", target, out_path], env=dict(os.environ, PATH="/usr/bin:/bin"), capture_output=True, text=True, timeout=10)
            if r.returncode != 0:
                raise RuntimeError(f"import screenshot failed: {r.stderr}")
            resp = {"ok": True, "path": out_path, "target": target}
        elif cmd == "wait_exit":
            proc = procs.pop(req["pid"])
            out, err = proc.communicate(timeout=req.get("timeout", 8.0))
            last_snapshot.pop(req["pid"], None)
            resp = {"ok": True, "returncode": proc.returncode, "stdout": out, "stderr": err}
        elif cmd == "close":
            proc = procs.pop(req["pid"], None)
            if proc is not None:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=4)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(timeout=4)
                out = proc.stdout.read() if proc.stdout else ""
                err = proc.stderr.read() if proc.stderr else ""
                if proc.stdout:
                    proc.stdout.close()
                if proc.stderr:
                    proc.stderr.close()
                last_snapshot.pop(req["pid"], None)
                resp = {"ok": True, "returncode": proc.returncode, "stdout": out, "stderr": err}
            else:
                resp = {"ok": True, "returncode": None, "stdout": "", "stderr": ""}
        elif cmd == "shutdown":
            stop_clipboard_holder()
            for p in list(procs.values()):
                if p.poll() is None:
                    p.kill()
                p.wait(timeout=3)
                if p.stdout:
                    p.stdout.close()
                if p.stderr:
                    p.stderr.close()
            procs.clear()
            writer.write(json.dumps({"ok": True}) + "\n")
            writer.flush()
            break
        else:
            resp = {"ok": False, "error": f"Unknown cmd: {cmd}"}
    except Exception as exc:
        resp = {"ok": False, "error": f"{type(exc).__name__}: {exc}"}
    writer.write(json.dumps(resp) + "\n")
    writer.flush()
writer.close()
reader.close()
sock.close()
'''


class XvfbBridge:
    """Shared isolated Xvfb + private dbus-run-session + AT-SPI2 controller."""

    def __init__(self) -> None:
        self._tmp = make_temp_dir("gsa-xvfb-")
        self.sandbox = Path(self._tmp.name)
        runtime = self.sandbox / "runtime"
        runtime.mkdir(mode=0o700)
        conf = private_bus_config(self.sandbox)
        sock_path = runtime / "bridge.sock"
        self._server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self._server.bind(str(sock_path))
        self._server.listen(1)
        self._server.settimeout(15.0)
        env = {
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "HOME": str(self.sandbox),
            "XDG_RUNTIME_DIR": str(runtime),
            "TMPDIR": str(runtime),
            "GSETTINGS_BACKEND": "memory",
            "GSK_RENDERER": "cairo",
            "ATSPI_DBUS_IMPLEMENTATION": "dbus-daemon",
        }
        argv = [
            "xvfb-run",
            "-a",
            "-s",
            "-screen 0 1280x900x24 +extension RANDR -nolisten tcp",
            "dbus-run-session",
            "--config-file=" + str(conf),
            "--",
            "/usr/bin/python3",
            "-I",
            "-u",
            "-c",
            _BRIDGE_SCRIPT,
            str(sock_path),
        ]
        self.proc = subprocess.Popen(
            argv,
            env=env,
            cwd=self.sandbox,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            start_new_session=True,
            close_fds=True,
        )
        self._conn, _ = self._server.accept()
        self._conn.settimeout(30.0)
        self._reader = self._conn.makefile("r", encoding="utf-8")
        self._writer = self._conn.makefile("w", encoding="utf-8")
        ping = self._call({"cmd": "ping"})
        if not ping.get("ok"):
            raise RuntimeError(f"XvfbBridge failed to start: {ping}")

    def _call(self, payload: dict) -> dict:
        self._writer.write(json.dumps(payload) + "\n")
        self._writer.flush()
        line = self._reader.readline()
        if not line:
            err = self.proc.stderr.read() if self.proc.stderr else ""
            raise RuntimeError(f"XvfbBridge exited unexpectedly: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise AssertionError(resp.get("error", "Unknown XvfbBridge error"))
        return resp

    def launch(self, binary: Path, env: dict[str, str], cwd: Path) -> int:
        return self._call({"cmd": "launch", "binary": str(binary), "env": env, "cwd": str(cwd)})["pid"]

    def snapshot(self, pid: int, timeout: float = 10.0) -> list[dict]:
        return self._call({"cmd": "snapshot", "pid": pid, "timeout": timeout})["items"]

    def wait_name(self, pid: int, name: str, timeout: float = 10.0) -> list[dict]:
        return self._call(
            {"cmd": "wait_for", "pid": pid, "pred": {"kind": "any_name", "value": name}, "timeout": timeout}
        )["items"]

    def wait_substring(self, pid: int, substring: str, timeout: float = 10.0) -> list[dict]:
        return self._call(
            {"cmd": "wait_for", "pid": pid, "pred": {"kind": "substring", "value": substring}, "timeout": timeout}
        )["items"]

    def wait_absent(self, pid: int, name: str, timeout: float = 10.0) -> list[dict]:
        return self._call(
            {"cmd": "wait_for", "pid": pid, "pred": {"kind": "absent_name", "value": name}, "timeout": timeout}
        )["items"]

    def wait_button(self, pid: int, name: str, timeout: float = 10.0, *, description: str | None = None) -> list[dict]:
        pred: dict = {"kind": "button_sensitive", "value": name}
        if description is not None:
            pred["description"] = description
        return self._call(
            {"cmd": "wait_for", "pid": pid, "pred": pred, "timeout": timeout}
        )["items"]

    def activate(
        self,
        pid: int,
        name: str,
        *,
        roles: list[str] | None = None,
        actions: list[str] | None = None,
        index: int = 0,
        allow_insensitive: bool = False,
        description: str | None = None,
    ) -> None:
        req: dict = {"cmd": "activate", "pid": pid, "name": name, "index": index, "allow_insensitive": allow_insensitive}
        if roles is not None:
            req["roles"] = roles
        if actions is not None:
            req["actions"] = actions
        if description is not None:
            req["description"] = description
        self._call(req)

    def click(self, pid: int, name: str, *, index: int = 0, description: str | None = None) -> None:
        self.wait_button(pid, name, description=description)
        self.activate(pid, name, roles=["ATSPI_ROLE_BUTTON"], actions=["click"], index=index, description=description)

    def set_text(self, pid: int, name: str, value: str) -> None:
        self._call({"cmd": "set_text", "pid": pid, "name": name, "value": value})

    def send_key(self, key: str, *, control: bool = False, shift: bool = False) -> None:
        self._call({"cmd": "send_key", "key": key, "control": control, "shift": shift})

    def clipboard_text(self) -> str:
        return self._call({"cmd": "clipboard"})["text"]

    def set_clipboard(self, text: str) -> None:
        self._call({"cmd": "set_clipboard", "text": text})

    def resize(self, width: int, height: int) -> tuple[int, int]:
        resp = self._call({"cmd": "resize", "width": width, "height": height})
        return resp["width"], resp["height"]

    def screenshot(self, out_path: Path, *, window_only: bool = True) -> Path:
        self._call({"cmd": "screenshot", "path": str(out_path), "window_only": window_only})
        return out_path

    def wait_exit(self, pid: int, timeout: float = 8.0) -> tuple[int, str, str]:
        resp = self._call({"cmd": "wait_exit", "pid": pid, "timeout": timeout})
        return resp["returncode"], resp["stdout"], resp["stderr"]

    def close_app(self, pid: int) -> tuple[int | None, str, str]:
        resp = self._call({"cmd": "close", "pid": pid})
        return resp["returncode"], resp["stdout"], resp["stderr"]

    def shutdown(self) -> None:
        try:
            if self.proc.poll() is None:
                self._call({"cmd": "shutdown"})
                self.proc.wait(timeout=5)
        except Exception:
            try:
                os.killpg(self.proc.pid, signal.SIGKILL)
            except OSError:
                pass
        finally:
            for obj in (
                getattr(self, "_writer", None),
                getattr(self, "_reader", None),
                getattr(self, "_conn", None),
                getattr(self, "_server", None),
                self.proc.stdout,
                self.proc.stderr,
            ):
                if obj is not None:
                    try:
                        obj.close()
                    except OSError:
                        pass
            self._tmp.cleanup()
