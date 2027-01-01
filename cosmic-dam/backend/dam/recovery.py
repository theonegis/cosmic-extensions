"""Private user snapshots. Restrict recovery to explicit desktop customization paths."""
from collections import Counter
from contextlib import ExitStack
from datetime import datetime
import fcntl
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile

from . import health, system, input_memory
from .engine import put

HOME = Path.home()
STATE = health.STATE
STORE = STATE/'snapshots'
UNITS = '.config/systemd/user'
LIB = '.local/lib'
FLAGS = ['cosmic-stock-core','disable-cosmic-native-drag','disable-three-finger-only','disable-cosmic-icon-fix','disable-cosmic-desktop-icons',
         'disable-cosmic-panel-frost','disable-cosmic-quicklook']
OPTIONAL = {'.config/'+f for f in FLAGS}
TREES = [
    '.config/'+s for s in ('desktop-appearance-manager','cosmic-desktop-widgets','cosmic-weather',
        'blur-app-shell','fontconfig/conf.d','qq-fonts','wechat-fonts','wemeet-fonts','flatpak-fonts')
] + ['.config/cosmic/com.system76.Cosmic'+s for s in (
    'Comp','Files','Panel','Panel.Dock','Panel.Panel','AppletTime','Settings.Shortcuts','Settings.WindowRules',
    'Theme.Light','Theme.Dark','Theme.Light.Builder','Theme.Dark.Builder','Theme.Mode','Tk','Term',
    'AppList','Notifications','ThemeBundle.cosmic-light.Theme','ThemeBundle.cosmic-light.Builder')
] + [LIB+'/'+s for s in (
    'blur-app-shell','cosmic-auto-build','cosmic-colloid-icons','cosmic-shell-kit','cosmic-input-memory',
    'cosmic-local-build','cosmic-panel-frost',
    'cosmic-quickshot','cosmic-app-grid','cosmic-search-light','cosmic-show-desktop',
    'cosmic-tabler-icons','cosmic-wowtype-settings','desktop-appearance-manager',
    'desktop-repair','unite-app-icons','wps-fcitx5','wps-xwayland')]
PATTERNS = [
    str(input_memory.CONFIG), str(input_memory.DESCRIPTOR),
    '.config/cosmic/com.system76.CosmicSettings/v1/system_locales',
    '.config/cosmic-search-light/frequent-count','.local/state/blur-app-shell/settings.sha256',
    '.config/mimeapps.list','.config/cosmic-mimeapps.list',
    '.config/cosmic/local.cosmic.StatusHub/**',
    '.config/environment.d/8[56]-*.conf','.config/autostart/org.fcitx.Fcitx5.desktop',
    '.config/fcitx5/config','.config/fcitx5/profile','.config/fcitx5/conf/classicui.conf',
    '.config/fcitx5/conf/wowtype.conf','.config/input-remapper-2/config.json',
    '.config/input-remapper-2/presets/*/Caps-WowType.json',
    '.config/input-remapper-2/presets/*/DAM-SuperTab-*.json',
    '.config/wordcraft/config.toml','.local/share/flatpak/overrides/global',
    '.local/state/desktop-appearance-manager/inventory.json',
    '.local/share/dbus-1/services/org.fcitx.Fcitx5.service',
    '.local/share/dbus-1/services/org.gnome.NautilusPreviewer.service',
    '.local/bin/cosmic-*', '.local/bin/dam-window-picker',
] + ['.local/bin/'+s for s in ('blur-app-shell','magnetar-peek','unite-app-icons','wechat',
        'chatgpt','warp-terminal','wemeet-wayland','wps','et','wpp','wpspdf')]
PATTERNS += ['.local/share/applications/'+s+'.desktop' for s in (
    'local.Colloid.*','local.Tabler.*','local.cosmic.*','com.system76.Cosmic*','io.github.CosmicWeather',
    'wps-office-*','wechat','qq','chatgpt','bennu','wemeetapp','aurora-pdf','com.rokartur.rscode','dev.warp.Warp')]
