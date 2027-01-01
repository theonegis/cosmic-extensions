#!/usr/bin/python3
"""Release installer and independent DAM recipe. Do not re-enable the applet on updates."""
from pathlib import Path
import fcntl
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent
HOME = Path.home()
BASE = HOME/'.local/lib/cosmic-privacy'
BIN = HOME/'.local/bin/cosmic-privacy'
UNITS = HOME/'.config/systemd/user'
CENTER = HOME/'.config/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_center'
TASK = 'cosmic-local-build@privacy'
PLUGIN = 'local.cosmic.Privacy'
PACKAGES = ('cosmic-panel', 'pipewire-bin', 'wireplumber', 'xdg-desktop-portal',
            'xdg-desktop-portal-cosmic', 'systemd', 'flatpak')
RESOLVER = '../cosmic-icon-fix/resolver.rs'


def put(path, data, mode=0o644):
    if path.is_symlink():
        raise ValueError(f'保留已有链接 {path}')
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_file() and path.read_bytes()==data and path.stat().st_mode & 0o777 == mode:
        return
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
        out.write(data)
    tmp=Path(out.name)
    try:
        tmp.chmod(mode)
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)


def layout(text, remove=False):
    if not re.fullmatch(r'\s*Some\(\[\s*(?:"[^"\\]+"\s*,\s*)*(?:"[^"\\]+"\s*)?\]\)\s*', text):
        raise ValueError('无法识别的顶栏配置，未修改')
    ids=re.findall(r'"([^"]+)"', text)
    if ids.count(PLUGIN)>1:
        raise ValueError('重复的隐私小程序，未修改')
    ids=[x for x in ids if x!=PLUGIN]
    if not remove:
        weather=[x for x in ids if x in ('local.Tabler.TopbarWeather','io.github.CosmicWeather')]
        if len(weather)!=1:
            raise ValueError('未找到唯一的天气组件，未修改')
        ids.insert(ids.index(weather[0])+1,PLUGIN)
    if ids==re.findall(r'"([^"]+)"', text):
        return text
    return 'Some([\n'+''.join(f'    "{i}",\n' for i in ids)+'])'+('\n' if text.endswith('\n') else '')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def files():
    return ['Cargo.toml','Cargo.lock',RESOLVER,
            '../cosmic-shell-kit/src/popup.rs','../cosmic-shell-kit/src/glass.rs']+[
        str(p.relative_to(ROOT)) for p in sorted((ROOT/'src').glob('*.rs'))]


def inputs():
    version=subprocess.check_output(['dpkg-query','-W','-f=${Package} ${db:Status-Status} ${Version}\\n',*PACKAGES], text=True)
    if not all(' installed ' in line for line in version.splitlines()):
        raise RuntimeError('等待系统包安装完成')
    return dict(packages=version, builder=digest(Path(__file__)), sources={name:digest(ROOT/name) for name in files()})


def ctl(*args):
    subprocess.run(['systemctl','--user',*args],check=True)


def verify(binary):
    result=subprocess.run(['ldd', '-r', binary], text=True,capture_output=True,check=True)
    if any(msg in result.stdout+result.stderr for msg in ('not found','undefined symbol')):
        raise RuntimeError('运行库不完整，未发布')


def publish(install):
    receipt=BASE/'ready.json'
    current=inputs()
    previous=json.loads(receipt.read_bytes()) if receipt.is_file() else {}
    if BIN.exists() and not previous:
        raise RuntimeError('保留已有的非托管启动器')
    if not install and BIN.is_file() and previous==dict(inputs=current,sha256=digest(BIN)):
        verify(BIN)
        print('隐私组件已通过校验，跳过编译')
        return
    cargo=HOME/'.cargo/bin/cargo'
    target=ROOT/'target' if install else HOME/'.cache/cosmic-privacy/target'
    env=dict(os.environ,PATH=f"{HOME}/.cargo/bin:/usr/bin:/bin")
    for command in ('test','build'):
        subprocess.run([cargo,command,'--frozen','--release','--target-dir',target,'-j3'],
                       cwd=ROOT,env=env,check=True)
    candidate=target/'release/cosmic-privacy'
    verify(candidate)
    if inputs()!=current:
        raise RuntimeError('构建时依赖变化，请重试')
    if install:
        for name in [*files(),'maintain.py']:
            dest=BASE/'sources/cosmic-privacy'/name if name!='maintain.py' else BASE/name
            put(dest,(ROOT/name).read_bytes())
    old=BIN.stat().st_ino if BIN.exists() else None
    put(BIN,candidate.read_bytes(),0o755)
    if old and old!=BIN.stat().st_ino:
        ctl('try-restart','cosmic-privacy.service')
        # The panel respawns only the old embedded applet. Never stop other apps.
        for proc in Path('/proc').glob('[0-9]*'):
            try:
                if ((proc/'exe').stat().st_ino==old and
                    (proc/'exe').readlink()==Path(str(BIN)+' (deleted)') and
                    (proc/'cmdline').read_bytes().count(b'\0')==1):
                    os.kill(int(proc.name),signal.SIGTERM)
            except OSError:
                continue
    put(receipt,json.dumps(dict(inputs=current,sha256=digest(BIN)),sort_keys=True).encode(),0o600)
    print('已安装隐私组件 Release 版')


def setup(remove):
    old=CENTER.read_text()
    new=layout(old,remove)
    if not remove:
        publish(True)
        for desktop in (ROOT/'data').glob('*.desktop'):
            if (desktop.name == 'local.cosmic.PrivacySettings.desktop'
                    and (HOME/'.local/lib/desktop-appearance-manager/dam-gui').is_file()):
                continue
            text=desktop.read_text().replace('Exec=cosmic-privacy',f'Exec="{BIN}"')
            put(HOME/'.local/share/applications'/desktop.name,text.encode())
        first=not (UNITS/(TASK+'.service')).exists()
        for unit in (ROOT/'data').glob('*.service'):
            put(UNITS/unit.name,unit.read_bytes())
        ctl('daemon-reload')
        ctl('enable','--now','cosmic-privacy.service')
        if first:
            ctl('enable','--now',TASK+'.path',TASK+'.timer')
        for _ in range(50):
            if (Path(os.environ['XDG_RUNTIME_DIR'])/'cosmic-privacy/status.json').is_file():
                break
            time.sleep(.1)
        else:
            raise RuntimeError('监测服务未就绪，未改动顶栏')
    if CENTER.read_text()!=old:
        raise RuntimeError('配置已变动，保留现状')
    if old!=new:
        put(CENTER,new.encode(),CENTER.stat().st_mode & 0o777)
    if remove:
        ctl('disable','--now',TASK+'.path',TASK+'.timer','cosmic-privacy.service')


if __name__=='__main__':
    if os.getuid()==0:
        raise SystemExit('请使用当前桌面用户')
    BASE.mkdir(parents=True,exist_ok=True)
    with (BASE/'install.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX)
        if sys.argv[1:] in (['install'],['disable']):
            setup(sys.argv[1]=='disable')
        elif not sys.argv[1:] and ROOT==BASE:
            ROOT=BASE/'sources/cosmic-privacy'
            publish(False)
        else:
            raise SystemExit('用法：python3 -B maintain.py install|disable')
