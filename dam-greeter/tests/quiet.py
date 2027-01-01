"""Run a stub greeter on a PTY. Never start a compositor or contact greetd."""
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import tempfile
import time

root=Path(__file__).resolve().parents[1]
tag='dam-greeter-test-'+str(os.getpid())
with tempfile.TemporaryDirectory() as tmp:
    base=Path(tmp)
    def script(name,src):
        path=base/name
        path.write_text('#!/bin/sh\n'+src)
        path.chmod(0o755)
        return path
    start=(root/'start').read_text().replace('/usr/local/lib/dam-greeter',tmp)
    start=start.replace('/usr/bin/cosmic-comp',tmp+'/comp').replace('/usr/bin/cosmic-greeter','/bin/false').replace('dam-greeter-vt',tag)
    (base/'user').touch()
    (base/'wallpaper.jpg').touch()
    script('dam-greeter','test "$1" = --check')
    script('comp','test -t 0 && test "$GREETD_SOCK" = mock || exit 1\necho normal\necho closing >&2')
    entry=script('start',start)
    master,slave=pty.openpty()
    env={'GREETD_SOCK':'mock'}
    subprocess.run([entry],stdin=slave,stdout=slave,stderr=slave,env=env,timeout=6,check=True)
    assert not select.select([master],[],[],0.1)[0], 'diagnostics leaked to terminal'
    for _ in range(20):
        rows=subprocess.check_output(['journalctl','-b','-t',tag,'-n','2','-o','json','--no-pager'])
        messages={m['MESSAGE']:m['PRIORITY'] for m in map(json.loads,rows.splitlines())}
        if messages=={'normal':'6','closing':'4'}:
            break
        time.sleep(.1)
    else:
        raise AssertionError(messages)
    # An explicit log file or pipe takes precedence over journald.
    result=subprocess.run([entry],stdin=slave,env=env,capture_output=True,timeout=6,check=True)
    assert (result.stdout,result.stderr)==(b'normal\n',b'closing\n')
    os.close(slave)
    os.close(master)
    print('PTY silent, stdin and socket preserved, journal priorities and capture OK')