PATTERNS += [UNITS+'/'+prefix+suffix for prefix in ('dam-','cosmic-','desktop-repair@','app-org.fcitx.Fcitx5@')
             for suffix in ('*.path','*.timer','*.service','*.d/*.conf')]
EXCLUDE = {'__pycache__','previous','backup','backup.old','.git','build.lock','.lock','target'}
SYSTEM = ['/etc/greetd/cosmic-greeter.toml','/etc/cosmic/com.system76.CosmicComp/v1/xkb_config',
          '/usr/local/lib/dam-greeter/start',
          '/etc/systemd/system/dam-*','/etc/fonts/conf.d/*oppo*','/etc/modprobe.d/*goodix*']
# A snapshot taken before the extension migration must not re-enable
# a patched desktop, or replace the new launcher with its old wrapper.
RETIRED_BUILDS = tuple('cosmic-local-build@'+k+'.' for k in ('comp','panel','files','bennu'))


# A disabled entry from an older snapshot is harmless. Never enable an unknown unit.
RETIRED_TASKS = ('dam-policy@picker','desktop-repair@history','cosmic-local-build@wifi')
RETIRED_TIMERS = {'dam-dwt.timer','dam-shortcuts.timer'}
RETIRED = RETIRED_TIMERS | {unit+suffix for unit in RETIRED_TASKS for suffix in ('.path','.timer')}
RETIRED_FILES = {
    *(UNITS+'/'+unit for unit in RETIRED_TIMERS),
    *map(str, input_memory.LEGACY),
    '.local/bin/cosmic-files', '.config/disable-cosmic-files-window',
    '.config/disable-cosmic-panel-ime', '.config/disable-blur-app-shell',
    LIB+'/desktop-appearance-manager/maintain-files',
    '.local/bin/bennu', '.local/share/dbus-1/services/io.github.nsjsv.Bennu.service',
    LIB+'/desktop-appearance-manager/dam/bennu.py', LIB+'/desktop-appearance-manager/dam/bennu_probe.py',
}
RETIRED_PREFIXES = (
    '.config/cosmic/io.github.marcelogomes90.cosmic-ext-applet-status-hub/v1/',
    LIB+'/cosmic-input-memory/remember.py.',
    *(UNITS+'/'+unit for unit in RETIRED_BUILDS),
    *(UNITS+'/'+unit+'.' for unit in (*RETIRED_TASKS,*RETIRED_TIMERS)),
    *(LIB+'/'+d+'/' for d in ('cosmic-panel-ime','cosmic-native-drag','cosmic-quicklook',
                             'blur-app-shell','bennu-hidden','desktop-appearance-manager/bennu',
                             'cosmic-term-overlay','cosmic-icon-fix','dam-greeter-us',
                             'colloid-wifi','cosmic-notification-style')),
)


def retired(name):
    return (name in RETIRED_FILES or name.startswith(RETIRED_PREFIXES)
            or (name.startswith(LIB+'/cosmic-auto-build/') and
                (name.endswith('.patch') or Path(name).name in
                 {'comp.json','files.json','panel.json','maintain.py','compile.sh'})))


def patterns(owned=None):
    if owned is None:
        owned = health.read(STATE/'inventory.json').get('owned',{})
    extra = ['.local/share/applications/'+key+'.desktop' for key in owned
             if re.fullmatch(r'[\w.+-]+',key)]
    return PATTERNS + extra + [root+'/**' for root in TREES] + list(OPTIONAL)


def safe(name, allowed):
    rel = Path(name)
    if (rel.is_absolute() or '..' in rel.parts or str(rel)!=name or EXCLUDE.intersection(rel.parts)
        or not any(rel.is_relative_to(p[:-3]) if p.endswith('/**')
                   else (Path('/')/rel).match('/'+p) for p in allowed)):
        raise ValueError('路径不属于桌面维护范围 '+name)
    dst = HOME/rel
    if dst.is_symlink() or dst.parent.resolve()!=dst.parent:
        raise ValueError('拒绝通过链接恢复 '+name)
    return dst


def describe(path):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return None
    if not stat.S_ISREG(info.st_mode):
        raise ValueError('不是普通文件 '+str(path))
    return dict(sha256=health.digest(path),mode=info.st_mode & 0o777,size=info.st_size)


