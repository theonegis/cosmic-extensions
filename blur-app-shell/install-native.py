#!/usr/bin/python3
"""Install the Wayland relay and migrate a DAM desktop without restarting it."""
import fcntl
import json
import os
from pathlib import Path
import stat
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
BACKEND = ROOT.parent/'cosmic-dam/backend'
AUTO = ROOT.parent/'cosmic-auto-build'
sys.path.insert(0, str(BACKEND))
from dam import native_blur, shortcuts
from dam.engine import put, digest
from dam.clients import linked

HOME = Path.home()
LOCAL = HOME/'.local'
LIB = LOCAL/'lib'
DAM = LIB/'desktop-appearance-manager'
STATE = LOCAL/'state/blur-app-shell'
RECIPES = LIB/'cosmic-auto-build'
UNITS = HOME/'.config/systemd/user'
COMP = 'cosmic-local-build@comp'
CONTROL = ['systemctl','--user']


def retire_plan():
    """Only retire the known DAM build and its own matching recipe files."""
    launcher = LOCAL/'bin/cosmic-comp'
    stock = (BACKEND/'policy/cosmic-comp').read_bytes()
    # Accept only the exact legacy DAM fragment in an otherwise stock launcher.
    data = launcher.read_bytes() if launcher.is_file() else stock
    prefix, start, rest = data.partition(b'# BEGIN blur-app-shell\n')
    body, end, suffix = rest.partition(b'# END blur-app-shell\n')
    if digest(start+body+end) == '7efa1cc42e6b977bf3a160ee0304ff1633f944b111b93c96f33cb1ae0cf67186':
        data = prefix+suffix
    if launcher.is_symlink() or data != stock:
        raise ValueError('合成器启动器有其他修改，已保留')
    recorded = RECIPES/'comp.json'
    binary = LIB/'blur-app-shell/cosmic-comp'
    old = []
    if binary.exists() or recorded.exists():
        receipt = json.loads(recorded.read_bytes())
        paths = {binary:receipt['sha256']}
        for name in ['snap-size.patch','workspace-cube.patch','app-blur.patch','nudge.patch']:
            paths[RECIPES/name] = receipt['inputs'][2][name]
        for p, expected in paths.items():
            if p.is_symlink() or digest(p.read_bytes())!=expected:
                raise ValueError('本地版本有变更，保留 '+str(p))
        old.extend([*paths,recorded])
        installed = binary.parent/'installed'
        if installed.exists() and installed.read_text().strip()==receipt['inputs'][0]:
            old.append(installed)
    service = UNITS/(COMP+'.service.d')
    unit = service/'auto.conf'
    if unit.is_file() and not unit.is_symlink() and digest(unit.read_bytes()) == '2338b2cec13688cd722e6a3b2f8c81730e257a3a9a187da0ec11077a2f58a20b':
        old.append(unit)
    for suffix in ['service','timer']:
        p=UNITS/(COMP+'.'+suffix+'.d/zz-dam-performance.conf')
        if p.is_file() and not p.is_symlink() and ('maintain.py comp' in p.read_text() or
                (suffix=='timer' and p.read_text().startswith('[Timer]\nOnStartupSec=\nOnActiveSec='))):
            old.append(p)
    return launcher, stock, old


def shortcuts_plan():
    # Preserve the key combinations and any user-selected replacement apps.
    for file, home in [(HOME/shortcuts.PROFILE,Path('@HOME@')),
                       (HOME/'.config/cosmic'/shortcuts.ENTRY,HOME)]:
        if not file.is_file() or file.is_symlink():
            continue
        text = file.read_text()
        updated = shortcuts.with_blur(text, home)
        if text!=updated:
            if shortcuts.parse(text).keys()!=shortcuts.parse(updated).keys():
                raise ValueError('快捷键解析不一致')
            yield file,updated.encode(),stat.S_IMODE(file.stat().st_mode)


def warp_launcher():
    path = LOCAL/'bin/warp-terminal'
    data = (ROOT/'warp-terminal').read_bytes()
    if not Path('/usr/bin/warp-terminal').is_file():
        return []
    if path.exists() and path.read_bytes()!=data:
        legacy = LIB/'desktop-repair/warp-entry'
        if not legacy.is_file() or not is_managed_warp(path,legacy):
            print('保留自定义 Warp 启动器')
            return []
    return [(path,data,0o755)]


def is_managed_warp(path, template):
    import re
    pattern = re.escape(template.read_bytes()).replace(b'@FILE@',b'[^"\\n]+').replace(b'@STAMP@',b'[0-9:\\n]+')
    return bool(re.fullmatch(pattern,path.read_bytes()))


def install():
    if not (DAM/'dam/engine.py').is_file() or not (LOCAL/'bin/dam').is_file():
        raise ValueError('请先安装 DAM')
    if not os.access('/usr/bin/cosmic-comp',os.X_OK):
        raise ValueError('系统合成器不可用')
    launcher, stock, remove = retire_plan()
    files = []
    for name, target, stamp in [('cosmic-native-blur','native','native'),('blur-app-shell','ui-target','settings')]:
        exe = ROOT/'build'/target/'release'/name
        if not linked(exe):
            raise ValueError('构建缺少依赖 '+name)
        dest = LOCAL/'bin'/name
        mark = STATE/(stamp+'.sha256')
        if dest.exists() and (not mark.is_file() or digest(dest.read_bytes())!=mark.read_text().strip()):
            raise ValueError('保留本地修改 '+name)
        files.extend([(dest,exe.read_bytes(),0o755),(mark,digest(exe.read_bytes()).encode(),0o600)])
    subprocess.run([ROOT/'build/native/release/cosmic-native-blur','--check'],check=True)
    for mod in ['__main__','native_blur','clients','input_memory','hub','health','system','recipes','policy','shortcuts']:
        files.append((DAM/('dam/'+mod+'.py'),(BACKEND/('dam/'+mod+'.py')).read_bytes(),0o644))
    if (LIB/'desktop-repair/maintain').is_file():
        files.append((LIB/'desktop-repair/maintain',(BACKEND/'maintenance/scripts/desktop-repair/maintain').read_bytes(),0o755))
    if (RECIPES/'visual.py').is_file():
        files.append((RECIPES/'visual.py',(AUTO/'visual.py').read_bytes(),0o600))
    files.extend(warp_launcher())
    files.extend(shortcuts_plan())
    if any(p.is_symlink() for p,_,_ in files):
        raise ValueError('不替换符号链接')
    if subprocess.run(CONTROL+['is-active','--quiet',COMP+'.service']).returncode==0:
        raise ValueError('请等待本轮合成器维护结束')
    RECIPES.mkdir(parents=True, exist_ok=True)
    if remove:
        subprocess.run(CONTROL+['disable','--now',COMP+'.timer',COMP+'.path'],check=True)
    with (RECIPES/'build.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX)
        if retire_plan()!=(launcher,stock,remove):
            raise ValueError('安装状态已变化')
        for p,data,mode in files:
            put(p,data,mode)
        print('\n'.join(native_blur.sync(HOME)))
        subprocess.run([LOCAL/'bin/dam','hub','live'],check=True,stdout=subprocess.DEVNULL)
        put(launcher,stock,0o755)
        if launcher.read_bytes()!=stock:
            raise ValueError('原版启动器验证失败')
        for p in remove:
            p.unlink()
    subprocess.run(CONTROL+['daemon-reload'],check=True)
    subprocess.run(['update-desktop-database',LOCAL/'share/applications'],check=True)
    print('已切换到系统原版。保存工作并重新登录后生效。')


if __name__=='__main__':
    install()
