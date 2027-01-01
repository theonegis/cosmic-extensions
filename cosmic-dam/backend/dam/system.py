"""Control the existing user units rather than starting duplicate daemons."""
from pathlib import Path
import os
import re
import subprocess
import tarfile
import time

from . import touchpad, shortcuts, caps, keyboards, audit, policy

ROOT_TASKS = ('goodixtp','greeter')
RESIDENT = ('grid','light','switcher','window','memory','cards','monitor','power-mode')
TASKS = {
    'cards': ('桌面小组件服务', 'cosmic-desktop-widgets', '登录后显示所选卡片，停用时保留布局和选择'),
    'monitor': ('隐私监测服务', 'cosmic-privacy', '监测媒体和门户活动。停止后无法提示录音、摄像头及共享'),
    'power-mode': ('动态电源模式', 'cosmic-dynamic-power', '连接电源并持续高负载时临时切换性能模式'),
    'performance': ('后台效率与性能巡检','dam-performance','编译排队、维护错峰和键盘热插拔。同步目录、ACPI、启动、图形与电源只读检查'),
    **{k:(v[0],'dam-policy@'+k,v[1]) for k,v in policy.USER.items()},
    'greeter': ('登录外观与头像','dam-greeter','系统级 · 登录主题、账户头像、共享字体和光标资源'),

    **{k:(v[0],'dam-audit@'+k,'只读 · '+v[1]) for k,v in policy.P2.items()},
    'grid': ('应用网格','cosmic-app-grid','Super+Space 打开网格，停用常驻后仍可按快捷键唤起'),
    'light': ('Search Light','cosmic-search-light','Alt+Space 打开搜索，停用常驻后仍可按快捷键唤起'),
    'switcher': ('应用与窗口预览','cosmic-switcher','Alt+Tab 等比预览所有工作区的窗口，Super+Tab 按应用图标切换'),
    'window': ('窗口操作','dam-window','全屏独占工作区，四指下滑最小化焦点窗口，支持当前工作区内循环切换'),
    'keyboards': ('外接键盘映射', 'dam-keyboards', 'USB 和蓝牙键盘的 Caps 长短按、Alt+Tab 循环窗口和 Super+Tab 切换应用'),
    'caps': ('Caps 输入法切换', 'dam-caps', '内置键盘短按切换输入法，长按 300 毫秒切换大小写，保护窗口切换组合键'),
    'shortcuts': ('系统快捷键', 'dam-shortcuts', '配置变化时恢复清单中的按键，无周期轮询'),
    'dwt': ('打字防误触', 'dam-dwt', '配置变化时开启防误触，无周期轮询'),
    'goodixtp': ('触控板固件探测', 'dam-goodixtp', '系统级 · 防止固件探测引发短暂失灵，操作需管理员认证'),
    'scan': ('应用发现与适配', 'dam-scan', '检查新应用与 Flatpak，补全 Colloid-Tabler 受管图标，保护手动修改'),
    'icons': ('Colloid 父主题图标', 'cosmic-colloid-icons', '面板、Dock 和通知区图标'),
    'wowtype': ('WowType 输入法', 'cosmic-wowtype-settings', '候选窗主题与 7 个候选词'),

    'privacy': ('顶栏隐私指示器', 'cosmic-local-build@privacy', '面板、媒体和桌面门户升级后重建独立隐私组件'),
    'fcitx-wps': ('WPS 输入法候选窗', 'cosmic-local-build@fcitx-wps', '按 Fcitx 版本校验和重建 WPS 独立候选窗插件'),
    'wps-ui': ('WPS 选项与光标', 'cosmic-local-build@wps-ui', 'WPS 升级后验证并按需重建主题与光标，保留各自开关'),
    'clients': ('桌面组件依赖检查', 'cosmic-local-build@clients', '刷新状态中心托盘图标，检查面板弹窗磨砂、顶栏网络、电池、通知横幅与通知中心、状态中心、网格、搜索、切换器、工作区预览和桌面图标。缺库时尝试修复，下次启动生效'),
    'wechat': ('微信数字与表情', 'desktop-repair@wechat', '修复 ASCII 数字，保留 Emoji 和键帽符号'),
    'drag': ('触控板手势', 'cosmic-local-build@drag', '三指拖动与抬手续拖，四指横滑换工作区、上滑总览、下滑最小化'),
    'memory': ('输入法状态记忆', 'cosmicmemory', 'Fcitx 5 插件，新应用默认英文，切回时恢复上次输入法，同一应用的窗口共享状态'),
}


def output(*args):
    try:
        p = subprocess.run(args, capture_output=True, text=True, timeout=10)
        return p.stdout.strip() if p.returncode == 0 else ''
    except (OSError, subprocess.TimeoutExpired):
        return ''


def triggers(k):
    if k == 'memory':
        return []
    base = TASKS[k][1]
    if k in ('shortcuts','dwt'):
        return [base+'.path']
    return [base+'.service'] if k in RESIDENT else [base+'.timer',base+'.path']