def collect():
    allowed = patterns()
    files = dict.fromkeys(OPTIONAL)
    refs = {}
    for pattern in allowed:
        for path in HOME.glob(pattern+'/*' if pattern.endswith('/**') else pattern):
            name = str(path.relative_to(HOME))
            if (EXCLUDE.intersection(path.parts) or path.name.startswith(('before-', '.next.'))
                    or '.before-' in path.name or '.bak-' in path.name or path.name.endswith(('.lock','.pyc','.previous'))):
                continue
            if path.is_symlink():
                refs[name] = '链接，保留原状'
            elif path.is_file():
                files[name] = describe(safe(name,allowed))
    for pattern in SYSTEM:
        for path in Path('/').glob(pattern[1:]):
            if path.is_file():
                try:
                    refs[str(path)] = health.digest(path)
                except PermissionError:
                    refs[str(path)] = '需要管理员权限'
    for path in [HOME/'.local/bin/dam',HOME/'.local/bin/desktop-appearance-manager']:
        if path.is_symlink():
            refs[str(path)] = os.readlink(path)
    for directory in ('default.target.wants','timers.target.wants','graphical-session.target.wants'):
        for path in (HOME/UNITS/directory).glob('*'):
            if path.is_symlink() and path.name.startswith(('cosmic-','desktop-repair@','dam-')):
                refs[str(path)] = os.readlink(path)
    return files,refs


def group(name):
    if name.startswith(UNITS+'/'):
        return '维护单元'
    if name.startswith('.config/') or name.startswith('.local/state/'):
        return '用户配置'
    if name.startswith(LIB+'/'):
        return '程序及配方'
    return '启动入口'


EXTRA_TRIGGERS = {'dam-packages.path','dam-report.path'}


def triggers(states=None):
    names = EXTRA_TRIGGERS | {unit for task in system.TASKS if task not in system.ROOT_TASKS
                              for unit in system.triggers(task) if unit.endswith(('.path','.timer'))}
    if states is None:  # Restore must always read current settings.
        states = system.unit_states(names)
    return {name:states[name]['UnitFileState']=='enabled' for name in names & states.keys()
            if states[name].get('UnitFileState') in ('enabled','disabled')}


def set_triggers(values):
    # Persistent choices only. Never start or stop services in a running session.
    for enabled,command in [(True,'enable'),(False,'disable')]:
        names = [k for k,v in values.items() if v is enabled]
        if names:
            subprocess.run(['systemctl','--user','--no-reload',command,*names],check=True)


def inventory():
    files,refs = collect()
    tasks, user = system.query_tasks(extra_user=EXTRA_TRIGGERS)
    data = dict(files=files,reference=refs,tasks=tasks,triggers=triggers(user),packages=health.versions(),
                at=datetime.now().astimezone().isoformat(timespec='seconds'))
    try:
        data['components'] = health.core()
    except (OSError,ValueError,ImportError,KeyError,TypeError,SyntaxError,AttributeError) as exc:
        data['error'] = str(exc)
    return data


def write_inventory(data):
    folder = STATE/'reports'
    lines = ['# COSMIC 定制清单','',data['at'],'','## 用户文件','']
    counts = Counter(group(k) for k,v in data['files'].items() if v)
    lines += [f'- {k}　{v} 项' for k,v in counts.items()]
    lines += ['','## 任务与恢复入口','']
    for key,status in data['tasks'].items():
        title,unit,detail = system.TASKS[key]
        lines.append(f'- {title} · {status} · `{unit}`　{detail}')
    lines.extend(['','## 系统程序',''])
    for row in data.get('components',{}).values():
        lines.append(f"- /usr/bin/{row['target']}　{row['binary']}")
    if data.get('error'):
        lines.append(data['error'])
    lines.extend(['','## 仅记录，不写入系统或符号链接',''])
    for name in sorted(data['reference']):
        lines.append(f'- `{name}`')
    lines += ['','## 逐文件清单','','完整 SHA-256、权限和字节数见同目录 inventory.json。','']
    for name,meta in sorted(data['files'].items()):
        lines.append(f"- `{name}`　"+(str(meta['size'])+' B' if meta else '开关未创建'))
    lines.extend(['','## 恢复','', '使用 `dam snapshots` 找到恢复点，先运行 `dam restore 编号` 预览，再加 `--apply` 执行。'])
    put(folder/'inventory.json',health.encode(data))
    put(folder/'inventory.md',('\n'.join(lines)+'\n').encode())
    return folder/'inventory.md'


