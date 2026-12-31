#!/usr/bin/python3
"""Version-gated user build for the Tabler panel entries."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile

HOME = Path.home()
LIB = HOME/'.local/lib/cosmic-tabler-icons'
RECIPE = Path(__file__).resolve().parent
HISTORY = HOME/'.local/lib/desktop-repair/customize.py'
SCRIPTS = ('build-applets', 'generate.py', 'check.py', 'adapt.py', 'battery.py', 'compile.sh')
BINARY = LIB/'cosmic-applets'
READY = LIB/'ready.json'


def package():
    state, binary, source, version = subprocess.check_output(
        ['/usr/bin/dpkg-query', '-W', '-f=${db:Status-Status} ${Version} ${source:Package} ${source:Version}',
         'cosmic-applets'], text=True).split()
    if state != 'installed' or source != 'cosmic-applets':
        raise ValueError('cosmic-applets is not fully configured')
    return [binary, version]


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def inputs():
    files = [RECIPE/name for name in SCRIPTS] + sorted((RECIPE/'assets').glob('*.svg')) + [HISTORY]
    return {p.name: digest(p) for p in files}


def stamp(path):
    st = path.stat()
    return [st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns]


def valid(full=False):
    try:
        data = json.loads(READY.read_text())
        return (data['package'] == package() and os.access(BINARY, os.X_OK)
                and data['stamp'] == stamp(BINARY)
                and (not full or (data['inputs'] == inputs() and data['sha256'] == digest(BINARY))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError):
        return False


def atomic(path, data, mode=0o600):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            os.fchmod(f.fileno(), mode)
            if isinstance(data, bytes):
                f.write(data)
            else:
                with data.open('rb') as src:
                    shutil.copyfileobj(src, f, 1024*1024)
            f.flush()
            os.fsync(f.fileno())
            os.replace(tmp, path)
        finally:
            tmp.unlink(missing_ok=True)


def publish(product, metadata):
    if metadata['package'] != package() or metadata['inputs'] != inputs():
        raise RuntimeError('Package or recipe changed while building')
    if digest(product) != metadata['sha256']:
        raise RuntimeError('Staged binary checksum mismatch')
    atomic(BINARY, product, 0o755)
    if digest(BINARY) != metadata['sha256'] or package() != metadata['package']:
        raise RuntimeError('Installed file or package changed during publication')
    atomic(READY, json.dumps(dict(metadata, stamp=stamp(BINARY))).encode())


def build(destination):
    versions, hashes = package(), inputs()
    print('Building cosmic-applets', versions, flush=True)
    cache = HOME/'.cache'
    cache.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='cosmic-tabler-', dir=cache) as tmp:
        work = Path(tmp)
        for name in SCRIPTS:
            shutil.copyfile(RECIPE/name, work/name)
        shutil.copytree(RECIPE/'assets', work/'assets')
        shutil.copyfile(HISTORY, work/'customize.py')
        env = dict(os.environ, PATH=f'{HOME}/.cargo/bin:/usr/bin:/bin', LC_ALL='C.UTF-8')
        # A manual build may already have the exact APT sources available.
        # Only seed the fresh directory with files matching the local APT index.
        if destination:
            index = subprocess.check_output(['apt-cache', 'showsrc', 'cosmic-applets'], text=True)
            for line in index.splitlines():
                fields = line.split()
                if len(fields) != 3 or len(fields[0]) != 64:
                    continue
                name = fields[2]
                if name not in [f"cosmic-applets_{versions[1]}.{suffix}" for suffix in ('dsc','tar.xz')]:
                    continue
                local = RECIPE/'build'/name
                if local.exists() and digest(local) == fields[0]:
                    (work/'build').mkdir(exist_ok=True)
                    shutil.copyfile(local, work/'build'/name)
        subprocess.run(['/bin/bash', work/'build-applets', versions[1]], cwd=work, env=env, check=True)
        product = work/'cosmic-applets'
        meta = dict(package=versions, inputs=hashes, sha256=digest(product))
        report = work/'build/features.json'
        if report.is_file():
            meta['history'] = json.loads(report.read_bytes())
        if destination:
            destination.mkdir(parents=True, exist_ok=True)
            atomic(destination/'cosmic-applets', product, 0o755)
            atomic(destination/'build.json', json.dumps(meta).encode())
        else:
            publish(product, meta)


def maintain():
    with (LIB/'.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            if valid(full=True):
                print('Verified Tabler', package()[0], '— no rebuild needed')
            else:
                READY.unlink(missing_ok=True)
                build(None)
                print('Published Tabler', package()[0])
        finally:
            if (RECIPE/'status-hub/build').is_file() and (LIB/'status-hub').is_dir():
                import status_hub
                status_hub.maintain(LIB/'status-hub')


def refresh():
    # launch-pad respawns failed panel children with fresh Wayland sockets.
    # Never restart the panel, its Dock siblings or an unmanaged system applet.
    use_tabler = valid()
    desired = BINARY if use_tabler else Path('/usr/bin/cosmic-applets')
    print('Panel target:', desired)
    if not desired.is_file():
        return
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if proc.stat().st_uid != os.getuid():
                continue
            exe = proc/'exe'
            if not os.readlink(exe).removesuffix(' (deleted)') in (str(BINARY), '/usr/bin/cosmic-applets'):
                continue
            fd = os.pidfd_open(int(proc.name))
            try:
                if exe.samefile(desired):
                    continue
                # A targeted rebuild leaves other panel applets, including
                # notification history, untouched until logout or a new version.
                keep = LIB/'keep-panel.json'
                if use_tabler and keep.exists():
                    try:
                        old = json.loads(keep.read_text())
                        st = exe.stat()
                        name = (proc/'cmdline').read_bytes().split(b'\0')[0].decode()
                        if (name != old.get('reload','cosmic-applet-network') and
                                old['old'] == [st.st_dev, st.st_ino] and
                                old['sha256'] == json.loads(READY.read_text())['sha256']):
                            continue
                    except (OSError, ValueError, KeyError, TypeError):
                        pass
                parent = (proc/'stat').read_text().rsplit(')', 1)[1].split()[1]
                if (Path('/proc')/parent/'comm').read_text().strip() != 'cosmic-panel':
                    continue
                env = (proc/'environ').read_bytes().split(b'\0')
                if b'COSMIC_PANEL_NAME=Panel' not in env:
                    continue
                # Also support the original launcher before it had a marker.
                if b'COSMIC_TABLER_MANAGED=1' not in env and os.readlink(exe).removesuffix(' (deleted)') != str(BINARY):
                    continue
                signal.pidfd_send_signal(fd, signal.SIGTERM)
                print('Reloaded top bar child', proc.name)
            finally:
                os.close(fd)
        except (OSError, IndexError):
            continue


if __name__ == '__main__':
    os.umask(0o077)
    if sys.argv[1:] == ['--valid']:
        sys.exit(0 if valid() else 1)
    elif sys.argv[1:] == ['--refresh']:
        refresh()
        if (LIB/'status-hub').is_dir():
            import status_hub
            status_hub.refresh(LIB/'status-hub')
    elif sys.argv[1:] == ['--stage']:
        build(RECIPE/'build/bin')
    else:
        maintain()
