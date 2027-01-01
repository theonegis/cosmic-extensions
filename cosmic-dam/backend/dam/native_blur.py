"""Connect enabled Wayland desktop entries to the per-application relay."""
import json
import os
import shlex
import re
import stat
from pathlib import Path
from .engine import SAFE, command, parse, put

SYSTEM = Path('/usr/share/applications')
BINARY = Path('.local/bin/cosmic-native-blur')


def prefix(home, key):
    return f'{home/BINARY} --app {key} -- '


def wrap(home, key, text):
    """Prefix only Exec fields, preserving field codes, flags, translations and actions."""
    if not SAFE.fullmatch(key) or key.startswith('wps-office') or not (home/BINARY).is_file():
        return text
    if not re.fullmatch(r'[\w./+-]+', str(home)):
        raise ValueError('用户目录无法安全用于启动命令')
    marker = prefix(home, key)
    def replace(m):
        command = m[1]
        if not command or 'cosmic-native-blur' in command:
            return m[0]
        return 'Exec=' + marker + command
    return re.sub(r'(?m)^Exec=([^\r\n]*)', replace, text)


CONTROL_APPS = {
    'chatgpt': ('chatgpt','/usr/bin/chatgpt','@HOME@/.local/bin/chatgpt'),
    'wechat': ('/usr/bin/wechat',),
    'com.rokartur.rscode': ('/usr/share/rscode/rscode',),
    'com.follow.clash': ('FlClash','/usr/bin/FlClash','/opt/FlClash/FlClash'),
    'wemeetapp': ('@HOME@/.local/bin/wemeet-wayland',),
}


def control_path(home,key):
    if key not in CONTROL_APPS:
        raise ValueError('该应用暂不支持窗口装饰')
    return home/'.config/blur-app-shell'/('controls-'+key)


def controls(home,key):
    path=control_path(home,key)
    if path.is_symlink() or not path.parent.resolve().is_relative_to(home.resolve()):
        return 'unknown'
    if not path.exists():
        return 'off'
    if path.is_file() and path.stat().st_size==2:
        data=path.read_bytes()
        if key=='chatgpt' and data==b'2\n':
            return 'legacy'
        return '3' if data==b'3\n' else 'unknown'
    return 'unknown'


def _flclash_startup(home,key,enabled):
    # FlClash writes a separate login launcher. Never create it or change
    # its enabled state, custom commands, or the URL handler.
    if key!='com.follow.clash':
        return
    auto=home/'.config/autostart/FlClash.desktop'
    if auto.is_symlink() or not auto.is_file() or not auto.resolve().is_relative_to(home.resolve()):
        return
    original=auto.read_bytes()
    marker=prefix(home,key).encode()
    stock=b'/opt/FlClash/FlClash'
    before,after=(stock,marker+stock) if enabled else (marker+stock,stock)
    if re.findall(rb'(?m)^Exec=([^\r\n]*)',original)!=[before]:
        return
    if auto.read_bytes()!=original:
        raise ValueError('FlClash 自启动入口已变化，请刷新')
    updated=re.sub(rb'(?m)^Exec=[^\r\n]*',lambda _: b'Exec='+after,original)
    put(auto,updated,stat.S_IMODE(auto.stat().st_mode)&0o777)


def set_controls(home,key,layout):
    path=control_path(home,key)
    if layout not in ('off','3') or controls(home,key)=='unknown':
        raise ValueError('窗口装饰配置无效，已保留原文件')
    if layout=='off':
        _flclash_startup(home,key,False)
        path.unlink(missing_ok=True)
        return
    if not (home/BINARY).is_file() or not os.access(home/BINARY,os.X_OK):
        raise ValueError('请先安装新版 Wayland 窗口扩展 cosmic-native-blur')
    connect(home,key,for_controls=True)
    _flclash_startup(home,key,True)
    put(path,(layout+'\n').encode())


def connect(home,key,for_controls=False):
    apps=home/'.local/share/applications'
    target=apps/(key+'.desktop')
    source=target if target.exists() else SYSTEM/target.name
    if key.startswith('wps-office') or target.is_symlink() or not source.is_file():
        if for_controls:
            raise ValueError('未找到可管理的应用入口')
        return key+' · 跳过 XWayland 或未找到本地入口'
    original=source.read_text()
    entry=parse(original)
    cmd=entry.get('Exec','')
    if (any(entry.get(field,'').lower()=='true' for field in
            ('Hidden','DBusActivatable','Terminal','X-CosmicApplet')) or
            not cmd or 'X-Flatpak' in entry or 'flatpak run' in cmd or
            'QT_QPA_PLATFORM=xcb' in cmd or 'GDK_BACKEND=x11' in cmd):
        if for_controls:
            raise ValueError('不支持此启动方式，已保留原入口')
        return key+' · 保留原启动方式'
    if for_controls:
        launch=cmd.removeprefix(prefix(home,key))
        args=shlex.split(launch)
        expected={p.replace('@HOME@',str(home)) for p in CONTROL_APPS[key]}
        if (command(launch) not in expected
                or (key=='wechat' and 'QT_QPA_PLATFORM=wayland' not in args)
                or any(a.startswith('--ozone-platform=') and a!='--ozone-platform=wayland' for a in args)
                or not target.parent.resolve().is_relative_to(home.resolve())):
            raise ValueError('请先检查应用的 Wayland 启动命令，已保留原入口')
        if cmd.startswith(prefix(home,key)):
            return
    new=wrap(home,key,original)
    if new!=original:
        if (target!=source and target.exists()) or source.read_text()!=original:
            raise ValueError('应用入口已变化，请刷新')
        put(target,new.encode(),stat.S_IMODE(source.stat().st_mode)&0o777)
    return key+' · 已接入'


def sync(home):
    config = home/'.config/blur-app-shell/rules.json'
    if not (home/BINARY).is_file() or not config.exists():
        return []
    rules = json.loads(config.read_text())
    if not isinstance(rules, dict):
        raise ValueError('无效磨砂规则')
    return [connect(home,key) for key,rule in rules.items()
            if SAFE.fullmatch(key) and isinstance(rule,dict) and rule.get('enabled') is True]