def unit_states(names, scope='--user'):
    if not names:
        return {}
    props = 'Id,ActiveState,LoadState,Result,UnitFileState'
    rows = output('systemctl',scope,'show','-p',props,*sorted(names))
    states = {}
    for section in rows.split('\n\n'):
        fields = dict(line.split('=',1) for line in section.splitlines() if '=' in line)
        if fields.get('Id') in names:
            states[fields['Id']] = fields
    return states


def status(faults=None,keys=None):
    return query_tasks(faults,keys)[0]


def query_tasks(faults=None,keys=None,*,extra_user=()):
    """Return task labels and the same user-unit snapshot for inventory."""
    tasks=TASKS if keys is None else {k:v for k,v in TASKS.items() if k in keys}
    users, roots = set(extra_user), set()
    for key,(_,base,_) in tasks.items():
        if key != 'memory':
            units = roots if key in ROOT_TASKS else users
            units.update(triggers(key))
            units.add(base+'.service')
    user = unit_states(users)
    root = unit_states(roots,'--system')
    result = {}
    for key,(_,base,_) in tasks.items():
        if key == 'memory':
            from . import input_memory
            result[key] = input_memory.status(Path.home())
            continue
        states = root if key in ROOT_TASKS else user
        service = states.get(base+'.service',{})
        if not states:
            value = '无法连接'
        elif service.get('LoadState')!='loaded':
            value = '未安装'
        elif service.get('ActiveState')=='activating':
            value = '运行中'
        elif service.get('Result') not in ('success',None,''):
            value = '失败'
        else:
            flags = [states.get(x,{}).get('ActiveState')=='active' for x in triggers(key)]
            if key=='goodixtp':
                flags.append(service.get('UnitFileState')=='enabled')
            value = '已启用' if all(flags) else ('部分启用' if any(flags) else '已暂停')
        if key in policy.P2 and value=='已启用':
            issues = audit.inspect(key) if faults is None else faults[key]
            if issues:
                value='异常待确认'
        result[key] = value
    return result, user


def scan(manager):
    """Manual scans wait for the same post-processing as automatic discovery."""
    unit = TASKS['scan'][1]+'.service'
    path = manager.home/'.config/systemd/user'/unit
    # A standalone CLI or disposable HOME must never start another user's unit.
    if not path.is_file() or 'COSMIC' not in os.environ.get('XDG_CURRENT_DESKTOP','').upper().split(':'):
        return manager.scan()
    info = output('systemctl','--user','show',unit,'-p','LoadState,FragmentPath')
    fields = dict(line.split('=',1) for line in info.splitlines() if '=' in line)
    state = fields.get('LoadState')
    if state in (None, 'not-found'):
        return manager.scan()
    if state != 'loaded' or fields.get('FragmentPath') != str(path):
        raise ValueError(f'{unit} 状态或安装位置异常，请检查服务配置')
    # Never hold the inventory lock while the service runs "dam watch".
    manager.reload()
    before = manager.data
    result = subprocess.run(['systemctl','--user','start',unit], capture_output=True,text=True,timeout=120)
    if result.returncode:
        raise ValueError('扫描服务未完成，请查看 dam logs scan。'+result.stderr.strip())
    manager.reload()
    added = set(manager.data['known']).difference(before['known']) if before['initialized'] else set()
    return manager.scan_summary(len(added))


def control(action,k):
    if k == 'memory':
        from . import input_memory
        return input_memory.control(Path.home(), action)
    scope = '--system' if k in ROOT_TASKS else '--user'
    if action=='logs':
        from .performance import BATCH
        logs = ['-u',TASKS[k][1]+'.service']
        for group,keys in BATCH.items():
            if k in keys:
                logs.extend(['-u',f'dam-events@{group}.service','-u',f'dam-batch@{group}.service'])
        return output('journalctl',scope,*logs,'-n','45','--no-pager','-o','cat') or '暂无日志'
    if action=='run':
        args = ['start','--no-block',TASKS[k][1]+'.service']
    else:
        args = ['enable' if action=='enable' else 'disable','--now',*triggers(k)]
        if k=='goodixtp':
            args.append('dam-goodixtp.service')
    command = ['systemctl',scope,*args]
    if k in ROOT_TASKS:
        command = ['/usr/bin/pkexec','--disable-internal-agent','/usr/bin/systemctl',scope,*args]
    p = subprocess.run(command,capture_output=True,text=True,timeout=100)
    if p.returncode:
        raise ValueError(p.stderr.strip() or 'systemd 操作失败')
    return '已提交任务，可查看日志' if action=='run' else '自动维护状态已更新'