def blob(meta):
    sha = meta['sha256']
    if not re.fullmatch('[0-9a-f]{64}',sha):
        raise ValueError('无效的文件摘要')
    return STORE/'objects'/sha


def copy_checked(src,dst,meta,mode):
    dst.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=dst.parent,delete=False) as f:
        tmp = Path(f.name)
        try:
            with src.open('rb') as source:
                shutil.copyfileobj(source,f,1024*1024)
            f.flush()
            os.fsync(f.fileno())
            f.close()
            if health.digest(tmp)!=meta['sha256']:
                raise ValueError('文件已变化或校验失败 '+str(src))
            tmp.chmod(mode & 0o777)
            tmp.replace(dst)
        finally:
            tmp.unlink(missing_ok=True)


def save(data, reason):
    for folder in (STORE,STORE/'objects'):
        if folder.is_symlink() or folder.parent.resolve()!=folder.parent:
            raise ValueError('拒绝链接快照目录')
        folder.mkdir(mode=0o700,parents=True,exist_ok=True)
        folder.chmod(0o700)
    allowed = patterns(data.get('managed'))
    for name,meta in data['files'].items():
        if meta:
            path = safe(name,allowed)
            target = blob(meta)
            if target.is_symlink():
                raise ValueError('拒绝链接对象')
            if not target.exists():
                copy_checked(path,target,meta,0o600)
            elif health.digest(target)!=meta['sha256']:
                raise ValueError('快照对象损坏 '+name)
    # Reuse only a matching user recovery point. Undo records remain independent.
    if reason == '用户快照':
        for path in sorted(STORE.glob('????????-??????-??????.json'), reverse=True):
            if path.is_symlink() or not re.fullmatch(r'\d{8}-\d{6}-\d{6}', path.stem):
                continue
            previous = health.read(path)
            if previous.get('reason') == reason:
                if all(previous.get(k) == data.get(k)
                       for k in ('files','managed','triggers','packages','reference')):
                    return path.stem
                break
    key = datetime.now().strftime('%Y%m%d-%H%M%S-%f')
    data = dict(data,reason=reason)
    put(STORE/(key+'.json'),health.encode(data))
    return key


def list_snapshots():
    for path in sorted(STORE.glob('*.json'),reverse=True):
        data = health.read(path)
        print(path.stem,data.get('reason'),len(data.get('files',{})),'项')


def write_files(changes, allowed, expected=None, written=None):
    for name in sorted(changes):
        path = safe(name,allowed)
        if expected is not None and describe(path)!=expected[name]:
            raise ValueError('预览期间文件已变化 '+name)
        meta = changes[name]
        if meta is None:
            path.unlink(missing_ok=True)
        else:
            copy_checked(blob(meta),path,meta,meta['mode'])
        if written is not None:
            written.append(name)


