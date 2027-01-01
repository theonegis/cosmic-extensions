"""On-demand administration only. All input handling lives in the Fcitx addon."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from .engine import digest, put

FOLDER = Path('.local/lib/cosmic-input-memory')
DESCRIPTOR = Path('.local/share/fcitx5/addon/cosmicmemory.conf')
CONFIG = Path('.config/fcitx5/conf/cosmicmemory.conf')
SOURCE = 'maintenance/scripts/cosmic-input-memory'
URI = 'fcitx://config/addon/cosmicmemory'
UNIT = Path('.config/systemd/user/cosmic-input-memory.service')
LEGACY = {
    UNIT: '5137d0657517db9ecb253ad5401fec198e1d9c85412312c1c31bf2e2b1efe4a2',
    FOLDER/'remember.py': '0f9754396abac5070fa94983f7b515d54bf9f398e94d22365b27a7476dc0a39c',
    FOLDER/'focus.c': '8357a5f3a20bd21ef79815cdc38c4ae7aaecc594691369109efe02734514b9a0',
    FOLDER/'focus': '28ddb78ab86b92145efbf6879680ff888e87deff5db3ffab58ca0f9f3f69eadf',
}


def controller(*args):
    return subprocess.check_output(['busctl', '--user', '--auto-start=no', '--timeout=3',
        'call', 'org.fcitx.Fcitx5', '/controller', 'org.fcitx.Fcitx.Controller1', *args],
        stderr=subprocess.PIPE, text=True, timeout=5)


def status(home):
    if not (home/DESCRIPTOR).is_file():
        return '未安装'
    try:
        fields = controller('GetConfig', 's', URI)
    except (OSError, subprocess.SubprocessError):
        return '待加载'
    if '"Enabled" s "False"' in fields:
        return '已暂停'
    if '"Enabled" s "True"' in fields and '"Ready" s "True"' in fields:
        return '已启用'
    return '等待窗口事件'


def control(home, action):
    if action == 'logs':
        return 'Fcitx 5 · COSMIC 输入法状态记忆 · ' + status(home)
    if not (home/DESCRIPTOR).is_file():
        raise ValueError('尚未安装输入法记忆插件')
    try:
        if status(home) == '待加载':
            controller('Refresh')
        if action == 'run':
            controller('ReloadAddonConfig', 's', 'cosmicmemory')
        elif action in ('enable', 'disable'):
            controller('SetConfig', 'sv', URI, 'a{sv}', '1', 'Enabled', 's', str(action == 'enable'))
        state = status(home)
        if (state == '待加载' or (action == 'disable' and state != '已暂停')
                or (action == 'enable' and state == '已暂停')):
            raise ValueError('请确认 Fcitx 已加载 COSMIC 输入法记忆插件')
        return state
    except (OSError, subprocess.SubprocessError) as exc:
        raise ValueError('无法连接 Fcitx 输入法记忆插件') from exc


def build(backend, stage, version):
    from .clients import linked
    env = os.environ.copy()
    devs = ['libfcitx5core-dev', 'libfcitx5config-dev', 'libfcitx5utils-dev', 'fcitx5-modules-dev']
    query = subprocess.run(['dpkg-query', '-W', '-f=${db:Status-Status} ${Version}\\n', *devs],
                           text=True, capture_output=True)
    if not env.get('FCITX_SDK') and query.stdout.splitlines() != ['installed '+version]*len(devs):
        subprocess.run(['apt-get', '-o', 'Acquire::Retries=1', 'download',
                        *(p+'='+version for p in devs)], check=True, cwd=stage, timeout=180)
        for deb in stage.glob('*.deb'):
            subprocess.run(['dpkg-deb', '-x', deb, stage/'sdk'], check=True)
        env['FCITX_SDK'] = str(stage/'sdk')
    module = stage/'libcosmicmemory.so'
    subprocess.run([backend/SOURCE/'build', module], env=env, check=True)
    if not linked(module):
        raise ValueError('输入法记忆插件依赖异常')
    subprocess.run(['g++', '-std=c++20', '-O2', '-I', backend/SOURCE, backend/'tests/input-memory.cpp',
                    '-o', stage/'unit'], check=True)
    subprocess.run([stage/'unit'], check=True)
    return module


def legacy(home):
    unit = home/UNIT
    if not unit.exists() and not unit.is_symlink():
        return None
    if unit.is_symlink() or digest(unit.read_bytes()) != LEGACY[UNIT] or unit.with_name(unit.name+'.d').exists():
        raise ValueError('保留自定义输入法记忆服务')
    fields = subprocess.check_output(['systemctl', '--user', 'show', UNIT.name,
        '-p', 'UnitFileState,ActiveState,FragmentPath,DropInPaths'], text=True)
    info = dict(line.split('=', 1) for line in fields.splitlines())
    if info['FragmentPath'] != str(unit) or info.get('DropInPaths'):
        raise ValueError('保留自定义输入法记忆服务')
    if info['UnitFileState'] == 'enabled' and info['ActiveState'] == 'active':
        return True
    if info['UnitFileState'] == 'disabled' and info['ActiveState'] == 'inactive':
        return False
    raise ValueError('旧服务启用和运行状态不一致，保留原设置')


def retire(home, enabled):
    # The addon must be receiving actual compositor events before handover.
    controller('Refresh')
    # One bounded startup check during migration, never a runtime task.
    for _ in range(10):
        fields = controller('GetConfig', 's', URI)
        if '"Ready" s "True"' in fields and f'"Enabled" s "{enabled}"' in fields:
            break
        time.sleep(.1)
    else:
        raise ValueError('插件未接管，保留旧服务')
    if legacy(home) != enabled:
        raise ValueError('迁移期间旧服务状态已改变')
    try:
        if enabled:
            subprocess.run(['systemctl', '--user', 'disable', '--now', UNIT.name], check=True)
        if digest((home/UNIT).read_bytes()) != LEGACY[UNIT]:
            raise ValueError('旧服务文件已改变')
        (home/UNIT).unlink()
    except Exception:
        if enabled:
            subprocess.run(['systemctl', '--user', 'enable', '--now', UNIT.name], check=True)
        raise
    for rel, sha in LEGACY.items():
        path = home/rel
        if path.is_file() and not path.is_symlink() and digest(path.read_bytes()) == sha:
            path.unlink()
    subprocess.run(['systemctl', '--user', 'daemon-reload'], check=True)


def install(home, backend, automatic=False):
    from .clients import linked
    folder = home/FOLDER
    receipt = folder/'ready.json'
    lib = folder/'libcosmicmemory.so'
    entry = home/DESCRIPTOR
    config = home/CONFIG
    if automatic and not receipt.is_file():
        return False
    for path in (receipt, lib, entry, config, home/UNIT):
        if path.is_symlink() or not path.resolve().is_relative_to(home.resolve()):
            raise ValueError('保留自定义路径 '+str(path))
    record = json.loads(receipt.read_text()) if receipt.exists() else {}
    for path in (entry, lib):
        if path.exists() and digest(path.read_bytes()) != record.get(path.name):
            raise ValueError('保留手动修改的 '+path.name)
    if automatic and ((home/UNIT).exists() or not entry.exists() or
                      (config.exists() and 'Enabled=False' in config.read_text().splitlines())):
        return False
    version = subprocess.check_output(['dpkg-query', '-W', '-f=${Version}', 'fcitx5-modules'], text=True)
    if automatic:
        if version == record.get('version') and lib.exists() and linked(lib):
            return False
        if subprocess.check_output(['git', 'status', '--porcelain', '--', SOURCE, 'switch',
                                    'tests/input-memory.cpp'], cwd=backend):
            raise ValueError('输入法记忆源码有本地修改，暂停重建')
    previous = legacy(home)
    if previous is not None and (config.exists() or record):
        raise ValueError('旧服务与插件配置并存，请先核对')
    template = (backend/SOURCE/'cosmicmemory.conf').read_text()
    descriptor = template.replace('@LIBRARY@', str(lib.with_suffix(''))).encode()
    with tempfile.TemporaryDirectory() as temp:
        module = build(backend, Path(temp), version)
        if previous is not None:
            subprocess.run(['bash', backend/'tests/input-memory.sh', module],
                           env=dict(os.environ, HOT='1'), check=True, timeout=90)
        data = module.read_bytes()
    stamp = {'version': version, lib.name: digest(data), entry.name: digest(descriptor)}
    changes = {lib: (data, 0o755), receipt: (json.dumps(stamp).encode(), 0o600)}
    if previous is False:
        changes[config] = (b'Enabled=False\n', 0o600)
    changes[entry] = (descriptor, 0o644)
    before = {p: p.read_bytes() if p.exists() else None for p in changes}
    try:
        for path, (content, mode) in changes.items():
            put(path, content, mode)
        if previous is not None:
            retire(home, previous)
    except Exception:
        if previous is not None and not (home/UNIT).exists():
            raise
        if previous is not None and entry.exists():
            try:
                control(home, 'disable')
            except ValueError:
                pass
            if config.is_file() and not config.is_symlink() and config.read_text().strip() == 'Enabled=False':
                config.unlink()
        for path, content in before.items():
            if path.is_file() and path.read_bytes() == changes[path][0]:
                if content is None:
                    path.unlink()
                else:
                    put(path, content, changes[path][1])
        raise
    if previous is None and not automatic and not record:
        try:
            controller('Refresh')
        except (OSError, subprocess.SubprocessError):
            print('下次启动 Fcitx 时加载输入法记忆插件')
    return True


if __name__ == '__main__':
    install(Path.home(), Path(__file__).resolve().parents[1])
    print('输入法状态记忆', status(Path.home()))
