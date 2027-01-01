#!/usr/bin/python3
"""Install the tested release without replacing a foreign panel launcher."""
from pathlib import Path
import os
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent/'cosmic-dam/backend'))
from dam.clients import linked
from dam.engine import digest, put

# Former DAM and standalone wrappers, respectively. Never accept a substring.
PREVIOUS = {
    'ae499ae95d1306020a9a04368b5bbc210a727f0ece1b1dca25b7df80c95eaa28',
    '734b4cd1839662f47ffe73605fd516dd9ab18151153491b7fa6d0243498ee6fa',
}


def install(home):
    local = home/'.local'
    entry = local/'bin/cosmic-panel'
    binary = local/'bin/cosmic-panel-frost'
    folder = local/'lib/cosmic-panel-frost'
    candidate = ROOT/'target/release'/binary.name
    if not os.access('/usr/bin/cosmic-panel', os.X_OK) or not linked(candidate):
        raise ValueError('请检查系统面板和 Release 依赖')
    subprocess.run([candidate,'--check'],check=True,timeout=5)
    launcher = (ROOT/'launcher').read_bytes()
    for path, marker, allowed in [(entry, 'launcher', PREVIOUS | {digest(launcher)}),
                                  (binary, 'binary', set())]:
        stamp = folder/marker
        if stamp.is_file():
            allowed.add(stamp.read_text().strip())
        if path.is_symlink() or stamp.is_symlink() or (path.exists() and digest(path.read_bytes()) not in allowed):
            raise ValueError('保留自定义文件 '+str(path))
    config = home/'.config'
    if (config/'disable-cosmic-panel-ime').exists() and not (config/'disable-cosmic-panel-frost').exists():
        put(config/'disable-cosmic-panel-frost', b'')
    for path, data, marker in [(binary,candidate.read_bytes(),'binary'), (entry,launcher,'launcher')]:
        put(path,data,0o755)
        path.chmod(0o755)
        put(folder/marker,digest(data).encode())


if __name__ == '__main__':
    install(Path.home())
    print('已安装面板扩展，面板下次启动生效')
