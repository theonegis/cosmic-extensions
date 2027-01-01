#!/usr/bin/python3
"""Install only verified user entry points. The system originals stay in /usr/bin."""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent
sys.path[:0] = [str(REPO/'cosmic-dam/backend'), str(REPO/'cosmic-overlays')]
import deploy
from dam.clients import linked
from dam.engine import put, digest

ROUTES = {
    'cosmic-workspaces': ('workspaces', 'overview',
        '2f085a31836910175dbd49e83b6b5e0536cd82977ee5e90296f4c2110b697467'),
    'cosmic-files-applet': ('desktop', 'desktop',
        'df0195d07b4ca98f00a4cbc82fd773565baf8252c820be271f98110a981e7864'),
}


def enable(home):
    local = home/'.local'
    kit = local/'lib/cosmic-shell-kit'
    if kit.is_symlink() or (kit/'managed').read_bytes() != b'shell-kit-v1\n':
        raise ValueError('请先安装 Shell Kit')
    deploy.verify(kit)
    for project, name, target in [
        ('cosmic-switcher','cosmic-switcher',local/'bin'),
        ('cosmic-overlays','cosmic-overlays',kit),
    ]:
        release = REPO/project/'target/release'/name
        if not linked(target/name) or release.read_bytes() != (target/name).read_bytes():
            raise ValueError('请先安装已测试的 Release 版本 '+name)
    subprocess.run(['make','-C',REPO/'cosmic-switcher','verify'],check=True)
    files = {}
    for name,(script,marker,legacy) in ROUTES.items():
        path = local/'bin'/name
        new = (ROOT/script).read_bytes()
        if path.is_symlink() or (path.exists() and path.read_bytes()!=new and digest(path.read_bytes())!=legacy):
            raise ValueError('保留已有启动器 '+str(path))
        flag = kit/marker
        if flag.is_symlink() or (flag.exists() and flag.read_bytes()!=b'enabled\n'):
            raise ValueError('保留已有标记 '+str(flag))
        files[path]=(new,0o755)
        files[flag]=(b'enabled\n',0o600)
    before = {p:(p.read_bytes(),p.stat().st_mode&0o777) if p.exists() else None for p in files}
    try:
        for path,(data,mode) in files.items():
            put(path,data,mode)
    except Exception:
        for path,old in before.items():
            if not path.is_symlink() and path.is_file() and path.read_bytes()==files[path][0]:
                if old:
                    put(path,*old)
                else:
                    path.unlink()
        raise
    print('已启用独立工作区和桌面图标入口，不更改任何桌面显示开关。')

if __name__=='__main__':
    enable(Path.home())
