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
    m['restore']()
    for path in [m[k] for k in ('TEMPLATE','WRAPPER','PROFILE','CUSTOM')]:
        assert path.read_bytes()==(home/path.relative_to(directory)).read_bytes().replace(bytes(home),bytes(Path(directory)))
    print('DAM install and rollback OK')
