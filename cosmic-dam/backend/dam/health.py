"""Local system and extension compatibility reports."""
from contextlib import contextmanager
from datetime import datetime
import fcntl
import hashlib
import json
import os
from pathlib import Path

from . import packages, system
from .engine import put

HOME = Path.home()
STATE = HOME/'.local/state/desktop-appearance-manager'
AUTO = HOME/'.local/lib/cosmic-auto-build'
EXTRA = packages.EXTRA


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def read(path):
    try:
        data = json.loads(path.read_bytes())
        return data if isinstance(data, dict) else {}
    except (ValueError, OSError):
        return {}


def encode(data):
    return json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True).encode()


@contextmanager
def locked(name):
    STATE.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (STATE/name).open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def versions():
    current = packages.snapshot()
    keys = set(EXTRA).union(*packages.INPUTS.values())
    return {key:current.get(key,'未安装') for key in sorted(keys)}


def core():
    programs = {}
    for name in ('cosmic-comp', 'cosmic-panel', 'cosmic-files'):
        binary = Path('/usr/bin')/name
        if binary.is_file():
            programs[name[7:]] = dict(target=name, binary=digest(binary), valid=os.access(binary,os.X_OK))
    return programs


def visual_state(components):
    test = read(STATE/'visual/latest.json')
    if not test:
        return '尚未测试'
    if not test.get('ok'):
        return '上次未通过，请查看 '+test.get('run','')
    binaries = test.get('binaries',{})
    for key in ('comp',):
        row = components.get(key,{})
        if not row.get('binary') or row['binary']!=binaries.get(row['target']):
            return '程序有变动，需重新测试'
    for key,path in [('desktop-icons','.local/lib/cosmic-shell-kit/cosmic-overlays'),
                     ('cosmic-overlays','.local/lib/cosmic-search-light/cosmic-overlays'),
                     ('cosmic-switcher','.local/bin/cosmic-switcher')]:
        if not (HOME/path).is_file() or binaries.get(key)!=digest(HOME/path):
            return '浮层组件变动，需重新测试'
    return ('已建立基准' if test['baseline'] else '对照通过')+f" · {test['images']} 张 · {test['run']}"


def markdown(data):
    lines = ['# COSMIC 升级兼容性报告', '', data['time'], '',
             '视觉回归  '+data['visual'],'', '## 软件包变化','']
    for name, pair in data['changes'].items():
        lines.append(f"- {name}　{pair[0]} → {pair[1]}")
    if not data['changes']:
        lines.append('首次记录版本基线' if data['first'] else '与上次检查相比没有变化')
    if data.get('last_change') and not data['changes']:
        lines += ['', '最近一次变更　'+data['last_change']['time']]
        for key, pair in data['last_change']['changes'].items():
            lines.append(f"- {key}　{pair[0]} → {pair[1]}")
    lines += ['', '## 下次启动', '']
    if data.get('error'):
        lines.append(data['error'])
    for row in data['components'].values():
        lines.append(f"- /usr/bin/{row['target']}　{'可执行' if row['valid'] else '不可执行'}")
    if data.get('native_checks'):
        lines += ['## 其他原生功能检查','']
        lines.extend(f'- {name}　{result}' for name,result in data['native_checks'].items())
        lines.append('')
    lines += ['## 维护与恢复','', '运行 `dam inventory` 查看文件清单，`dam snapshots` 查看恢复点。出现未就绪时先查看 `dam logs clients`。','','## 维护任务','']
    for k,v in data['tasks'].items():
        lines.append(f"- {system.TASKS[k][0]}（{k}）　{v}")
    lines.extend(['','## 当前软件包',''])
    for k,v in data['packages'].items():
        lines.append(f"- {k}　{v.replace(chr(9),' · ')}")
    return ('\n'.join(lines)+'\n').encode()


def report():
    with locked('report.lock'):
        folder = STATE/'reports'
        previous = read(folder/'latest.json')
        current = versions()
        now = datetime.now().astimezone()
        data = dict(time=now.isoformat(timespec='seconds'),packages=current,
                    first=not previous, tasks=system.status())
        old = previous.get('packages',current)
        data['changes'] = {k:[old.get(k,'未知'),v] for k,v in current.items() if old.get(k)!=v}
        data['last_change'] = (dict(time=data['time'],changes=data['changes']) if data['changes']
                               else previous.get('last_change'))
        try:
            data['components'] = core()
        except (ImportError, OSError, ValueError, KeyError, TypeError, AttributeError, SyntaxError) as exc:
            data['components'] = {}
            data['error'] = '无法核验系统程序 '+str(exc)
        from . import native
        data['native_checks'] = native.summary(HOME)
        data['visual'] = visual_state(data['components'])
        text = markdown(data)
        # Keep upgrade events and subsequent recovery, without accumulating every timer tick.
        if not previous or data['changes'] or any(data.get(k)!=previous.get(k) for k in
                                                  ('components','native_checks','error','visual')):
            prefix = now.strftime('%Y%m%d-%H%M%S-%f')
            put(folder/(prefix+'.json'),encode(data))
            put(folder/(prefix+'.md'),text)
        put(folder/'latest.json',encode(data))
        put(folder/'latest.md',text)
        return folder/'latest.md'
