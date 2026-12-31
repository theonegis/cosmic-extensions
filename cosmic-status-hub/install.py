#!/usr/bin/env python3
"""Install the native tray. Preserve existing panel slots, order and preferences."""
from pathlib import Path
import argparse
import os
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent/'cosmic-dam/backend'))
from dam import tray_icons, widgets
from dam.engine import put
from dam.clients import linked

ID = 'local.cosmic.StatusHub'
FLATPAK = 'io.github.marcelogomes90.cosmic-ext-applet-status-hub'
OLD = ('local.Tabler.TopbarStatusHub', FLATPAK)


def migrate(home):
    cosmic = home/'.config/cosmic'
    cfg = cosmic/ID/'v1'
    for key,default in [('order','[]'),('pinned','[(id:"Fcitx",dup:0)]'),('hub-side','Right')]:
        target = cfg/key
        if target.exists():
            continue
        old = cosmic/FLATPAK/'v1'/key
        put(target, old.read_bytes() if old.is_file() else (default+'\n').encode())


def activate(home):
    panel = widgets.Panel(home)
    found = [i for zone in panel.zones for i in zone if i in (*OLD,ID)]
    if len(found)>1:
        raise ValueError('检测到多个托盘，请先在面板设置中确认保留的位置')
    if not found:
        panel.edit(ID,2)
    elif found[0]!=ID:
        for path,original in zip(panel.paths,panel.raw):
            token = '"'+found[0]+'"'
            if token in original:
                if path.read_text()!=original:
                    raise ValueError('面板已变动，请重新运行安装程序')
                put(path, original.replace(token,'"'+ID+'"',1).encode(), path.stat().st_mode & 0o777)
                return


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--stage',action='store_true',help='只部署和验证，不切换面板')
    parser.add_argument('--activate',action='store_true',help='仅切换已部署的面板')
    args=parser.parse_args()
    home=Path.home()
    local=home/'.local'
    binary=local/'bin/cosmic-status-hub'
    if not args.activate:
        source=Path(os.getenv('CARGO_TARGET_DIR',ROOT/'target'))/'release'/binary.name
        if not linked(source):
            raise RuntimeError('Release 程序缺少运行库')
        migrate(home)
        tray_icons.sync(local/'lib/cosmic-status-hub')
        put(binary,source.read_bytes(),0o755)
        put(local/'share/icons/hicolor/scalable/apps'/(ID+'-symbolic.svg'),
            (ROOT.parent/'cosmic-tabler-icons/assets/activity.svg').read_bytes(),0o644)
        desktop=local/'share/applications'/(ID+'.desktop')
        put(desktop,(ROOT/desktop.name).read_text().replace('@HOME@',str(home)).encode(),0o644)
        subprocess.run(['desktop-file-validate',desktop],check=True)
    if not args.stage:
        if ID not in widgets.applets(home) or not linked(binary):
            raise RuntimeError('请先安装状态中心')
        activate(home)

if __name__=='__main__':
    main()
