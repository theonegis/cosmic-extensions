"""Maintain independent per-version Fcitx 5 addons. Never stop an active input session."""
import sys
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from . import packages
from .engine import put

@dataclass(frozen=True)
class Addon:
    folder: str
    name: str
    assets: tuple[str, ...]
    title: str
    legacy: str

    @property
    def module(self):
        return f'lib{self.name}.so'


ADDONS = {
    'fcitx-wps': Addon('wps-fcitx5', 'wpscandidate',
        ('build-candidates', 'candidates.cpp', 'wpscandidate.conf'), 'WPS 输入法候选窗',
        'ac649afc23650a2db3bb2ce927a03f0b2f086b393ce09f54ba80c74b57baea96'),
}

DESCRIPTOR = Path('share/fcitx5/addon/wpscandidate.conf')

SDK = {
    'fcitx5-modules': ['libfcitx5core-dev', 'libfcitx5config-dev', 'libfcitx5utils-dev'],
    'libxcb-xinerama0': ['libxcb-xinerama0-dev'],
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def installed(key):
    result = subprocess.run(['dpkg-query', '-W',
        '-f=${binary:Package}\\t${db:Status-Status}\\t${Version}\\t${source:Version}\\n',
        *packages.INPUTS[key]], capture_output=True, text=True, timeout=15)
    versions = {}
    for line in result.stdout.splitlines():
        name, status, version, source = line.split('\t')
        if status == 'installed':
            versions[name.split(':')[0]] = [version, source]
    return versions


def headers(work, versions):
    """Use matching SDKs, or extract only their files into the disposable build tree."""
    env = os.environ.copy()
    missing = []
    for runtime, devs in SDK.items():
        if runtime not in versions:
            continue
        version = versions[runtime][0]
        current = subprocess.run(['dpkg-query', '-W', '-f=${db:Status-Status} ${Version}\\n', *devs],
                                 text=True, capture_output=True)
        if current.returncode or current.stdout.splitlines() != ['installed ' + version] * len(devs):
            missing.extend(name + '=' + version for name in devs)
    if not missing:
        return env
    deps = work/'headers'
    subprocess.run(['apt-get', '-o', 'Acquire::Retries=2', 'download', *missing],
                   cwd=work, check=True, timeout=240)
    for deb in work.glob('*.deb'):
        subprocess.run(['dpkg-deb', '-x', deb, deps], check=True)
    arch = subprocess.check_output(['dpkg-architecture', '-qDEB_HOST_MULTIARCH'], text=True).strip()
    lib = deps/'usr/lib'/arch
    for so in lib.glob('*.so'):
        if so.is_symlink() and not so.exists():
            target = Path('/usr/lib')/arch/so.readlink().name
            if not target.is_file():
                raise ValueError('缺少匹配的运行库 ' + str(target))
            so.unlink()
            so.symlink_to(target)
    # Fcitx ships absolute includedir/libdir.
    for pc in (lib/'pkgconfig').glob('*.pc'):
        pc.write_text(pc.read_text().replace('=/usr', '=' + str(deps/'usr')))
    env['PKG_CONFIG_PATH'] = str(lib/'pkgconfig')
    return env


def build(root, versions, work, addon):
    output = work/addon.module
    subprocess.run([root/addon.assets[0], output], env=headers(work, versions),
                   cwd=work, check=True, timeout=1200)
    # Load in a separate process so a bad module cannot bring down DAM or Fcitx.
    subprocess.run(['/usr/bin/python3', '-I', '-c',
                    'import ctypes,sys; getattr(ctypes.CDLL(sys.argv[1]),sys.argv[2])',
                    output, 'fcitx_addon_factory_instance_' + addon.name], check=True, timeout=15)
    return output.read_bytes()


class Task:
    def __init__(self, home, key):
        self.key = key
        self.addon = ADDONS[key]
        self.root = home/'.local/lib'/self.addon.folder
        self.wrapper = home/'.local/lib/wps-fcitx5/fcitx5-wps'
        self.ready = self.root/'candidates/ready.json'

    def inputs(self):
        return dict(packages=installed(self.key), recipe={f:digest(self.root/f) for f in self.addon.assets},
                    builder=digest(Path(__file__)))

    def path(self, version):
        return self.ready.parent/version.replace(':', '_')/self.addon.module

    def checksums(self, path):
        return (f'{digest(path)}  {self.addon.module}\n'
                f'{digest(path.parent/DESCRIPTOR)}  {DESCRIPTOR}\n').encode()

    def matches(self, version):
        path = self.path(version)
        descriptor = path.parent/DESCRIPTOR
        return (all(f.is_file() and not f.is_symlink()
                    for f in (path, descriptor, path.parent/'sha256'))
                and descriptor.read_bytes() == (self.root/descriptor.name).read_bytes()
                and (path.parent/'sha256').read_bytes() == self.checksums(path))

    def configured(self):
        return (self.wrapper.is_file() and os.access(self.wrapper, os.X_OK)
                and b'wps-fcitx5/candidates/' in self.wrapper.read_bytes())

    def active(self, version, proc=Path('/proc')):
        """Defer retirement until all running input sessions use this exact build."""
        path = self.path(version)
        stat = path.stat()
        seen = False
        for process in proc.glob('[0-9]*'):
            try:
                if process.stat().st_uid != os.getuid() or (process/'comm').read_bytes() != b'fcitx5\n':
                    continue
            except OSError:
                continue
            try:
                maps = (process/'maps').read_bytes().splitlines()
            except OSError:
                return False
            if any(os.fsencode(self.root) + b'/' in line and b'/libclassicui.so' in line for line in maps):
                return False
            if not any(line.endswith(b' '+os.fsencode(path)) and
                       line.split(None, 5)[4] == str(stat.st_ino).encode() for line in maps):
                return False
            seen = True
        return seen

    def retire_classic_ui(self, version):
        folder = self.root/'modules'
        legacy = self.root/'libclassicui.so'
        if not (legacy.exists() or folder.exists()) or not self.active(version):
            return
        if legacy.is_file() and not legacy.is_symlink() and digest(legacy) == self.addon.legacy:
            legacy.unlink()
        receipt = folder/'ready.json'
        if folder.is_symlink() or receipt.is_symlink() or not receipt.is_file():
            return
        try:
            data = json.loads(receipt.read_bytes())
            if set(data['recipe']) != {'classicui.patch', 'build-classicui'}:
                return
            key = data['packages']['fcitx5-modules'][0].replace(':', '_')
            if not key or key in ('.', '..') or '/' in key:
                return
        except (ValueError, KeyError, TypeError, IndexError, AttributeError):
            return
        directory = folder/key
        binary, check = directory/'libclassicui.so', directory/'sha256'
        if directory.is_symlink() or not directory.is_dir() or set(directory.iterdir()) != {binary, check}:
            return
        if any(p.is_symlink() or not p.is_file() for p in (binary, check)):
            return
        if check.read_bytes() != f'{digest(binary)}  libclassicui.so\n'.encode():
            return
        binary.unlink()
        check.unlink()
        directory.rmdir()
        receipt.unlink()
        if not any(folder.iterdir()):
            folder.rmdir()
        print('新版 WPS 候选窗已加载，已清理旧版 Classic UI 模块')

    def maintain(self):
        if packages.installing():
            raise RuntimeError('系统仍在安装软件包，稍后重试')
        inputs = self.inputs()
        versions = inputs['packages']
        if 'fcitx5-modules' not in versions:
            print('未安装 Fcitx 5 模块，跳过')
            return
        if not self.configured():
            raise ValueError('未启用版本隔离的输入法启动器，保留原安装')
        if len(versions) != len(packages.INPUTS[self.key]):
            raise ValueError('运行库不完整，暂不发布')
        version = versions['fcitx5-modules'][0]
        path = self.path(version)
        if any(p.is_symlink() for p in (self.root, self.ready.parent, path.parent, self.ready,
                                         *(path.parent/d for d in DESCRIPTOR.parents))):
            raise ValueError('拒绝写入符号链接')
        legacy = self.wrapper.parent/'libclassicui.so'
        if legacy.is_symlink() or (legacy.exists() and digest(legacy) != self.addon.legacy):
            raise ValueError('保留自定义输入法模块，请先核对 ' + str(legacy))
        receipt = json.dumps(inputs, sort_keys=True).encode()
        if self.ready.is_file() and self.ready.read_bytes() == receipt and self.matches(version):
            print(self.addon.title, '模块已通过校验，跳过编译', version)
        else:
            print('按系统版本构建', self.addon.title, version, flush=True)
            with tempfile.TemporaryDirectory(prefix='dam-fcitx-') as tmp:
                data = build(self.root, versions, Path(tmp), self.addon)
            if not data or self.inputs() != inputs or packages.installing():
                raise ValueError('构建期间软件包或插件发生变化，取消发布')
            put(path, data, 0o644)
            put(path.parent/DESCRIPTOR, (self.root/DESCRIPTOR.name).read_bytes(), 0o644)
            put(path.parent/'sha256', self.checksums(path))
            if not self.matches(version):
                raise ValueError('输入法模块发布校验失败')
            put(self.ready, receipt)
            print(self.addon.title, '已安装，下次启动输入法时加载', version)
        self.retire_classic_ui(version)


if __name__ == '__main__':
    Task(Path.home(), sys.argv[1]).maintain()
