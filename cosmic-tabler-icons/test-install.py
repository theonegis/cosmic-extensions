from pathlib import Path
import shutil, os, tempfile, subprocess
import install as cfg

def snapshot(base):
    return {str(p.relative_to(base)):p.read_bytes() for p in base.rglob('*') if p.is_file()}

with tempfile.TemporaryDirectory() as tmp:
    h=Path(tmp)
    def copy(p):
        dest=h/p.relative_to(cfg.home)
        dest.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(p,dest)
    for entry,_ in cfg.entries.values():
        for base in [cfg.apps,cfg.home/'.local/share/flatpak/exports/share/applications']:
            src=base/(entry+'.desktop')
            if src.exists(): copy(src)
    for name in ['plugins_wings','plugins_center']:
        copy(cfg.panel/name)
        # Build an unmodified fixture even when the host is already using Tabler.
        fixture=h/(cfg.panel/name).relative_to(cfg.home)
        text=fixture.read_text()
        for key,(old,_) in cfg.entries.items():
            text=text.replace('"'+cfg.prefix+key+'"','"'+old+'"')
        # The standalone tray now owns this slot, even on an older host.
        text=text.replace('"local.Tabler.TopbarStatusHub"', '"local.cosmic.StatusHub"')
        fixture.write_text(text)
    dock=cfg.panel.parent.parent/'com.system76.CosmicPanel.Dock/v1/plugins_center'
    copy(dock)
    before=snapshot(h)
    def run(*args):
        subprocess.run([str(cfg.root/'install.py'),*args],env=dict(os.environ,HOME=tmp),check=True)
    run()
    during=snapshot(h)
    panel=h/cfg.panel.relative_to(cfg.home)
    assert sum(f.read_text().count(cfg.prefix) for f in panel.glob('plugins_*'))==len(cfg.entries)
    run()
    assert snapshot(h)==during
    lib=h/cfg.lib.relative_to(cfg.home)
    assert {p.name for p in lib.iterdir()}=={'launch','cosmic-weather','LICENSE'}
    assert not (h/'.config/systemd').exists()
    assert snapshot(panel)=={p.name:during[str(p.relative_to(h))] for p in panel.glob('plugins_*')}
    assert (h/dock.relative_to(cfg.home)).read_bytes()==before[str(dock.relative_to(cfg.home))]
    run('--remove')
    assert not list(lib.iterdir())
    backups=h/'.local/state/cosmic-tabler-icons'
    assert {p.name for p in backups.iterdir()}=={'panel-previous'}
    assert (backups/'panel-previous/plugins_wings').read_bytes()==during[str((panel/'plugins_wings').relative_to(h))]
    after=snapshot(h)
    assert all(before[k]==after[k] for k in before)
    assert not list((h/'.local/share/applications').glob('local.Tabler*'))
    print('Install twice, restore panel, Dock and original desktop entries: OK')
