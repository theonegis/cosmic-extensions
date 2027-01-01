#!/usr/bin/python3
"""Stage user-only release binaries. Keep panel lists and running applets intact."""
import argparse
import json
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

def banners(home, binary):
    """Opt in only on an installed Shell Kit. Preserve a user-owned command."""
    local=home/'.local'
    kit=local/'lib/cosmic-shell-kit'
    target=local/'bin/cosmic-shell-kit'
    entry=local/'bin/cosmic-notifications'
    data=(ROOT/'cosmic-notifications').read_bytes()
    if kit.is_symlink() or not (kit/'managed').is_file() or not (kit/'enabled').is_file():
        raise ValueError('请先启用 Shell Kit 顶栏')
    if entry.is_symlink() or target.is_symlink() or (kit/'banners').is_symlink():
        raise ValueError('保留已有的符号链接')
    if entry.exists() and entry.read_bytes()!=data:
        record=local/'state/desktop-appearance-manager/native/notifications.json'
        if not record.is_file() or json.loads(record.read_bytes()).get('sha256')!=digest(entry.read_bytes()):
            raise ValueError('保留已有的自定义通知入口')
    if binary.parent.name!='release' or not linked(binary) or not binary.is_file():
        raise ValueError('需要正常链接的 Release 构建')
    subprocess.run(['sh','-n',ROOT/'cosmic-notifications'],check=True)
    put(target,binary.read_bytes(),0o755)
    put(kit/'banners',digest(data).encode())
    put(entry,data,0o755)
    entry.chmod(0o755)
    print('已部署用户级通知服务，下一次会话启动时加载。')


def install(home, binary, enable, panel_only=False):
    local = home/'.local'
    kit = local/'lib/cosmic-shell-kit'
    target = local/'bin/cosmic-shell-kit'
    existing = local/'lib/cosmic-tabler-icons/launch'
    client = local/'lib/desktop-appearance-manager/dam/clients.py'
    changes = [(existing, T/'launch', ('d5e5917a8912ba7994f9f89fbec11fcebe9c61b8654eb227403916ac3a89f0fa',)),
               (client, B/'cosmic-dam/backend/dam/clients.py', ('9e7a7c84eb71b000fbc1c9e667ef52a1adce73d58a82cd4ab8d03d77f2fa3429','bd0eaf5cfe59542d21d8e0b7b5211ed0b8f20bba90bb4279e6b438c327b46240',
                '98c130317a82ff06ffec55c64de8180bc4c886bdf5437abe896ac4bf0377c43c',
                '641992675880a6ab8d860023dfe2d8bd097a7cde97a267b6cd66c9500e892bc5'))]
    if kit.is_symlink() or target.is_symlink() or (target.exists() and not (kit/'managed').exists()):
        raise ValueError('安装路径已被占用')
    for path, source, previous in changes:
        if path.is_symlink() or not path.is_file() or (path.read_bytes()!=source.read_bytes() and digest(path.read_bytes()) not in previous):
            raise ValueError('保留已有的自定义版本 '+str(path))
    if not linked(binary) or not binary.parent.name=='release':
        raise ValueError('需要正常链接的 Release 构建')
    theme = local/'share/icons/Colloid-Tabler/index.theme'
    if 'status/symbolic' not in theme.read_text():
        raise ValueError('需要安装 Colloid-Tabler')
    subprocess.run(['/usr/bin/python3','-B',T/'generate.py','--applets-only'],check=True)
    if not panel_only:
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
    parser.add_argument('--panel-only',action='store_true',help='只更新顶栏，跳过工作区和桌面构建')
    parser.add_argument('--enable-banners',action='store_true',help='只接管已启用 Shell Kit 的通知服务，保留面板配置')
    args=parser.parse_args()
    if args.enable_banners:
        banners(Path.home(),args.binary)
        sys.exit(0)
    install(Path.home(),args.binary,args.enable_panel,args.panel_only)
