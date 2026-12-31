#!/usr/bin/python3
"""Verify and publish the two Overview customizations as one Release binary."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
BASE = Path.home() / '.local/lib/cosmic-icon-fix'
ENTRY = Path.home() / '.local/bin/cosmic-workspaces'
BIN = BASE / 'cosmic-workspaces'
TASK = 'cosmic-local-build@workspaces'
SOURCES = ('build.sh', 'maintain.py', 'version', 'launcher', 'icons.patch',
           'rounded-previews.patch', 'desktop_info.rs', 'resolver.rs')


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def put(path, data, mode=0o644):
    if path.is_symlink():
        raise ValueError(f'保留已有链接 {path}')
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists() and path.read_bytes() == data and path.stat().st_mode & 0o777 == mode:
        return
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as file:
        file.write(data)
    tmp = Path(file.name)
    try:
        tmp.chmod(mode)
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)


def version():
    state, v = sp.check_output(['dpkg-query', '-W', '-f=${db:Status-Status} ${Version}',
                                'cosmic-workspaces'], text=True).split()
    if state != 'installed':
        raise ValueError('等待软件包安装完成')
    return v


def inputs(root, v):
    return dict(version=v, sources={name: digest(root/name) for name in SOURCES})


def verify(binary):
    out = sp.check_output(['ldd', '-r', binary], stderr=sp.STDOUT, text=True)
    if 'not found' in out or 'undefined symbol' in out:
        raise ValueError('工作区运行库不完整')


def receipt(root, v):
    binary = root/'build'/('cosmic-workspaces-'+v)/'target/release/cosmic-workspaces'
    verify(binary)
    return binary, dict(inputs(root, v), sha256=digest(binary))


def publish(root, v, install):
    binary, record = receipt(root, v)
    if json.loads((root/'build/verified.json').read_bytes()) != record or version() != v:
        raise ValueError('构建内容发生变化，请重新执行 build.sh')
    if ENTRY.is_symlink() or (ENTRY.exists() and digest(ENTRY) != digest(root/'launcher')):
        raise ValueError('保留其他启动脚本')
    if install:
        for name in SOURCES:
            put(BASE/'maintenance'/name, (root/name).read_bytes())
    if not install and inputs(ROOT, v) != inputs(root, v):
        raise ValueError('维护文件已变更')
    put(BIN, binary.read_bytes(), 0o755)
    put(BASE/'version', (v+'\n').encode())
    put(BASE/'ready.json', json.dumps(record, sort_keys=True).encode(), 0o600)
    if install:
        put(ENTRY, (root/'launcher').read_bytes(), 0o755)
        unit = Path.home()/'.config/systemd/user'/(TASK+'.service')
        first = not unit.exists()
        put(unit, (root/unit.name).read_bytes())
        sp.run(['systemctl', '--user', 'daemon-reload'], check=True)
        if first:
            sp.run(['systemctl', '--user', 'enable', '--now', TASK+'.path', TASK+'.timer'], check=True)
    print('已安装工作区图标和圆角补丁', v)


def valid(v):
    try:
        return (os.access(BIN, os.X_OK) and (BASE/'version').read_text().strip() == v and
                json.loads((BASE/'ready.json').read_bytes()) ==
                dict(inputs(ROOT, v), sha256=digest(BIN)))
    except (OSError, ValueError):
        return False


def main(args):
    v = version()
    if args == ['verify', v]:
        _, record = receipt(ROOT, v)
        put(ROOT/'build/verified.json', json.dumps(record).encode(), 0o600)
        return
    if args == ['status']:
        if not valid(v):
            raise SystemExit(1)
        return
    BASE.mkdir(parents=True, exist_ok=True)
    with (BASE/'maintenance.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if args == ['install']:
            return publish(ROOT, v, True)
        if args or ROOT != BASE/'maintenance':
            raise SystemExit('请在仓库中运行 ./build.sh 和 ./install.sh')
        if not ENTRY.is_file() or digest(ENTRY) != digest(ROOT/'launcher'):
            print('未启用本项目的工作区入口，保留现状')
            return
        if valid(v):
            verify(BIN)
            print('工作区图标和 12px 圆角校验通过，跳过编译')
            return
        cache = Path.home()/'.cache'
        cache.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache, prefix='cosmic-workspaces-') as tmp:
            root = Path(tmp)
            for name in SOURCES:
                (root/name).write_bytes((ROOT/name).read_bytes())
            sp.run(['bash', 'build.sh'], cwd=root, check=True,
                   env=dict(os.environ, JOBS='3'))
            publish(root, v, False)


if __name__ == '__main__':
    main(sys.argv[1:])
