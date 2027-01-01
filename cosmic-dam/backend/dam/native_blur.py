"""Connect enabled Wayland desktop entries to the per-application relay."""
import json
import os
import shlex
import re
import stat
from pathlib import Path
from .engine import SAFE, parse, put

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


CONTROL_APPS = {'chatgpt'}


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
        return {b'2\n':'2',b'3\n':'3'}.get(path.read_bytes(),'unknown')
    return 'unknown'


def set_controls(home,key,layout):
    path=control_path(home,key)
    if layout not in ('off','2','3') or controls(home,key)=='unknown':
        raise ValueError('窗口装饰配置无效，已保留原文件')
    if layout=='off':
        path.unlink(missing_ok=True)
        return
    if not (home/BINARY).is_file() or not os.access(home/BINARY,os.X_OK):
        raise ValueError('请先安装新版 Wayland 窗口扩展 cosmic-native-blur')
    connect(home,key,for_controls=True)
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
        args=shlex.split(cmd.removeprefix(prefix(home,key)))
        if (not args or args[0] not in (key,'/usr/bin/'+key,str(home/'.local/bin'/key))
                or any(a.startswith('--ozone-platform=') and a!='--ozone-platform=wayland' for a in args)
                or not target.parent.resolve().is_relative_to(home.resolve())):
            raise ValueError('请先检查自定义启动命令，或应用 ChatGPT 专项配置')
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
