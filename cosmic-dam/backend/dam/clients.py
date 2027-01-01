"""Repair installed native clients only on dynamic linker failure."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from .engine import BASE, digest, put

# Paths relative to ~/.local. Separate builders already own privacy and application adapters.
CLIENTS = {
    'bin/cosmic-panel-frost': 'cosmic-panel-frost',
    'bin/cosmic-desktop-widgets': 'cosmic-desktop-widgets',
    'bin/cosmic-workspace-dots': 'cosmic-desktop-widgets',
    'bin/cosmic-status-hub': 'cosmic-status-hub',
    'bin/cosmic-shell-kit': 'cosmic-shell-kit',
    'lib/cosmic-shell-kit/cosmic-overlays': 'cosmic-overlays',
    'bin/cosmic-app-control': 'cosmic-app-control',
    'bin/cosmic-weather': 'cosmic-weather',
    'bin/cosmic-switcher': 'cosmic-switcher',
    'bin/cosmic-native-blur': 'blur-app-shell',
    'bin/blur-app-shell': 'blur-app-shell',
    'lib/cosmic-tabler-icons/cosmic-weather': 'cosmic-tabler-icons',
    'lib/cosmic-app-grid/cosmic-overlays': 'cosmic-overlays',
    'lib/cosmic-search-light/cosmic-overlays': 'cosmic-overlays',
    'lib/desktop-appearance-manager/dam-gui': 'cosmic-dam',
    'lib/desktop-appearance-manager/previous-window': 'cosmic-dam',
    'lib/cosmic-quickshot/cosmic-quickshot': 'cosmic-dam',
    'bin/cosmic-show-desktop': 'cosmic-dam',
}
LAYER = 'libgtk4-layer-shell.so.0'


def linked(path):
    result = subprocess.run(['/usr/bin/ldd','-r',path], env={'LC_ALL':'C','PATH':'/usr/bin:/bin'},
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
    return result.returncode == 0 and not any(m in result.stdout for m in ('not found','undefined symbol'))


def build(project, name, local, stage):
    folder = project.name
    check = ['git','status','--porcelain','--',folder]
    if folder == 'cosmic-dam' and name == 'dam-gui':
        check.extend(['cosmic-overlays/src/theme.rs', 'cosmic-overlays/src/palette.rs'])
    if folder in ('cosmic-app-control','cosmic-weather','cosmic-status-hub','cosmic-tabler-icons'):
        check.extend(['cosmic-shell-kit/src/popup.rs', 'cosmic-shell-kit/src/glass.rs'])
    if folder == 'cosmic-desktop-widgets':
        check.extend(['cosmic-shell-kit/src/glass.rs', 'cosmic-icon-fix/resolver.rs',
                      'cosmic-weather/src/deadline.rs', 'cosmic-weather/src/weather.py'])
    if folder == 'cosmic-panel-frost':
        check.append('blur-app-shell/native/src/wire.rs')
    if folder == 'cosmic-shell-kit':
        check.append('cosmic-tabler-icons')
    if folder == 'cosmic-tabler-icons':
        check.append('cosmic-weather')
    if subprocess.check_output(check, cwd=project.parent).strip():
        raise ValueError('源码有未提交的改动，跳过自动编译 '+folder)
    def run(*args):
        subprocess.run(args, cwd=project, check=True)
    if folder == 'cosmic-dam' and name != 'dam-gui':
        sources = {'previous-window': project/'backend/switch/switch.c',
                   'cosmic-quickshot': local/'lib/cosmic-quickshot/shot.c',
                   'cosmic-show-desktop': local/'lib/cosmic-show-desktop/toggle.c'}
        run('./backend/switch/build', stage/name, sources[name])
        return stage/name
    if folder == 'blur-app-shell':
        if name=='cosmic-native-blur':
            run('bash','build-native.sh')
            return project/'build/native/release'/name
        run('bash','build-settings.sh')
        return project/'build/ui-target/release'/name
    if folder == 'cosmic-tabler-icons':
        run('/usr/bin/python3','-B','generate.py')
        run('bash','weather.sh')
        return project/'build/weather/target/release'/name
    args = ['build','--release','--locked','--target-dir','target']
    if folder == 'cosmic-dam':
        run('./build.sh','--target-dir','target')
    elif folder == 'cosmic-switcher':
        run('./scripts/build',*args,'--no-default-features')
    elif folder == 'cosmic-overlays':
        run('./build-local',*args)
    else:
        run('cargo',*args,'--bins')
    return project/'target/release'/name


def repair(dest, project, local):
    name = dest.name
    before = dest.read_bytes()
    updates = {}
    overlay = name == 'cosmic-overlays'
    if name == 'cosmic-panel-frost':
        stamp = local/'lib/cosmic-panel-frost/binary'
        if stamp.read_text().strip() != digest(before):
            raise ValueError('保留手动修改的面板扩展')
    if overlay:
        stamp = dest.parent/'native.sha256'
        entries = dict(line.split() for line in stamp.read_text().splitlines())
        if entries.get(name) != digest(before) or set(entries)-{name,LAYER}:
            raise ValueError('浮层清单与安装不一致')
        lib = dest.parent/LAYER
        if lib.is_symlink() or (lib.exists() and digest(lib.read_bytes()) != entries.get(LAYER)):
            raise ValueError('保留已改动的浮层库')
        if LAYER in entries and not lib.exists():
            sources = [local/'lib'/app/LAYER for app in ('cosmic-app-grid','cosmic-search-light')]
            sources.extend((project/'build/deps/usr/lib').glob('*/'+LAYER))
            for source in sources:
                if source.is_file() and digest(data := source.read_bytes()) == entries[LAYER]:
                    put(lib, data, 0o755)
                    break
            else:
                raise ValueError('未找到与安装清单一致的浮层库')
            if linked(dest):
                return
    elif name in ('blur-app-shell','cosmic-native-blur'):
        stamp = local/'state/blur-app-shell'/('native.sha256' if name=='cosmic-native-blur' else 'settings.sha256')
        if stamp.read_text().strip() != digest(before):
            raise ValueError('磨砂设置已手动修改')
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        stage = Path(tmp)
        candidate = build(project, name, local, stage)
        if overlay and lib.exists():
            put(stage/LAYER, lib.read_bytes(), 0o755)
        data = candidate.read_bytes()
        put(stage/name, data, 0o755)
        if not linked(stage/name) or dest.read_bytes() != before:
            raise ValueError('候选版本依赖异常或原文件已变化')
        if overlay:
            entries[name] = digest(data)
            updates[stamp] = ''.join(f'{k} {v}\n' for k,v in entries.items()).encode()
        elif name == 'cosmic-panel-frost':
            subprocess.run([stage/name,'--check'],check=True,timeout=5)
            updates[stamp] = digest(data).encode()
        elif name in ('blur-app-shell','cosmic-native-blur'):
            updates[stamp] = digest(data).encode()
        elif name == 'cosmic-switcher':
            active = json.loads((local/'state/cosmic-switcher/active.json').read_text())
            manifest = Path(active['backup'])/'manifest.json'
            if not manifest.resolve().is_relative_to((local/'state/cosmic-switcher').resolve()):
                raise ValueError('切换器记录路径异常')
            records = json.loads(manifest.read_text())
            key = '.local/bin/cosmic-switcher'
            if records.get(key) != digest(before):
                raise ValueError('切换器有本地修改')
            records[key] = digest(data)
            updates[manifest] = json.dumps(records,indent=2).encode()
        elif name == 'cosmic-quickshot':
            helper = local/'lib/desktop-appearance-manager/helpers/.local/lib/cosmic-quickshot'/name
            if helper.is_file() and helper.read_bytes() == before:
                updates[helper] = data
        try:
            put(dest, data, 0o755)
            if not linked(dest):
                raise ValueError('安装后依赖检查失败')
            for path, content in updates.items():
                put(path, content, path.stat().st_mode & 0o777)
        except Exception:
            if dest.read_bytes() == data:
                put(dest, before, 0o755)
            raise


def session_entry(local, project, name, marker, source):
    # Only restore a missing launcher with a recorded installation. The
    # session owns the panel/daemon pair, so never restart either here.
    stamp=local/'lib'/project.name/marker
    if not stamp.is_file():
        return
    entry=local/'bin'/name
    data=(project/source).read_bytes()
    if entry.is_symlink() or (entry.exists() and digest(entry.read_bytes())!=stamp.read_text().strip()):
        raise ValueError('保留手动修改的入口 '+name)
    if digest(data)!=stamp.read_text().strip():
        raise ValueError('入口版本已变化，请重新验证 '+name)
    if not entry.exists():
        put(entry,data,0o755)
    if not os.access(entry,os.X_OK):
        entry.chmod(0o755)


def maintain(local, root):
    checked = repaired = 0
    errors = []
    if (local/'lib/cosmic-input-memory/ready.json').is_file():
        from . import input_memory
        try:
            checked += 1
            if input_memory.install(local.parent, root/'cosmic-dam/backend', automatic=True):
                repaired += 1
                print('已重建输入法记忆插件，下次启动 Fcitx 生效')
        except (ValueError, OSError, KeyError, subprocess.SubprocessError) as exc:
            errors.append(f'cosmicmemory {exc}')
    for rel, project in CLIENTS.items():
        dest = local/rel
        if not dest.is_file() or dest.is_symlink() or not dest.resolve().is_relative_to(local.resolve()):
            continue
        try:
            checked += 1
            if not linked(dest):
                repair(dest, root/project, local)
                repaired += 1
                print('已修复，下次启动生效',rel)
            if dest.name=='cosmic-native-blur':
                from .native_blur import sync
                sync(local.parent)
            if project == 'cosmic-shell-kit':
                session_entry(local,root/project,'cosmic-notifications','banners','cosmic-notifications')
            if project == 'cosmic-panel-frost' and (local/'lib'/project/'binary').is_file():
                if not os.access('/usr/bin/cosmic-panel',os.X_OK):
                    raise ValueError('未找到系统面板')
                if digest(dest.read_bytes()) != (local/'lib'/project/'binary').read_text().strip():
                    raise ValueError('面板扩展已变化')
                subprocess.run([dest,'--check'],check=True,timeout=5)
                session_entry(local,root/project,'cosmic-panel','launcher','launcher')
            if project == 'cosmic-status-hub':
                from .tray_icons import refresh
                refresh(local)
        except (ValueError, OSError, KeyError, subprocess.SubprocessError) as exc:
            errors.append(f'{rel} {exc}')
    print(f'检查 {checked} 项，修复 {repaired} 项')
    if errors:
        raise ValueError('\n'.join(errors))


if __name__ == '__main__':
    maintain(Path.home()/'.local', Path((BASE/'client-root').read_text().strip()))