def restore(key, apply=False, config_only=False, with_triggers=False):
    if not re.fullmatch(r'\d{8}-\d{6}-\d{6}',key):
        raise ValueError('无效的恢复点编号')
    data = health.read(STORE/(key+'.json'))
    if (not data.get('files') and not data.get('triggers')) or not data.get('packages'):
        raise ValueError('快照缺失或损坏')
    # Old build trees may also contain modified binaries under otherwise valid names.
    if not config_only and any(
        meta and name.startswith(LIB+'/') and name.endswith(('.patch','/libinput.so.10','/libclassicui.so'))
        for name,meta in data['files'].items()
    ):
        raise ValueError('快照包含旧补丁或已替换的库，请使用 --config-only 仅恢复配置')
    # A lost home or a deleted user launcher may also have lost the live
    # ownership database. Validate its saved copy before deriving exact names.
    managed = set(data.get('managed',()))
    inventory_meta = data['files'].get('.local/state/desktop-appearance-manager/inventory.json')
    if inventory_meta and not config_only:
        source = blob(inventory_meta)
        if source.is_symlink() or health.digest(source)!=inventory_meta['sha256']:
            raise ValueError('托管清单校验失败')
        managed.update(health.read(source).get('owned',{}))
    managed.update(health.read(STATE/'inventory.json').get('owned',{}))
    allowed = patterns(managed)
    changed = {}
    before = {}
    checked = set()
    skip = {name for name in data['files'] if retired(name)}
    if skip:
        skip.update(('.local/bin/cosmic-comp','.local/bin/cosmic-panel'))
    for name,meta in data['files'].items():
        if name in skip or (config_only and group(name)!='用户配置'):
            continue
        dst = safe(name,allowed)
        if meta is not None:
            if (not isinstance(meta,dict) or not isinstance(meta.get('mode'),int)
                    or not isinstance(meta.get('sha256'),str)):
                raise ValueError('无效的快照条目 '+name)
            src = blob(meta)
            if src.is_symlink() or (src not in checked and health.digest(src)!=meta['sha256']):
                raise ValueError('快照校验失败 '+name)
            checked.add(src)
        elif name not in OPTIONAL and data['reason']!='恢复前':
            raise ValueError('不允许移除普通文件')
        current = describe(dst)
        if current!=meta:
            changed[name] = meta
            before[name] = current
    for name,meta in sorted(changed.items()):
        print('还原' if meta else '恢复为未创建', name)
    print('校验通过，差异',len(changed),'项')
    switches = {}
    if with_triggers:
        current = triggers()
        requested = data.get('triggers',{})
        requested = {k:v for k,v in requested.items() if not k.startswith(RETIRED_BUILDS)}
        if not data.get('triggers') or any(type(v) is not bool or (k not in current and (v or k not in RETIRED))
                                for k,v in requested.items()):
            raise ValueError('维护开关无法完整核对，未进行恢复')
        switches = {k:v for k,v in requested.items() if k in current and current[k]!=v}
        for k,v in switches.items():
            print('下次登录启用' if v else '下次登录停用',k)
    if not changed and not switches:
        return
    versions = health.versions() if apply or not config_only else None
    if not config_only and data['packages']!=versions:
        raise ValueError('软件包已变化，请使用 --config-only，二进制应按当前版本重新构建')
    if not apply:
        print('仅预览，使用 --apply 执行')
        return
    prior = {k:not v for k,v in switches.items()}
    undo = save(dict(files=before,triggers=prior,packages=versions,managed=sorted(managed)),'恢复前')
    print('撤销本次恢复可使用',undo,flush=True)
    units = bool(switches) or any(n.startswith(UNITS+'/') for n in changed)
    switching = False
    written = []
    try:
        write_files(changed,allowed,before,written)
        if switches:
            switching = True
            set_triggers(switches)
        if units:
            subprocess.run(['systemctl','--user','daemon-reload'],check=True)
    except Exception:
        # Only undo writes we completed. Keep concurrent edits to other files.
        write_files({name:before[name] for name in written},allowed)
        if switching:
            set_triggers(prior)
        if units:
            subprocess.run(['systemctl','--user','daemon-reload'],check=False)
        raise


def run(action,args):
    with health.locked('snapshot.lock'), ExitStack() as locks:
        if action=='snapshots':
            return list_snapshots()
        for lock in [Path('/usr/local/lib/desktop-appearance-manager/build.lock'),
                     health.AUTO/'build.lock',STATE/'lock']:
            if lock.is_file():
                fd = locks.enter_context(lock.open('rb'))
                fcntl.flock(fd,fcntl.LOCK_EX)
        if action=='restore':
            return restore(args.id,args.apply,args.config_only,args.triggers)
        data = inventory()
        print(write_inventory(data))
        if action=='snapshot':
            print('恢复点',save(data,'用户快照'))
