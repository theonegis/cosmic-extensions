"""Verify real PATH selection and recovery without sending any keyboard events."""
import os
import signal
import subprocess
import time
from pathlib import Path
from gi.repository import GLib

home = Path.home()
assert home.parent == Path('/tmp') and home.name.startswith('dam-native-test-')
assert os.environ['DBUS_SYSTEM_BUS_ADDRESS'] == os.environ['DBUS_SESSION_BUS_ADDRESS']
assert not Path('/run/dbus/system_bus_socket').exists()
import login1 as mock
# Optional console cleanup must never be a prerequisite for the real locker.
mock.deny_shutdown_delay=True

log = home/'session.log'
def wait(condition, seconds=6):
    deadline = time.monotonic()+seconds
    while time.monotonic() < deadline:
        GLib.MainContext.default().iteration(False)
        assert session.poll() is None
        if condition():
            return
        time.sleep(.004)
    raise AssertionError((mock.owners, mock.hints, mock.requests))

def comm(pid):
    return Path(f'/proc/{pid}/comm').read_text().strip()

def trace():
    return log.read_text(errors='replace')

with log.open('w') as output:
    session = subprocess.Popen(['/usr/bin/cosmic-session','/usr/bin/cosmic-comp','--no-xwayland'],
        start_new_session=True, stdout=output, stderr=output,
        env=dict(os.environ, PATH=str(home/'.local/bin'), WAYLAND_DEBUG='client', RUST_LOG='info'))
try:
    wait(lambda: mock.owners)
    dam, = mock.owners
    assert comm(dam)=='dam-greeter', (dam,comm(dam))
    assert int(Path(f'/proc/{dam}/stat').read_text().split()[3])==session.pid
    assert mock.held(mock.pipes[0])
    print("PASS COSMIC selected DAM and acquired the sleep inhibitor")
    mock.sleeping=True
    mock.bus.emit_signal(None,mock.mgr,mock.name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(True,)))
    wait(lambda:mock.hints==[True])
    assert not mock.held(mock.pipes[0])
    mock.sleeping=False
    mock.bus.emit_signal(None,mock.mgr,mock.name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(False,)))
    wait(lambda:'.ack_configure(' in trace() and '.locked()' in trace())
    assert '.unlock_and_destroy()' not in trace()
    print("PASS release locked on simulated sleep and remained locked on resume")
    os.kill(dam,signal.SIGKILL)
    wait(lambda:len(mock.owners)>=2)
    stock = mock.owners[-1]
    assert comm(stock)=='cosmic-greeter'
    wait(lambda:mock.requests==['test'] and trace().count('.locked()')==2,12)
    wait(lambda: sum('ext_session_lock_surface_v1#' in line and '.ack_configure(' in line
                     for line in trace().splitlines()) >= 2)
    assert '.unlock_and_destroy()' not in trace()
    assert mock.hints==[True] and mock.owners==[dam, stock]
    print('PASS session restarted stock locker, lock reissued and accepted without an unlock')
except BaseException:
    for line in trace().splitlines():
        if any(k in line for k in ['panic','login1:', 'ext_session_lock_v1#', 'ERROR','WARN','回退','锁屏']):
            print(line[:280])
    raise
finally:
    os.killpg(session.pid,signal.SIGTERM)
    session.wait(timeout=4)
