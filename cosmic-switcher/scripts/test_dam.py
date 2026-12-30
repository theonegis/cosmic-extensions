"""Exercise the DAM adapter against isolated copies of the local profile."""
import runpy, tempfile, shutil, os
from pathlib import Path

with tempfile.TemporaryDirectory() as directory:
    home=Path.home()
    for rel in ['.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom','.config/desktop-appearance-manager/shortcuts.ron','.local/lib/desktop-appearance-manager/policy/dam-window-picker','.local/bin/dam-window-picker']:
        dst=Path(directory)/rel
        dst.parent.mkdir(parents=True,exist_ok=True)
        dst.write_bytes((home/rel).read_bytes().replace(bytes(home),bytes(Path(directory))))
    (Path(directory)/'.local/lib/desktop-appearance-manager/dam').symlink_to(home/'.local/lib/desktop-appearance-manager/dam')
    os.environ['HOME']=directory
    m=runpy.run_path('scripts/dam.py')
    m['install'].__globals__['control']=lambda *args:None
    m['install'](Path('/usr/bin/true'))
    policy = {m[k]:m[k].read_bytes() for k in ('PROFILE','CUSTOM','TEMPLATE','WRAPPER','SERVICE','ACTIVE')}
    m['update'](Path('/usr/bin/echo'))
    m['verify']()
    assert m['BINARY'].read_bytes() == Path('/usr/bin/echo').read_bytes()
    assert all(path.read_bytes() == data for path,data in policy.items())
    restarts = []
    def fail_once(*args):
        if args[0] == 'restart':
            restarts.append(args)
            if len(restarts) == 1:
                raise RuntimeError('restart failed')
    m['update'].__globals__['control'] = fail_once
    try:
        m['update'](Path('/usr/bin/true'))
    except RuntimeError as e:
        assert str(e) == 'restart failed'
    else:
        raise AssertionError('failed upgrade was not detected')
    assert len(restarts) == 2
    m['verify']()
    assert m['BINARY'].read_bytes() == Path('/usr/bin/echo').read_bytes()
    assert all(path.read_bytes() == data for path,data in policy.items())
    m['restore']()
    for path in [m[k] for k in ('TEMPLATE','WRAPPER','PROFILE','CUSTOM')]:
        assert path.read_bytes()==(home/path.relative_to(directory)).read_bytes().replace(bytes(home),bytes(Path(directory)))
    print('DAM install and rollback OK')
