"""Evidence for optional compatibility fixes. No version allowlist."""
import hashlib
import json
from pathlib import Path
import re
import subprocess as sp


SEQUENCES = [str(d)+'\ufe0f\u20e3' for d in range(10)] + ['🎉','👍🏽','😀']


def digit_free(plain, emoji):
    """Require missing standalone digits AND a single glyph per emoji."""
    rows = emoji.splitlines()
    return (plain.split() == ['0123456789:'] + ['0']*10 and len(rows) == len(SEQUENCES)
            and all(re.fullmatch(re.escape(s)+r': [1-9][0-9]*', row)
                    for s,row in zip(SEQUENCES,rows)))


def summary(home):
    """Read deployment evidence only. Never run GUI probes from a status command."""
    root = home/'.local/state/desktop-appearance-manager/native'
    lib = home/'.local/lib'
    pending = '待核验'
    def read(path):
        try:
            obj = json.loads(path.read_bytes())
            if isinstance(obj,dict):
                return obj
        except (OSError,ValueError):
            pass
        return {}

    def digest(file):
        with file.open('rb') as data:
            return hashlib.file_digest(data,'sha256').hexdigest()

    rows = {}
    data = read(root/'wechat.json')
    if data:
        label = '微信 Emoji 字体'
        target = home/'.config/wechat-fonts/fonts.conf'
        rows[label] = pending
        try:
            packages = [line.split()[1].split('=')[0] for line in data['packages'].splitlines()]
            if not packages or any(not re.fullmatch('[a-z0-9][a-z0-9+.:\\-]+',p) for p in packages):
                raise ValueError('invalid package list')
            actual = sp.check_output(['/usr/bin/dpkg-query','-W',
                '-f=${db:Status-Status} ${binary:Package}=${Version}\\n', *packages],text=True,timeout=5)
            if actual.strip()==data['packages'] and digest(target)==data.get('sha256'):
                status = data.get('features', {}).get('digits')
                rows[label] = {'upstream':'数字·上游', 'tested':'数字·原生验证通过',
                               'apply':'数字·字体适配'}.get(str(status), pending)
        except (OSError,ValueError,IndexError,KeyError,AttributeError,sp.SubprocessError):
            pass
    wps = lib/'wps-xwayland/maintenance/maintain.py'
    if wps.is_file():
        label = 'WPS 选项与光标'
        rows[label] = pending
        try:
            if sp.run(['/usr/bin/python3','-B',wps,'--valid'], capture_output=True, timeout=5).returncode == 0:
                rows[label] = '版本与安装文件已核验，加载受各自开关控制'
        except (OSError, sp.SubprocessError):
            pass
    for label, marker, entry, binary, flags in (
        ('顶栏网络、电池和通知中心','enabled','cosmic-shell-kit',lib/'cosmic-tabler-icons/launch',
         ('disable-cosmic-shell-kit',)),
        ('通知横幅','banners','cosmic-notifications',home/'.local/bin/cosmic-shell-kit',
         ('disable-cosmic-shell-kit','disable-cosmic-banners')),
        ('工作区总览','overview','cosmic-workspaces',home/'.local/bin/cosmic-switcher',('disable-cosmic-icon-fix',)),
        ('桌面图标','desktop','cosmic-files-applet',lib/'cosmic-shell-kit/cosmic-overlays',
         ('disable-cosmic-quicklook','disable-cosmic-desktop-icons')),
    ):
        if (lib/'cosmic-shell-kit'/marker).is_file():
            disabled=any((home/'.config'/f).exists() for f in ('cosmic-stock-core',*flags))
            ready=binary.is_file() and (home/'.local/bin'/entry).is_file()
            rows[label]='使用系统版本' if disabled else ('独立客户端已安装' if ready else pending)
    stamp = lib/'cosmic-panel-frost/launcher'
    if stamp.is_file():
        entry = home/'.local/bin/cosmic-panel'
        disabled = any((home/'.config'/f).exists() for f in ('cosmic-stock-core','disable-cosmic-panel-frost'))
        ready = (entry.is_file() and digest(entry)==stamp.read_text().strip()
                 and (home/'.local/bin/cosmic-panel-frost').is_file() and Path('/usr/bin/cosmic-panel').is_file())
        rows['面板弹窗磨砂'] = '停用扩展' if disabled else ('原版面板与独立扩展已安装' if ready else pending)
    resolve = lib/'cosmic-local-build/resolve'
    if resolve.is_file():
        rows['触控板手势'] = pending
        try:
            result = sp.check_output([resolve,'drag'],stderr=sp.DEVNULL,timeout=5,text=True).strip()
            if result:
                path = Path(result)
                if (path/'drag.so').is_file() and not (path/'libinput.so.10').exists():
                    rows['触控板手势'] = '原版 libinput 三指拖动，独立四指手势模块已安装'
        except (OSError,sp.SubprocessError):
            pass
    return rows