def check(m):
    cfg=m.home/'.config/cosmic'
    mode='Dark' if (cfg/'com.system76.CosmicTheme.Mode/v1/is_dark').is_file() and (cfg/'com.system76.CosmicTheme.Mode/v1/is_dark').read_text().strip()=='true' else 'Light'
    theme=cfg/f'com.system76.CosmicTheme.{mode}/v2'
    def field(key):
        p=theme/key
        return p.read_text().strip() if p.is_file() else ''
    def match(q):
        return output('fc-match','-f','%{family}',q).split(',')[0]
    a=m.a
    flat=m.home/'.local/share/flatpak/overrides/global'
    ok=flat.is_file() and 'FONTCONFIG_FILE='+str(m.home/'.config/flatpak-fonts/flatpak.conf') in flat.read_text() and (m.home/'.config/flatpak-fonts/flatpak.conf').is_file()
    radius=re.search(r'radius_s:\s*\(([\d.]+)',field('corner_radii'))
    health = [(policy.P2[k][0], '异常待确认' if audit.inspect(k) else '正常','正常') for k in policy.P2]
    pref=cfg/'com.system76.CosmicSettings/v1/system_locales'
    locales=pref.read_text() if pref.is_file() else ''
    zh=0 <= locales.find('zh_CN') < locales.find('en_US')
    health.append(('桌面语言偏好','中文' if zh else '待检查','中文'))
    return [
        ('英文界面',match('sans-serif'),a['latin']),
        ('中文界面',match('sans-serif:charset=4e2d'),a['han']),
        ('等宽字体',match('monospace'),a['mono']),
        ('COSMIC 图标',field('icon_theme').strip('"'),a['icons']),
        ('光标主题',field('cursor_theme').removeprefix('Some(').rstrip(')').strip('"'),a['cursor']),
        ('光标尺寸',os.environ.get('XCURSOR_SIZE','—'),str(a['cursor_size'])),
        ('卡片圆角',f'{float(radius[1]):g} px' if radius else '—','12 px'),
        ('Flatpak 字体','已接入' if ok else '待检查','已接入')] + touchpad.checks(m.home) + [shortcuts.check(m.home), caps.check(m.home), keyboards.check(m.home)] + health


def backup(m):
    folder=m.state/'backups'
    folder.mkdir(parents=True,exist_ok=True,mode=0o700)
    dest=folder/time.strftime('appearance-%Y%m%d-%H%M%S.tar.gz')
    files=[m.cfg, m.db, m.home/'.config/cosmic'/touchpad.ENTRY,
           m.home/'.config/blur-app-shell/rules.json', m.home/'.config/cosmic-search-light/frequent-count']
    from .native_blur import CONTROL_APPS, control_path
    files += [control_path(m.home,key) for key in CONTROL_APPS]
    # Only original launchers referenced by DAM are needed for uninstall.
    files += sorted({m.state/item['backup'] for item in m.data['owned'].values()
                     if re.fullmatch(r'backup/[a-f0-9]{64}\.desktop',item.get('backup') or '')})
    from . import input_memory
    files += [m.home/input_memory.CONFIG, m.home/input_memory.DESCRIPTOR]
    files += [m.home/'.config/cosmic/com.system76.CosmicSettings/v1/system_locales',
              m.home/'.config/fcitx5/profile',m.home/'.config/autostart/org.fcitx.Fcitx5.desktop',
              m.home/'.config/environment.d/85-wowtype.conf',m.home/'.local/share/flatpak/overrides/global']
    files += [m.home / rel for rel in (caps.CONFIG, caps.PRESET, caps.FCITX)]
    files += list((m.home/keyboards.PRESETS).glob('*/DAM-SuperTab-*.json'))
    files += [m.home/'.config/cosmic'/shortcuts.ENTRY, m.home/'.local/lib/cosmic-quickshot']
    files += [m.target(k) for k in m.data['owned']]
    files += [m.home/'.config'/k for k in ('qq-fonts','wechat-fonts','wemeet-fonts','flatpak-fonts','fontconfig/conf.d','environment.d/86-bibata.conf','fcitx5/conf/classicui.conf','fcitx5/conf/wowtype.conf')]
    files += [m.apps/(k+'.desktop') for k in ('wechat','qq','wemeetapp','aurora-pdf','chatgpt','com.rokartur.rscode','dev.warp.Warp')]
    for d in ('cosmic-shell-kit','cosmic-colloid-icons','cosmic-wowtype-settings','cosmic-local-build','cosmic-tabler-icons','cosmic-auto-build','cosmic-panel-frost','cosmic-input-memory','desktop-repair'):
        files.append(m.home/'.local/lib'/d)
    files += list((m.home/'.local/bin').glob('cosmic-*'))
    files += [m.home/'.local/bin'/x for x in ('chatgpt','warp-terminal','wemeet-wayland')]
    for pat in ('cosmic-*','desktop-repair@*','dam-events@*','dam-batch@*','dam-report.*','dam-packages.*','dam-scan.*','dam-dwt.*','dam-shortcuts.*','dam-caps.*','dam-keyboards.*','dam-policy@*','dam-audit@*','dam-window.service'):
        files += list((m.home/'.config/systemd/user').glob(pat))
    def allow(member):
        if set(Path(member.name).parts)&{'releases','backup.old','__pycache__','previous','fontTools'}:
            return None
        if member.size>16000000 or not (member.isfile() or member.isdir()):
            return None
        return member
    with dest.open('xb') as f:
        os.fchmod(f.fileno(),0o600)
        with tarfile.open(fileobj=f,mode='w:gz') as tar:
            for p in files:
                if p.exists() and not p.is_symlink():
                    tar.add(p,arcname=str(p.relative_to(m.home)),filter=allow)
    return str(dest)
