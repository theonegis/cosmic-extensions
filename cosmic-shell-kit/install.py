#!/usr/bin/python3
"""Stage user-only release binaries. Keep panel lists and running applets intact."""
import argparse
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
B = ROOT.parent
T = B/'cosmic-tabler-icons'
sys.path[:0] = [str(B/'cosmic-dam/backend'), str(B/'cosmic-overlays')]
import deploy
from dam.engine import put, digest
from dam.clients import linked

def install(home, binary, enable):
    local = home/'.local'
    kit = local/'lib/cosmic-shell-kit'
    target = local/'bin/cosmic-shell-kit'
    existing = local/'lib/cosmic-tabler-icons/launch'
    client = local/'lib/desktop-appearance-manager/dam/clients.py'
    changes = [(existing, T/'launch', '2393906a82b02b5e8497e38f65a686809f82e34bae24e7d09c56ac2a5ead4a0c'),
               (client, B/'cosmic-dam/backend/dam/clients.py', '04e960254716beeeab14c65f98e832307a3750ee7e6ea7e258065d1c20e337f1')]
    if kit.is_symlink() or target.is_symlink() or (target.exists() and not (kit/'managed').exists()):
        raise ValueError('安装路径已被占用')
    for path, source, previous in changes:
        if path.is_symlink() or not path.is_file() or (path.read_bytes()!=source.read_bytes() and digest(path.read_bytes())!=previous):
            raise ValueError('保留已有的自定义版本 '+str(path))
    if not linked(binary) or not binary.parent.name=='release':
        raise ValueError('需要正常链接的 Release 构建')
    theme = local/'share/icons/Colloid-Tabler/index.theme'
    if 'status/symbolic' not in theme.read_text():
        raise ValueError('需要安装 Colloid-Tabler')
    subprocess.run(['/usr/bin/python3','-B',T/'generate.py','--applets-only'],check=True)
    deploy.stage(kit,put)
    put(target,binary.read_bytes(),0o755)
    put(kit/'managed',b'shell-kit-v1\n',0o644)
    # Mirror the existing index to keep all other icon contexts intact.
    icons = kit/'icons/Colloid-Tabler'
    put(icons/'index.theme',theme.read_bytes(),0o644)
    for p in (T/'build/icons').glob('*.svg'):
        if p.stem.startswith(('audio-volume-','media-','system-shutdown-','bluetooth-','cosmic-applet-bluetooth-','com.system76.CosmicAppletTiling.')):
            put(icons/'status/symbolic'/p.name,p.read_bytes(),0o644)
    put(kit/'LICENSE', (T/'assets/LICENSE').read_bytes(),0o644)
    if not linked(target):
        raise ValueError('安装后动态链接异常')
    for path, source, _ in changes:
        put(path,source.read_bytes(),path.stat().st_mode & 0o777)
    if enable:
        put(kit/'enabled',b'panel\n',0o600)
    print('已安装，保留面板、快捷键、手势及桌面配置。未重启正在运行的面板。')

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--binary',type=Path,default=ROOT/'target/release/cosmic-shell-kit')
    parser.add_argument('--enable-panel',action='store_true')
    args=parser.parse_args()
    install(Path.home(),args.binary,args.enable_panel)
