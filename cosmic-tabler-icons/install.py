#!/usr/bin/env python3
"""Install separate top-bar entries without touching shared icon themes."""
from pathlib import Path
import argparse, os, re, subprocess, tempfile, fcntl, json
import maintain
from datetime import datetime

root=Path(__file__).resolve().parent
home=Path.home()
apps=home/'.local/share/applications'
lib=home/'.local/lib/cosmic-tabler-icons'
panel=home/'.config/cosmic/com.system76.CosmicPanel.Panel/v1'
hub='io.github.marcelogomes90.cosmic-ext-applet-status-hub'
hubdata=home/'.var/app'/hub/'data/tabler'
hubicon=hubdata/'icons/Cosmic/scalable/apps'/(hub+'-symbolic.svg')
entries={}
for component in ('Tiling','Audio','Bluetooth','Network','Battery','Notifications','Power'):
    entries[component]=('com.system76.CosmicApplet'+component,'cosmic-applet-'+component.lower())
for key in ('AppLibrary','Workspaces'):
    entries[key]=('local.Colloid.Topbar'+key+'Button','cosmic-panel-button local.Colloid.Topbar'+key)
entries['Weather']=('io.github.CosmicWeather','cosmic-weather')
entries['StatusHub']=(hub,'status-hub')
prefix='local.Tabler.Topbar'
unit='cosmic-local-build@tabler'
units=home/'.config/systemd/user'
dropin=units/(unit+'.service.d')/'tabler.conf'
recipe=lib/'maintenance'
triggers=[unit+'.path',unit+'.timer']
marker='X-Tabler-Topbar=true'

def put(path,data,mode=0o644):
    path.parent.mkdir(parents=True,exist_ok=True)
    if path.is_file() and path.read_bytes()==data and path.stat().st_mode&0o777==mode:
        return
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as tmp:
        tmp.write(data)
    os.chmod(tmp.name,mode)
    os.replace(tmp.name,path)

def desktop(key):
    old,cmd=entries[key]
    original=next(folder/(old+'.desktop') for folder in (apps,Path('/usr/share/applications'),
            home/'.local/share/flatpak/exports/share/applications',Path('/var/lib/flatpak/exports/share/applications'))
        if (folder/(old+'.desktop')).is_file())
    text=original.read_text()
    text,count=re.subn(r'^Exec=.*$',lambda _:f'Exec="{lib}/launch" {cmd}',text,count=1,flags=re.M)
    assert count==1
    text=re.sub('^X-Flatpak=.*\n','',text,flags=re.M)
    text=re.sub(r'^(Name(?:\[[^]]+\])?)=(.+)$',r'\1=\2 · Tabler',text,flags=re.M)
    return text.replace('[Desktop Entry]','[Desktop Entry]\n'+marker,1).encode()

def configure(remove):
    changes={}
    for section in ('plugins_wings','plugins_center'):
        path=panel/section
        current=path.read_text()
        new=current
        for key,(old,_) in entries.items():
            a,b=old,prefix+key
            if remove: a,b=b,a
            if f'"{a}"' in new and f'"{b}"' in new:
                raise RuntimeError('Duplicate panel entries: '+key)
            new=new.replace(f'"{a}"',f'"{b}"')
        if new!=current: changes[path]=(current,new)
    if not changes:return
    backup=home/'.local/state/cosmic-tabler-icons'/datetime.now().strftime('%Y%m%d-%H%M%S-%f')
    for path,(old,_) in changes.items(): put(backup/path.name,old.encode(),0o600)
    print('Backup',backup)
    for path,(old,new) in changes.items():
        if path.read_text()!=old:raise RuntimeError('Panel changed during install')
        put(path,new.encode(),path.stat().st_mode&0o777)

def systemctl(*args):
    subprocess.run(['systemctl','--user',*args],check=True)


def install_recipe():
    for name in (*maintain.SCRIPTS, 'maintain.py', 'assets/LICENSE'):
        put(recipe/name,(root/name).read_bytes())
    for asset in (root/'assets').glob('*.svg'):
        put(recipe/'assets'/asset.name,asset.read_bytes())
    put(dropin,(root/'maintenance.conf').read_bytes())


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--remove',action='store_true')
    parser.add_argument('--no-systemd',action='store_true',help='仅部署文件，不操作用户服务')
    args=parser.parse_args()
    targets={key:apps/(prefix+key+'.desktop') for key in entries}
    for path in targets.values():
        if path.exists() and marker not in path.read_text().splitlines():
            raise RuntimeError('Unmanaged entry: '+str(path))
    if args.remove:
        if not args.no_systemd and dropin.is_file():
            systemctl('disable','--now',*triggers)
            systemctl('stop',unit+'.service')
        configure(True)
        dropin.unlink(missing_ok=True)
        if not args.no_systemd:
            systemctl('daemon-reload')
        for name in (*maintain.SCRIPTS, 'maintain.py', 'assets/LICENSE'):
            (recipe/name).unlink(missing_ok=True)
        for source in (root/'assets').glob('*.svg'):
            (recipe/'assets'/source.name).unlink(missing_ok=True)
        maintain.READY.unlink(missing_ok=True)
        (lib/'.lock').unlink(missing_ok=True)
        for path in targets.values(): path.unlink(missing_ok=True)
        for name in ('cosmic-applets','cosmic-weather','launch','LICENSE'):
            (lib/name).unlink(missing_ok=True)
        hubicon.unlink(missing_ok=True)
    else:
        staged=root/'build/bin'
        metadata=json.loads((staged/'build.json').read_text())
        files={path:desktop(key) for key,path in targets.items()}
        lib.mkdir(parents=True,exist_ok=True)
        with (lib/'.lock').open('a') as lock:
            fcntl.flock(lock,fcntl.LOCK_EX)
            if not (maintain.valid(full=True) and maintain.digest(maintain.BINARY)==metadata['sha256']):
                maintain.publish(staged/'cosmic-applets',metadata)
            install_recipe()
            put(lib/'cosmic-weather',(staged/'cosmic-weather').read_bytes(),0o755)
            put(lib/'launch',(root/'launch').read_bytes(),0o755)
        put(lib/'LICENSE',(root/'assets/LICENSE').read_bytes())
        put(hubicon,(root/'build/icons/hub-symbolic.svg').read_bytes())
        for path,data in files.items():put(path,data)
        configure(False)
        if not args.no_systemd:
            systemctl('daemon-reload')
            systemctl('enable','--now',*triggers)
            systemctl('start',unit+'.service')
    subprocess.run(['update-desktop-database',str(apps)],check=True)

if __name__=='__main__': main()
