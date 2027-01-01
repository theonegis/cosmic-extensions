from unittest import TestCase, mock
from pathlib import Path
import sqlite3
import tempfile
from dam import performance as p

class TestPerf(TestCase):
    def test_cost_controls(self):
        for command in p.BUILD.values():
            text=p.build_options(command,'/mnt/test.lock','1 2 3')
            self.assertIn('ExecStart=/usr/bin/flock --no-fork /mnt/test.lock '+command+'\n',text)
            self.assertIn('CPUQuota=250%',text)
            self.assertIn('IOSchedulingClass=idle',text)
    def test_batches(self):
        with mock.patch.object(p,'ctl',return_value='dam-policy@fonts.timer loaded active waiting\n'),mock.patch('dam.policy.maintain') as fn:
            p.run_batch('theme')
            fn.assert_called_once_with('fonts')
    def test_stagger(self):
        files=dict(p.configs())
        self.assertEqual(files['dam-keyboards.timer'],p.timer(15,'30min'))
        self.assertEqual(files['dam-caps.timer'],p.timer(50,'15min'))
        self.assertIn('dam-batch@theme.service',files['dam-policy@theme.timer'])
        self.assertEqual(files['dam-policy@fonts.timer'],files['dam-policy@theme.timer'])
        self.assertNotIn('dam-window.service',files)
    def test_independent_greeter(self):
        from dam import system
        self.assertNotIn('greeter-us',system.TASKS)
        with mock.patch.object(Path,'read_text',return_value='[default_session]\ncommand="cosmic-greeter-start"'), mock.patch.object(p.subprocess,'run') as run:
            p.check_login()
            run.assert_not_called()
        with mock.patch.object(Path,'read_text',return_value=f'[default_session]\ncommand="{p.GREETER}/start"'), mock.patch.object(Path,'is_file',return_value=True), mock.patch.object(p.subprocess,'run') as run:
            p.check_login()
            run.assert_called_once_with([p.GREETER/'dam-greeter','--check'],check=True,timeout=5)

    def test_panel_maintenance(self):
        from dam import system
        unit = 'cosmic-local-build@panel'
        self.assertNotIn('panel',system.TASKS)
        self.assertNotIn(unit, p.BUILD)

    def test_read_only(self):
        with tempfile.TemporaryDirectory() as td, mock.patch.object(p,'HOME',Path(td)):
            root=p.HOME/'sync'
            (root/'target').mkdir(parents=True)
            db=p.HOME/'.SynologyDrive/data/db/sys.sqlite'
            db.parent.mkdir(parents=True)
            with sqlite3.connect(db) as c:
                c.execute('create table session_table(sync_folder)')
                c.execute('insert into session_table values (?)',(str(root),))
            orig=db.read_bytes()
            self.assertIn('target=1',p.sync_check())
            self.assertEqual(orig,db.read_bytes())
