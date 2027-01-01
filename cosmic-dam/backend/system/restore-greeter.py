"""One-time removal of the retired DAM US label, preserving other greetd settings."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tomllib

BASE = Path('/usr/local/lib/dam-greeter-us')
CONFIG = Path('/etc/greetd/cosmic-greeter.toml')
LOCK = Path('/usr/local/bin/cosmic-greeter')
UNITS = Path('/etc/systemd/system')
STOCK = 'cosmic-greeter-start'
CUSTOM = '/usr/bin/env PATH=/usr/local/lib/dam-greeter-us:/usr/bin:/bin /usr/bin/cosmic-greeter-start'
DIGESTS = {
    BASE/'install.py': 'c78a20b9028a09edf5082fc134137b1db83c7c5aaee515b3d91fc29cc338155b',
    BASE/'layout.patch': 'eaea623938aad1f8a081876b1c777e1a10f537e8045e9ed35f4967b4ff71df3a',
    BASE/'build': 'ab3eef4a594a4b2fdf5ba7a88563fc902f637c53cecf15c5629d18cb7103e0e7',
    BASE/'cosmic-greeter': 'e754391698e8e6bf502aaf82dfd10ced11e95b9c6fac894e12c28cb06afd02ba',
    LOCK: '302ecd44351f32ee76e190113fa67f9c494a31b2361515b9f9b3e4b365848f01',
    UNITS/'dam-greeter-us.path': '48accc945e75b0cba8d1d445b71ea8174cf028ff2215ffc408a7e27d85074828',
    UNITS/'dam-greeter-us.service': 'f5bc185019537643238411d78ec413f71ab53b435587f707f35153382b846639',
    UNITS/'dam-greeter-us.timer': '4574763658bd9010c643f1a54eeecebbf9c267f18ec47612d81ca4e5bb6dbf15',
    UNITS/'dam-greeter-us.service.d/70-dam-performance.conf': '973f2f6dcd0aeb426b9e1a50b4233c65ec4a94e1afd2cef8fd9d3420044943f2',
}


def expected(text):
    parsed = tomllib.loads(text)
    command = parsed['default_session']['command']
    if command not in (STOCK, CUSTOM):
        raise ValueError('保留其他登录命令')
    parsed['default_session']['command'] = STOCK
    return parsed


def main():
    apply = sys.argv[1:] == ['--apply']
    if apply and os.geteuid():
        sys.exit('需管理员在终端运行')
    if CONFIG.is_symlink() or BASE.is_symlink():
        sys.exit('路径异常，已停止')
    original = CONFIG.read_text()
    target = expected(original)
    for name in ('cosmic-greeter', STOCK, 'cosmic-comp'):
        if not os.access('/usr/bin/'+name, os.X_OK):
            sys.exit('缺少原版 '+name)
    for path, digest in DIGESTS.items():
        if path.is_symlink() or (path.exists() and hashlib.sha256(path.read_bytes()).hexdigest()!=digest):
            sys.exit('保留未知修改 '+str(path))
    if not apply:
        print('登录命令、原版程序、维护文件检查通过')
        return
    os.environ['PATH'] = '/usr/bin:/bin'
    script = BASE/'install.py'
    if script.exists():
        subprocess.run(['/usr/bin/python3','-I','-B',script,'restore'],check=True)
    if tomllib.loads(CONFIG.read_text()) != target or LOCK.exists():
        sys.exit('未通过登录验证，保留维护文件')
    for unit in ('path','timer','service'):
        if subprocess.run(['/usr/bin/systemctl','is-active','--quiet','dam-greeter-us.'+unit]).returncode==0:
            sys.exit('维护进程仍在运行')
    for path in [*DIGESTS, BASE/'greeter-us', BASE/'inputs', BASE/'checksums']:
        path.unlink(missing_ok=True)
    backup = BASE/'before.toml'
    if backup.is_file() and tomllib.loads(backup.read_text()) == target:
        backup.unlink()
    for directory in (BASE, UNITS/'dam-greeter-us.service.d'):
        if directory.is_dir() and not any(directory.iterdir()):
            directory.rmdir()
    subprocess.run(['/usr/bin/systemctl','daemon-reload'],check=True)
    print('已恢复系统登录器并清理 US 标签补丁。未重启登录服务。')


if __name__ == '__main__':
    main()
