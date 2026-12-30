"""Capture only isolated test clients. Baselines are always explicit."""
import argparse
import datetime as dt
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile

from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
LIB = Path.home()/'.local/lib'
AUTO = LIB/'cosmic-auto-build'
STATE = Path.home()/'.local/state/desktop-appearance-manager/visual'
CASES = ('client-frames', 'render', 'title-font', 'wechat', 'panels', 'desktop')


def compare(ref, current, dest):
    """Measure local changes so even small damaged corners are visible."""
    old = {p.name for p in ref.glob('*.png')}
    new = {p.name for p in current.glob('*.png')}
    if not old:
        raise ValueError('基准中没有图片')
    errors = {name: '缺失' if name in old else '新增' for name in old ^ new}
    for name in sorted(old & new):
        with Image.open(ref/name) as a, Image.open(current/name) as b:
            if a.size != b.size:
                errors[name] = '尺寸变化'
                continue
            delta = ImageChops.difference(a.convert('RGB'), b.convert('RGB'))
        r, g, b = delta.split()
        mask = ImageChops.lighter(ImageChops.lighter(r, g), b).point(lambda x: 255 if x > 6 else 0)
        count = mask.histogram()[255]
        if count >= 8:
            dest.mkdir(exist_ok=True)
            mask.save(dest/name)
            errors[name] = dict(pixels=count, bounds=mask.getbbox())
    return errors


def run_case(root, name, folder, env):
    shell = root/'blur-app-shell'
    script = shell/'tests'/f'{name}.sh'
    cmd = ['bash', script]
    if name == 'desktop':
        cmd = ['bash', AUTO/'test-default.sh', '--desktop']
    with (folder/(name+'.log')).open('wb') as log:
        proc = subprocess.Popen(cmd, env=env, start_new_session=True,
                                stdout=log, stderr=subprocess.STDOUT)
        try:
            status = proc.wait(timeout=300 if name == 'client-frames' else 100)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
            raise
    if name == 'desktop':
        path = Path((folder/(name+'.log')).read_text(errors='replace').splitlines()[0])
        if (path.parent != Path('/tmp') or not path.name.startswith('default-open.')
                or path.is_symlink() or path.stat().st_uid != os.getuid()):
            raise ValueError('无法确认隔离测试目录')
    else:
        path, = (shell/'build').glob('session-*')
    images = list(path.glob('*.png'))
    for image in images:
        if image.is_file() and not image.is_symlink():
            shutil.copyfile(image, folder/'images'/(name+'--'+image.name))
    shutil.rmtree(path)
    if status or not images:
        raise RuntimeError(f'{name} 未通过，查看 {name}.log')


def fingerprint():
    paths = [LIB/'blur-app-shell/cosmic-comp', LIB/'cosmic-quicklook/cosmic-files-applet',
             Path.home()/'.local/bin/cosmic-switcher', LIB/'cosmic-search-light/frost.so']
    def sha(path):
        with path.open('rb') as f:
            return hashlib.file_digest(f, 'sha256').hexdigest()
    return {p.name: sha(p) for p in paths}


def capture(folder):
    (folder/'images').mkdir()
    before = fingerprint()
    for k in ('comp', 'files-applet'):
        subprocess.run(['/usr/bin/python3','-B',AUTO/'maintain.py',k,'--valid'],check=True)
    layer = 'panel-blur.patch' in json.loads((AUTO/'comp.json').read_bytes())['inputs'][2]
    env = dict(PATH=f'/usr/bin:/bin:{AUTO}/probe-tools', LC_ALL='C.UTF-8', PYTHONDONTWRITEBYTECODE='1',
               TEST_COMP=str(LIB/'blur-app-shell/cosmic-comp'),
               TEST_FILES=str(LIB/'cosmic-quicklook/cosmic-files-applet'),
               SYSTEM_LAYER_STRENGTH=str(int(not layer)))
    source = HERE/'fixtures' if (HERE/'fixtures').is_dir() else HERE.parent
    outcomes = {}
    with tempfile.TemporaryDirectory(prefix='dam-visual-') as temp:
        root = Path(temp)
        shell = root/'blur-app-shell'
        (shell/'build').mkdir(parents=True)
        (shell/'build/cosmic-comp').symlink_to(env['TEST_COMP'])
        for filename in ('blur_app_shell.py','test_blur.py','install.py'):
            shutil.copyfile(source/'blur-app-shell'/filename, shell/filename)
        shutil.copytree(source/'blur-app-shell/tests',shell/'tests',ignore=shutil.ignore_patterns('__pycache__'))
        scene = root/'cosmic-search-light'
        (scene/'tests').mkdir(parents=True)
        shutil.copyfile(source/'cosmic-search-light/tests/scene.py',scene/'tests/scene.py')
        for filename in ('light.py','search.py','frequent.py','appearance.py','frost.so'):
            (scene/filename).symlink_to(LIB/'cosmic-search-light'/filename)
        switch = root/'cosmic-switcher/target/debug/cosmic-switcher'
        switch.parent.mkdir(parents=True)
        switch.symlink_to(Path.home()/'.local/bin/cosmic-switcher')
        for name in CASES:
            print(name, flush=True)
            try:
                run_case(root,name,folder,env)
                outcomes[name] = 'pass'
            except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as exc:
                outcomes[name] = str(exc)
            for path in (shell/'build').glob('session-*'):
                shutil.rmtree(path)
    if before != fingerprint():
        raise ValueError('测试中程序已更换，请重新测试')
    return outcomes, before


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--baseline', action='store_true')
    args = parser.parse_args()
    os.umask(0o077)
    STATE.mkdir(parents=True,exist_ok=True)
    with (STATE/'lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        ref = STATE/'baseline'
        if not args.baseline and not ref.is_file():
            raise SystemExit('首次建立基准请使用 dam visual --baseline')
        folder = Path(tempfile.mkdtemp(prefix=dt.datetime.now().strftime('%Y%m%d-%H%M%S-'),dir=STATE))
        print(folder,flush=True)
        result = dict(run=folder.name, ok=False, baseline=args.baseline)
        try:
            result['cases'], result['binaries'] = capture(folder)
            if not args.baseline:
                reference = ref.read_text().strip()
                result['reference'] = reference
                result['changes'] = compare(STATE/reference/'images',folder/'images',folder/'diff')
            result['images'] = len(list((folder/'images').glob('*.png')))
            result['ok'] = all(s == 'pass' for s in result['cases'].values()) and not result.get('changes')
            if args.baseline and result['ok']:
                (folder/'pointer').write_text(folder.name)
                (folder/'pointer').replace(ref)
        finally:
            data = json.dumps(result,ensure_ascii=False,indent=2)
            (folder/'result.json').write_text(data)
            (folder/'latest').write_text(data)
            (folder/'latest').replace(STATE/'latest.json')
            print(data)
        return 0 if result['ok'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
