#!/usr/bin/python3
"""Publish a checked release. Only retire launchers whose commands we recognize."""
from pathlib import Path
import os
import shlex
import subprocess
import configparser
import tempfile

ROOT=Path(__file__).resolve().parent

OLD = {
    'local.cosmic.DesktopWidgets': ['cosmic-desktop-widgets'],
    'io.github.BlurAppShell': ['blur-app-shell'],
    'local.cosmic.PrivacySettings': ['cosmic-privacy','--manage'],
}


def retire(home):
    apps=home/'.local/share/applications'
    for key,cmd in OLD.items():
        file=apps/(key+'.desktop')
        binary=home/'.local/bin'/cmd[0]
        if not file.is_file() or file.is_symlink() or not os.access(binary,os.X_OK):
            continue
        raw=file.read_bytes()
        cfg=configparser.ConfigParser(interpolation=None, strict=False, delimiters=('=',))
        cfg.optionxform=str
        cfg.read_string(raw.decode())
        item=cfg['Desktop Entry']
        if (item.get('Type')=='Application' and not item.get('Actions') and 'X-CosmicApplet' not in item
                and shlex.split(item.get('Exec','')) in (cmd,[str(binary),*cmd[1:]])
                and file.read_bytes()==raw):
            file.unlink()
            print('已合并入口',key)


def install(home):
    base=home/'.local/lib/desktop-appearance-manager'
    exe=ROOT/'target/release/dam-gui'
    launcher=home/'.local/bin/dam'
    if launcher.resolve()!=base/'desktop-appearance-manager' or not launcher.is_file():
        raise SystemExit('请先完整安装 DAM')
    if not exe.is_file() or not os.access(exe,os.X_OK):
        raise SystemExit('请先运行 ./build.sh')
    result=subprocess.check_output(['ldd','-r',exe],text=True,stderr=subprocess.STDOUT)
    if 'not found' in result or 'undefined symbol' in result:
        raise SystemExit('GUI 运行库不完整')
    file='local.cosmic.Appearance.desktop'
    desktop=(ROOT/file).read_text().replace('@HOME@',str(home)).encode()
    with tempfile.TemporaryDirectory() as temp:
        test=Path(temp)/file
        test.write_bytes(desktop)
        subprocess.run(['desktop-file-validate',test],check=True)
    subprocess.run([launcher,'hub','tools'],stdout=subprocess.DEVNULL,check=True)
    logo='local.cosmic.Appearance.svg'
    icons=home/'.local/share/icons/hicolor/scalable/apps'
    icons.mkdir(parents=True,exist_ok=True)
    for target,data,mode in [(base/'dam-gui',exe.read_bytes(),0o755),
                             (icons/logo,(ROOT/logo).read_bytes(),0o644),
                             (home/'.local/share/applications'/file,desktop,0o644)]:
        if target.is_symlink():
            raise ValueError('保留现有链接 '+str(target))
        if target.is_file() and target.read_bytes()==data and target.stat().st_mode&0o777==mode:
            continue
        with tempfile.TemporaryDirectory(dir=target.parent) as folder:
            new=Path(folder)/'new'
            new.write_bytes(data)
            new.chmod(mode)
            new.replace(target)
    # An existing cache can hide new files in a pre-existing apps directory.
    theme=icons.parent.parent
    if (theme/'icon-theme.cache').is_file():
        subprocess.run(['gtk-update-icon-cache','-f','-t',theme],check=True)
    retire(home)


if __name__=='__main__':
    if not os.getuid():
        raise SystemExit('请以桌面用户安装')
    install(Path.home())
