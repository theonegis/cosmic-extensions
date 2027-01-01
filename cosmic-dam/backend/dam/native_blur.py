"""Connect enabled Wayland desktop entries to the per-application relay."""
import json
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


def sync(home):
    config = home/'.config/blur-app-shell/rules.json'
    if not (home/BINARY).is_file() or not config.exists():
        return []
    rules = json.loads(config.read_text())
    if not isinstance(rules, dict):
        raise ValueError('无效磨砂规则')
    apps = home/'.local/share/applications'
    report = []
    for key, rule in rules.items():
        if not SAFE.fullmatch(key) or not isinstance(rule, dict) or rule.get('enabled') is not True:
            continue
        target = apps/(key+'.desktop')
        source = target if target.exists() else SYSTEM/target.name
        if key.startswith('wps-office') or target.is_symlink() or not source.is_file():
            report.append(key+' · 跳过 XWayland 或未找到本地入口')
            continue
        original = source.read_text()
        entry = parse(original)
        cmd = entry.get('Exec','')
        if (any(entry.get(field,'').lower()=='true' for field in
                ('Hidden','DBusActivatable','Terminal','X-CosmicApplet')) or
                not cmd or 'X-Flatpak' in entry or 'flatpak run' in cmd or
                'QT_QPA_PLATFORM=xcb' in cmd or 'GDK_BACKEND=x11' in cmd):
            report.append(key+' · 保留原启动方式')
            continue
        new = wrap(home,key,original)
        if new != original:
            if (target != source and target.exists()) or source.read_text()!=original:
                raise ValueError('应用入口已变化，请刷新')
            put(target,new.encode(),stat.S_IMODE(source.stat().st_mode)&0o777)
        report.append(key+' · 已接入')
    return report
