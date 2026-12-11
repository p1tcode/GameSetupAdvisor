#!/usr/bin/env python3
"""Exercise discover -> analyze, policies, read-only boundaries and startup cancellation."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from check_inspection import BINARY, ROOT, fingerprint, terminate


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def appinfo(records):
    """Small independent v28 encoder for synthetic identity/default records."""
    def object_bytes(value):
        result = bytearray()
        for key, item in value.items():
            tag = 0 if isinstance(item, dict) else 2 if isinstance(item, int) else 1
            result += bytes([tag]) + key.encode() + b'\0'
            result += (object_bytes(item) if tag == 0 else struct.pack('<i', item)
                       if tag == 2 else item.encode() + b'\0')
        return result + b'\x08'
    result = bytearray(struct.pack('<II', 0x07564428, 1))
    for app_id, value in records.items():
        record = bytes(60) + object_bytes({'appinfo': {'appid': app_id, **value}})
        result += struct.pack('<II', app_id, len(record)) + record
    return result + bytes(4)


def main():
    assert os.getuid() != 0
    with tempfile.TemporaryDirectory(prefix='collection-', dir=ROOT / 'target') as directory:
        sandbox = Path(directory)
        env = {'HOME': str(sandbox / 'home'), 'XDG_CONFIG_HOME': str(sandbox / 'config'),
               'XDG_DATA_HOME': str(sandbox / 'data'),
               'XDG_STATE_HOME': str(sandbox / 'state'), 'PATH': ''}

        def run(*args):
            return subprocess.run([str(BINARY), *args], env=env, cwd=sandbox,
                                  capture_output=True, text=True, timeout=30)

        def decode(result, code=0):
            assert result.returncode == code and not result.stderr, (result.returncode, result.stdout, result.stderr)
            assert str(sandbox) not in result.stdout and 'SYNTHETIC_SECRET' not in result.stdout
            return json.loads(result.stdout)

        def outside_history():
            # Creating app directories changes their XDG parents' metadata.
            # Everything outside the two application-owned subtrees must match.
            return {name: value for name, value in fingerprint(sandbox).items()
                    if name not in ('data', 'state')
                    and Path(name).parts[:2] not in (('data', 'gamesetupadvisor'),
                                                    ('state', 'gamesetupadvisor'))}

        policies = decode(run('integrations', '--json'))
        for instance in policies:
            assert run('integrations', instance, 'disabled').returncode == 0
        assert decode(run('discover', '--json'))['games'] == []
        assert run('integrations', 'steam-native', 'enabled').returncode == 0
        assert run('integrations', 'lutris-native', 'enabled').returncode == 0
        lutris = sandbox / 'data/lutris'
        for config in ['wow-current', 'wow-orphan', 'wow-hidden', 'battlenet']:
            write(lutris / f'games/{config}.yml', f'runner: wine\ngame:\n  exe: {sandbox}/lutris-games/{config}/Game.exe\n')
        library = sqlite3.connect(lutris / 'pga.db')  # Synthetic fixture creation only.
        library.executescript("CREATE TABLE games(id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER); CREATE TABLE categories(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE games_categories(game_id INTEGER, category_id INTEGER); INSERT INTO categories VALUES(1,'.hidden');")
        library.executemany('INSERT INTO games(name,configpath,installed) VALUES(?,?,?)', [('World of Warcraft', 'wow-current', 1), ('Battle.net', 'battlenet', 1), ('World of Warcraft', 'wow-hidden', 1)])
        library.execute("INSERT INTO games_categories SELECT id,1 FROM games WHERE configpath='wow-hidden'")
        library.commit()
        library.close()
        steam = sandbox / 'data/Steam'
        apps = steam / 'steamapps'
        game = apps / 'common/Synthetic Game'
        write(apps / 'appmanifest_900000001.acf', '"AppState" { "appid" "900000001" "name" "Synthetic Game" "installdir" "Synthetic Game" "buildid" "100" }')
        write(apps / 'libraryfolders.vdf', '"libraryfolders" {}')
        wrapper = sandbox / 'wrappers/Synthetic Game'
        write(wrapper / 'bgmod.conf', '[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nDXVK_NVAPI_VKREFLEX=1\nDXVK_NVAPI_DRIVER_VERSION=61578\nDISABLE_DXVK_NVAPI_VKREFLEX=0\nDXVK_NVAPI_ALLOW_OTHER_DRIVERS=SYNTHETIC_SECRET\nTOKEN=SYNTHETIC_SECRET\n')
        options = f'env PROTON_VKD3D_LOWLATENCY=0 TOKEN=SYNTHETIC_SECRET gamemoderun "{wrapper / "bgmod"}" %command%'
        write(steam / 'userdata/123456/config/localconfig.vdf', '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "900000001" { "LaunchOptions" ' + json.dumps(options) + ' } } } } } }')
        write(steam / 'config/config.vdf', '"InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "0" { "name" "synthetic" } } } } } }')
        write(apps / 'appmanifest_228980.acf', '"AppState" { "appid" "228980" "name" "Synthetic Support Tool" "installdir" "Support Tool" }')
        (steam / 'appcache').mkdir()
        (steam / 'appcache/appinfo.vdf').write_bytes(appinfo({
            900000001: {'common': {'oslist': 'windows', 'type': 'Game'}},
            891390: {'extended': {'app_mappings': {}, 'compat_tools': {}}},
            228980: {'common': {'type': 'Tool'}},
        }))
        runner = steam / 'compatibilitytools.d/synthetic'
        write(runner / 'compatibilitytool.vdf', '"compatibilitytools" { "compat_tools" { "synthetic" { "install_path" "." } } }')
        write(runner / 'version', 'proton-10.0')
        revision = '0123456789abcdef0123456789abcdef01234567'
        for component, record in [
            ('dxvk', f' {revision} dxvk (v3.1.1)\n'),
            ('vkd3d-proton', f'+{revision} vkd3d-proton (v3.1-7-g0123456)\n'),
            ('nvapi', f' {revision} dxvk-nvapi (heads/SYNTHETIC_SECRET)\n'),
        ]:
            write(runner / f'files/lib/wine/{component}/version', record)
        write(game / 'dxvk.conf', 'dxgi.maxFrameLatency = 2\n')
        write(game / 'Config/DefaultGameUserSettings.ini', '[/Script/Engine.GameUserSettings]\nbUseVSync=True\nFrameRateLimit=60.000000\nAccount=SYNTHETIC_SECRET\n')
        binaries = [game / 'a.exe', game / 'client/retail.exe', game / 'libxess.dll',
                    apps / 'compatdata/900000001/pfx/drive_c/windows/system32/d3d12.dll',
                    runner / 'files/lib64/wine/vkd3d-proton/d3d12.dll']
        prefix = apps / 'compatdata/900000001/pfx/drive_c/windows'
        for directory, nvapi_name in [('system32', 'nvapi64.dll'), ('syswow64', 'nvapi.dll')]:
            binaries.extend(prefix / directory / name for name in ['d3d9.dll', 'd3d10core.dll', 'd3d11.dll', 'd3d12.dll', 'dxgi.dll', nvapi_name])
        for architecture, nvapi_name in [('i386-windows', 'nvapi.dll'), ('x86_64-windows', 'nvapi64.dll')]:
            for component, names in [('nvapi', [nvapi_name]), ('dxvk', ['dxgi.dll', 'd3d11.dll']), ('vkd3d-proton', ['d3d12.dll'])]:
                binaries.extend(runner / f'files/lib/wine/{component}/{architecture}' / name for name in names)
        for path in binaries:
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / 'tests/fixtures/pe/pe64.bin', path)
        assert run('register', 'manual', '--path', str(game), '--env', 'PROTON_USE_WINED3D=1').returncode == 0
        policy_file = sandbox / 'config/gamesetupadvisor/integrations.json'
        assert policy_file.stat().st_mode & 0o777 == 0o600
        before = fingerprint(sandbox)
        discovered = decode(run('discover', '--json'))
        key = next(g['key'] for g in discovered['games'] if g['instance'] == 'steam-native')
        assert len(discovered['games']) == 4
        assert sorted(g['title'] for g in discovered['games'] if g['instance'] == 'lutris-native') == ['Battle.net', 'World of Warcraft']
        assert not list(lutris.glob('pga.db-*')), 'discovery created a SQLite sidecar'
        assert len(discovered['support_tools']) == 1
        output = run('analyze', key, '--json')
        report = decode(output, output.returncode)
        if report['status'] == 'blocked' and report['guard']['reason'] == 'host_visibility':
            assert output.returncode == 4 and not report['binaries'] and fingerprint(sandbox) == before
            print('PASS discovery/policy persistence and host-visibility fail-closed; live scenarios unavailable')
            return
        assert output.returncode == 3 and report['guard']['state'] == 'completed', report
        assert report['schema_version'] == 'v2'
        assert 'target_fps' not in report
        goal = decode(run('analyze', key, '--target-fps', '120', '--json'), 3)
        assert goal['target_fps'] == 120 and goal['advice'] == report['advice']
        assert goal['facts'] == report['facts'] and goal['configured_tools'] == report['configured_tools']
        maximum = decode(run('analyze', key, '--maximum-fps', '--json'), 3)
        assert maximum['maximum_fps'] is True and 'target_fps' not in maximum
        assert maximum['settings'] == report['settings'] and maximum['advice'] == report['advice']
        assert 'maximum_fps' not in goal and 'maximum_fps' not in report
        for command in [('analyze', key), ('snapshot', 'save', key)]:
            conflict = run(*command, '--maximum-fps', '--target-fps', '120')
            assert conflict.returncode == 2 and not conflict.stdout
        assert run('analyze', key, '--target-fps', '0').returncode == 2
        assert run('analyze', key, '--target-fps', '1001').returncode == 2
        assert report['facts']['environment']['PROTON_VKD3D_LOWLATENCY']['value']['value'] is True
        assert report['setting_sources']['PROTON_VKD3D_LOWLATENCY'] == 'goverlay.selected_config'
        assert report['launch_chain'] == {'status': 'supported', 'wrappers': ['env', 'gamemode', 'goverlay']}
        assert report['runner_selection']['source'] == 'steam.global_mapping'
        assert report['runner_selection']['installation_found'] is True
        assert len(report['binaries']) == 22, report['coverage']
        wrappers = [b for b in report['binaries'] if b['role'] == 'graphics_wrapper']
        assert sum(b['area'] == 'prefix' for b in wrappers) == 6
        assert sum(b['area'] == 'runner' for b in wrappers) == 4
        components = {m['component']: m for m in report['runner_components']}
        assert set(components) == {'dxvk', 'vkd3d_proton', 'dxvk_nvapi'}
        assert all(m['revision'] == revision for m in components.values())
        assert components['dxvk']['tag'] == {'major': 3, 'minor': 1, 'patch': 1, 'commits_after_tag': None}
        assert components['vkd3d_proton']['checkout'] == 'different_revision'
        assert components['vkd3d_proton']['tag']['commits_after_tag'] == 7
        assert components['dxvk_nvapi']['tag'] is None
        assert not any(g['source'] in {'runner.dxvk_version', 'runner.vkd3d_version', 'runner.nvapi_version'} for g in report['coverage'])
        nvapi = report['nvapi']
        assert len(nvapi['copies']) == 4 and all(c['exact_release_artifact'] is None for c in nvapi['copies'])
        assert [c['area'] for c in nvapi['copies']] == ['prefix', 'prefix', 'runner', 'runner']
        assert nvapi['reference_release'] == '0.9.3' and nvapi['runtime_use'] == 'unknown'
        assert nvapi['effective_copy'] == 'unknown' and nvapi['recommendation'] == 'insufficient_basis'
        assert nvapi['declarations']['DXVK_NVAPI_DRIVER_VERSION']['value'] == {'kind': 'integer', 'value': 61578}
        assert nvapi['declarations']['DXVK_NVAPI_VKREFLEX']['source'] == 'goverlay.selected_config'
        assert nvapi['declarations']['DISABLE_DXVK_NVAPI_VKREFLEX']['value'] == {'kind': 'nonempty'}
        assert nvapi['declarations']['DXVK_NVAPI_ALLOW_OTHER_DRIVERS']['value'] == {'kind': 'unknown'}
        assert all(f['applicability'] == 'unknown' for f in nvapi['features'])
        assert any(g['area'] == 'prefix' and g['issue'] == 'selection_limit' for g in report['coverage'])
        assert {b['area'] for b in report['binaries']} == {'game', 'prefix', 'runner'}
        assert all(b['result']['issue'] is None for b in report['binaries'])
        assert report['game_declarations']['unreal.default.FrameRateLimit']['value'] == 60
        assert not any(g['source'].startswith('unreal.') and g['issue'] == 'missing' for g in report['coverage'])
        assert any(g['source'] == 'delayed_imports_and_dynamic_loading' for g in report['coverage'])
        assert report['facts']['features']['graphics_api']['value'] is None
        assert report['facts']['features']['observed_low_latency']['value'] is None
        assert all(s['recommendation'] == 'insufficient_basis' for s in report['settings'])
        assert all(s['resolution']['outcome'] == ('not_actionable' if s['review_status'] == 'draft' else 'unresolved') and s['resolution']['evidence_rank'] is None for s in report['settings'])
        readable = run('analyze', key, '--target-fps', '120')
        assert readable.returncode == 3 and not readable.stderr
        assert 'Your comparison goal: 120 FPS target' in readable.stdout
        assert 'Runner selection:' in readable.stdout and 'Static binaries: 22 usable / 22 attempted' in readable.stdout
        assert 'DXVK · Selected runner: 3.1.1 (runner metadata; loaded version unverified)' in readable.stdout
        assert 'DXVK-NVAPI (offline reference 0.9.3;' in readable.stdout
        assert 'Reported-driver override only; not installed-driver evidence.' in readable.stdout
        assert 'VK_KHR_opacity_micromap' in readable.stdout and 'winevulkan must be 1.4.357' in readable.stdout
        assert all(token not in readable.stdout for token in ('Some(', 'None', 'Gpu {', 'Boolean(', 'SYNTHETIC_SECRET', str(sandbox)))
        assert fingerprint(sandbox) == before
        print('PASS automatic selection including NVAPI limits/modern layouts, Lutris membership, sourced declarations, redaction and write boundaries')

        log_path = sandbox / 'proton-session.txt'
        sample = (ROOT / 'tests/fixtures/proton-session.txt').read_text().replace('SteamGameId: 730', 'SteamGameId: 900000001')
        header, body = sample.split('info:  DXVK:', 1)
        header += 'Inherited environment\nWINEPREFIX: /PRIVATE/SECRET_DO_NOT_EXPORT\nDXVK_TEST: info:nvapi64:<-NvAPI_D3D_SetSleepMode (Disabled): OK\n======================\n'
        filler = (b'PRIVATE_LOG_PADDING_DO_NOT_EXPORT ' + b'x' * 990 + b'\n') * 256
        digest = hashlib.sha256()
        with log_path.open('wb') as log:
            log.write(header.encode())
            digest.update(header.encode())
            while log.tell() < 75 * 1024 * 1024:
                log.write(filler)
                digest.update(filler)
            tail = ('info:  DXVK:' + body).encode()
            log.write(tail)
            digest.update(tail)
        before_import = fingerprint(sandbox)
        imported = decode(run('analyze', key, '--session-log', str(log_path), '--json'), 3)
        assert imported['session_log']['bytes'] == log_path.stat().st_size > 75 * 1024 * 1024
        assert imported['session_log']['sha256'] == digest.hexdigest()
        assert imported['session_log']['reflex']['enabled_call_seen']
        assert not imported['session_log']['reflex']['disabled_call_seen']
        assert imported['session_log']['waitable']['maximum_tenths_percent'] == 999
        runtime = imported['session_log']['runtime']
        assert len(runtime['modules']) == 3
        assert runtime['markers']['accepted'] and runtime['sleep']['accepted']
        assert runtime['swapchain']['mode_on_seen'] and runtime['swapchain']['present_frame_id_seen']
        assert not runtime['pacer']['low_latency_seen']
        assert imported['facts'] == report['facts'] and imported['settings'] == report['settings']
        assert all(secret not in json.dumps(imported) for secret in ('/PRIVATE', 'SECRET_DO_NOT_EXPORT', 'PRIVATE_LOG_PADDING_DO_NOT_EXPORT'))
        assert fingerprint(sandbox) == before_import
        write(log_path, sample.replace('SteamGameId: 900000001', 'SteamGameId: 900000002'))
        rejected = decode(run('analyze', key, '--session-log', str(log_path), '--json'), 3)
        assert 'session_log' not in rejected
        assert any(g['source'] == 'session_log.import' and g['issue'] == 'game_mismatch' for g in rejected['coverage'])
        print('PASS 75 MiB streamed log import with end-of-file evidence, full hash, game matching, redaction and unchanged advice')

        protected_before = outside_history()
        first = decode(run('snapshot', 'save', key, '--json'), 3)
        first_id = first['id']
        snapshot_path = sandbox / f'data/gamesetupadvisor/snapshots/{first_id}.json'
        first_bytes = snapshot_path.read_bytes()
        assert b'SYNTHETIC_SECRET' not in first_bytes and str(sandbox).encode() not in first_bytes
        assert snapshot_path.stat().st_mode & 0o777 == 0o600
        marked = decode(run('snapshot', 'mark', first_id, 'worked-well', '--json'))
        assert marked['basis'] == 'user_experience' and marked['value'] == 'worked_well'
        assert snapshot_path.read_bytes() == first_bytes
        assert outside_history() == protected_before
        wrapper_config = wrapper / 'bgmod.conf'
        wrapper_config.write_text(wrapper_config.read_text().replace('DXVK_NVAPI_VKREFLEX=1', 'DXVK_NVAPI_VKREFLEX=0'))
        protected_before = outside_history()
        second = decode(run('snapshot', 'save', key, '--maximum-fps', '--json'), 3)
        assert second['capture']['report']['maximum_fps'] is True
        assert outside_history() == protected_before
        second_id = second['id']
        history_before = fingerprint(sandbox)
        difference = decode(run('snapshot', 'compare', first_id, second_id, '--json'))
        assert difference['setup_changed'] and not difference['knowledge_changed']
        assert any(c['field'] == 'nvapi.DXVK_NVAPI_VKREFLEX' and c['before']['value']['value'] == 1 and c['after']['value']['value'] == 0 for c in difference['changes'])
        entries = decode(run('snapshot', 'list', key, '--json'))
        assert len(entries) == 2 and any(e['id'] == first_id and e['mark']['value'] == 'worked_well' for e in entries)
        shown = decode(run('snapshot', 'show', first_id, '--json'))
        assert shown == first
        assessed = decode(run('snapshot', 'reassess', first_id, '--json'), 3)
        assert assessed['based_on'] == first_id and assessed['captured_status'] == 'partial'
        assert all(s['recommendation'] == 'insufficient_basis' for s in assessed['settings'])
        for args in [('list', key), ('show', first_id), ('compare', first_id, second_id), ('reassess', first_id)]:
            readable = run('snapshot', *args)
            assert readable.returncode == (3 if args[0] == 'reassess' else 0) and not readable.stderr
            assert all(token not in readable.stdout for token in ('Some(', 'None', 'SYNTHETIC_SECRET', str(sandbox)))
        assert fingerprint(sandbox) == history_before
        print('PASS immutable snapshots, separate experience marks, sourced comparison and offline reassessment')

        target = game / 'running-game.exe'
        shutil.copyfile(shutil.which('sleep'), target)
        target.chmod(0o700)
        running = subprocess.Popen([str(target), '30'])
        try:
            # Index reads remain permitted while the target runs.
            assert next(g for g in decode(run('discover', '--json'))['games'] if g['key'] == key)
            blocked = decode(run('analyze', key, '--json'), 4)
            assert blocked['guard']['reason'] == 'target_running'
            assert not blocked['binaries'] and not blocked['observations']
            assert not blocked['nvapi']['copies'] and not blocked['nvapi']['declarations']
            protected_before = outside_history()
            saved_blocked = decode(run('snapshot', 'save', key, '--json'), 4)
            assert outside_history() == protected_before
            assert saved_blocked['capture']['report']['status'] == 'blocked'
            assert not saved_blocked['capture']['report']['observations']
            assert decode(run('snapshot', 'show', first_id, '--json')) == first
            assert decode(run('snapshot', 'reassess', first_id, '--json'), 3)['based_on'] == first_id
        finally:
            terminate(running)
        print('PASS identity discovery while running; selected-game configuration and binary reads blocked')

        with binaries[0].open('ab') as file:
            file.truncate(96 * 1024 * 1024)
        with tempfile.TemporaryFile() as out_f, tempfile.TemporaryFile() as err_f:
            child = subprocess.Popen([str(BINARY), 'analyze', key, '--json'], env=env, cwd=sandbox,
                                     stdout=out_f, stderr=err_f)
            try:
                deadline = time.monotonic() + 15.0
                while child.poll() is None:
                    assert time.monotonic() < deadline, 'bounded inspection exceeded 15s'
                    try:
                        tasks = list(Path(f'/proc/{child.pid}/task').iterdir())
                    except (FileNotFoundError, ProcessLookupError):
                        break
                    for task in tasks:
                        try:
                            child_pids = (task / 'children').read_bytes().split()
                        except (FileNotFoundError, ProcessLookupError):
                            continue
                        for pid_bytes in child_pids:
                            try:
                                cmd = Path(f'/proc/{int(pid_bytes)}/cmdline').read_bytes()
                                assert b'--__inspection-worker-v1' not in cmd, cmd
                            except (FileNotFoundError, ProcessLookupError, ValueError):
                                pass
                    time.sleep(0.002)
                rc = child.wait(timeout=5)
                out_f.seek(0)
                err_f.seek(0)
                out = out_f.read().decode('utf-8')
                errors = err_f.read().decode('utf-8')
                assert rc == 3 and not errors, (out, errors)
                bounded = json.loads(out)
                assert bounded['guard']['state'] == 'completed', bounded['guard']
                first_bin = bounded['binaries'][0]['result']
                assert first_bin['issue'] is None, first_bin
                assert first_bin['identity']['size'] == 96 * 1024 * 1024, first_bin['identity']
                assert first_bin['sha256'] is None, first_bin['sha256']
                assert first_bin['evidence']['imported_libraries'] == ['d3d12'], first_bin['evidence']
                print('PASS bounded in-process 96 MiB PE inspection with hash skipped and zero worker spawns')
            finally:
                terminate(child)

        # A declared Linux runtime scopes collection independently of stray PE
        # files, including the same files examined in the Windows workflow above.
        write(apps / 'appmanifest_1628350.acf', '"AppState" { "appid" "1628350" "installdir" "Synthetic Runtime" }')
        write(apps / 'common/Synthetic Runtime/toolmanifest.vdf', '"manifest" { "compatmanager_layer_name" "container-runtime" }')
        (steam / 'appcache/appinfo.vdf').write_bytes(appinfo({
            900000001: {'common': {'oslist': 'windows,linux', 'type': 'Game'}},
            891390: {'extended': {'app_mappings': {'900000001': {'tool': 'SteamLinuxRuntime_sniper'}},
                                  'compat_tools': {'steamlinuxruntime_sniper': {'appid': 1628350}}}},
            228980: {'common': {'type': 'Tool'}},
        }))
        options = '-novid +fps_max 0 PROTON_USE_WINED3D=1'
        write(steam / 'userdata/123456/config/localconfig.vdf', '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "900000001" { "LaunchOptions" ' + json.dumps(options) + ' } } } } } }')
        before_native = fingerprint(sandbox)
        libc = ctypes.CDLL(None, use_errno=True)
        watch = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
        assert watch >= 0
        for path in [game / 'a.exe', prefix / 'system32/nvapi64.dll', runner / 'version']:
            assert libc.inotify_add_watch(watch, os.fsencode(path), 0x20) >= 0
        try:
            native = decode(run('analyze', key, '--json'), 3)
            assert native['execution']['platform'] == 'native_linux'
            assert native['execution']['compatibility'] == 'steam_linux_runtime'
            assert native['execution']['steam_runtime']['installation_found']
            assert native['launch_chain']['status'] == 'supported'
            assert not native['facts']['environment']
            assert not native['binaries'] and not native['settings'] and not native['nvapi']['features']
            assert any(g['source'] == 'native_elf_and_script_inspection' for g in native['coverage'])
            assert not any(g['source'] == 'delayed_imports_and_dynamic_loading' for g in native['coverage'])
            assert not any(g['source'].startswith('unreal.') and g['issue'] == 'missing' for g in native['coverage'])
            assert native['game_declarations']['unreal.default.FrameRateLimit']['value'] == 60
            assert not any(g['area'] in ('prefix', 'runner') for g in native['coverage'])
            try:
                events = os.read(watch, 4096)
            except BlockingIOError:
                events = b''
            assert not events, 'native selection opened Windows binary or runner-version candidates'
        finally:
            os.close(watch)
        assert fingerprint(sandbox) == before_native
        readable = run('analyze', key)
        assert readable.returncode == 3 and not readable.stderr
        assert readable.stdout.count('Steam Linux Runtime 3.0 (sniper)') == 1
        assert 'Runner selection:' not in readable.stdout
        assert 'C007:' in readable.stdout  # Collected Unreal declarations retain their source.
        assert 'ELF executables and game entry scripts are not inspected' in readable.stdout
        assert all(word not in readable.stdout for word in ('Runner metadata:', 'winevulkan', 'VK_KHR_opacity_micromap', 'delayed_imports_and_dynamic_loading'))
        protected_before = outside_history()
        native_snapshot = decode(run('snapshot', 'save', key, '--json'), 3)
        derived = decode(run('snapshot', 'reassess', native_snapshot['id'], '--json'), 3)
        assert derived['execution']['platform'] == 'native_linux'
        assert not derived['settings'] and not derived['nvapi']['features']
        changed_scope = decode(run('snapshot', 'compare', first_id, native_snapshot['id'], '--json'))
        assert changed_scope['setup_changed'] and not changed_scope['knowledge_changed']
        assert outside_history() == protected_before
        running = subprocess.Popen([str(target), '30'])
        try:
            blocked_native = decode(run('analyze', key, '--json'), 4)
            assert blocked_native['execution']['platform'] == 'unknown'
            assert not blocked_native['observations']
        finally:
            terminate(running)
        print('PASS native runtime scope, argument-only options, excluded Windows reads and scoped history')

        original = policy_file.read_bytes()
        policy_file.write_text('{"steam-native":"disabled","steam-native":"enabled"}')
        assert run('discover', '--json').returncode == 2
        policy_file.write_bytes(original)
        outside = sandbox / 'outside-policy'
        outside.write_bytes(original)
        policy_file.unlink()
        policy_file.symlink_to(outside)
        assert run('integrations', 'steam-native', 'disabled').returncode == 2
        assert outside.read_bytes() == original
        print('PASS corrupt/duplicate and symlink policy files rejected without overwriting targets')


if __name__ == '__main__':
    main()
