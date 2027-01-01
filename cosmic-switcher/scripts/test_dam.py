"""Exercise the DAM adapter against isolated copies of the local profile."""
import runpy, tempfile, os
from pathlib import Path

with tempfile.TemporaryDirectory() as directory:
    home=Path.home()
    for rel in ['.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom','.config/desktop-appearance-manager/shortcuts.ron']:
        dst=Path(directory)/rel
        dst.parent.mkdir(parents=True,exist_ok=True)
        dst.write_bytes((home/rel).read_bytes().replace(bytes(home),bytes(Path(directory))))
    dam = Path(directory)/'.local/lib/desktop-appearance-manager'
    dam.mkdir(parents=True)
    (dam/'dam').symlink_to(home/'.local/lib/desktop-appearance-manager/dam')
    os.environ['HOME']=directory
    m=runpy.run_path('scripts/dam.py')
    m['install'].__globals__['control']=lambda *args:None
    # Simulate a previous picker even on a machine with only the new DAM.
    for path in (m['TEMPLATE'], m['WRAPPER']):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b'#!/bin/sh\nexit 0\n')
        path.chmod(0o755)
    original = {m[k]:m[k].read_bytes() for k in ('TEMPLATE','WRAPPER','PROFILE','CUSTOM')}
    m['install'](Path('/usr/bin/true'))
    m['bars'](True)
    assert m['BARS'].read_bytes() == m['BARS_CONFIG']
    m['bars'](False)
    assert not m['BARS'].exists()
    m['bars'](True)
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
    assert not m['BARS'].exists()
    assert all(path.read_bytes() == data for path,data in original.items())
    # Clean DAM installations no longer include the older picker wrappers.
    m['install'].__globals__['STATE']=Path(directory)/'clean-install'
    m['TEMPLATE'].unlink()
    m['WRAPPER'].unlink()
    m['install'](Path('/usr/bin/true'))
    m['verify']()
    m['restore']()
    assert not m['TEMPLATE'].exists() and not m['WRAPPER'].exists()
    print('DAM install and rollback OK')
