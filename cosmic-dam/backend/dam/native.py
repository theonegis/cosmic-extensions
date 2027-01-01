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

    def features(data):
        names = dict(digits='数字', body='正文', font='富文本', han='中文', popup='弹窗',
                     button='按钮', cards='卡片')
        kinds = dict(upstream='上游', tested='原生验证通过', apply='补丁')
        if not isinstance(data,dict) or not data:
            return pending
        return '，'.join(names[k]+'·'+kinds.get(str(data[k]),pending) for k in names if k in data) or pending

    rows = {}
    for task,label,target in [('wechat','微信 Emoji 字体',home/'.config/wechat-fonts/fonts.conf'),
                              ('notifications','通知弹窗',home/'.local/bin/cosmic-notifications')]:
        data = read(root/(task+'.json'))
        if not data:
            continue
        rows[label] = pending
        try:
            packages = [line.split()[1].split('=')[0] for line in data['packages'].splitlines()]
            if not packages or any(not re.fullmatch('[a-z0-9][a-z0-9+.:\\-]+',p) for p in packages):
                continue
            actual = sp.check_output(['/usr/bin/dpkg-query','-W',
                '-f=${db:Status-Status} ${binary:Package}=${Version}\\n', *packages],text=True,timeout=5)
            if actual.strip()==data['packages'] and digest(target)==data.get('sha256'):
                rows[label] = features(data.get('features'))
        except (OSError,IndexError,KeyError,AttributeError,sp.SubprocessError):
            pass
    tabler = lib/'cosmic-tabler-icons'
    if tabler.is_dir():
        data = read(tabler/'ready.json')
        rows['通知历史'] = pending
        try:
            version = sp.check_output(['/usr/bin/dpkg-query','-W','-f=${Version} ${source:Version}',
                                       'cosmic-applets'],text=True,timeout=5).split()
            s = (tabler/'cosmic-applets').stat()
            if data.get('package')==version and data.get('stamp')==[s.st_dev,s.st_ino,s.st_size,s.st_mtime_ns,s.st_ctime_ns]:
                rows['通知历史'] = features(data.get('history'))+'，保留顶栏图标'
        except (OSError,sp.SubprocessError):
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
        ('工作区总览','overview','cosmic-workspaces',home/'.local/bin/cosmic-switcher',('disable-cosmic-icon-fix',)),
        ('桌面图标','desktop','cosmic-files-applet',lib/'cosmic-shell-kit/cosmic-overlays',
         ('disable-cosmic-quicklook','disable-cosmic-desktop-icons')),
    ):
        if (lib/'cosmic-shell-kit'/marker).is_file():
            disabled=any((home/'.config'/f).exists() for f in ('cosmic-stock-core',*flags))
            ready=binary.is_file() and (home/'.local/bin'/entry).is_file()
            rows[label]='使用系统版本' if disabled else ('独立客户端已安装' if ready else pending)
    resolve = lib/'cosmic-local-build/resolve'
    if resolve.is_file():
        rows['触控板手势'] = pending
        try:
            result = sp.check_output([resolve,'drag'],stderr=sp.DEVNULL,timeout=5,text=True).strip()
            if result:
                stock = Path('/usr/lib/x86_64-linux-gnu/libinput.so.10')
                use_stock = digest(Path(result)/'libinput.so.10')==digest(stock)
                rows['触控板手势'] = ('使用原版 libinput' if use_stock else '使用本地 libinput 手势补丁')+'，保留手势配置'
        except (OSError,sp.SubprocessError):
            pass
    return rows
