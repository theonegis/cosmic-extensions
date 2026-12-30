"""User-session startup and fast shortcut activation for the two overlays."""
from pathlib import Path
import subprocess


class Service:
    def __init__(self, name, script, app_id):
        self.unit = name + '.service'
        self.path = Path.home() / '.config/systemd/user' / self.unit
        # An app opened from search may outlive the overlay when it is updated.
        self.data = f"""[Unit]
Description=Resident {name} overlay
After=graphical-session-pre.target
PartOf=graphical-session.target
ConditionEnvironment=WAYLAND_DISPLAY

[Service]
Type=dbus
BusName={app_id}
ExecStart=/usr/bin/python3 -B -s %h/.local/lib/{name}/{script} --gapplication-service
Restart=on-failure
RestartSec=2
KillMode=process

[Install]
WantedBy=graphical-session.target
""".encode()
        self.wrapper = f'''#!/bin/sh
unset WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_PANEL_NAME COSMIC_TABLER_MANAGED
activate() {{
    set -- Activate 'a{{sv}}' 0
    if [ "{name}" = cosmic-search-light ] && [ "${{COSMIC_SEARCH_LIGHT_BLUR:-}}" = 0 ]; then
        set -- ActivateAction 'sava{{sv}}' plain 0 0
    fi
    /usr/bin/busctl --user --auto-start=no --timeout=5 call {app_id} /{app_id.replace('.', '/')} org.freedesktop.Application "$@"
}}
activate 2>/dev/null && exit 0
# A service can be missing during login or immediately after a crash.
/usr/bin/systemctl --user start {self.unit} 2>/dev/null && activate && exit 0
exec /usr/bin/python3 -B -s "$HOME/.local/lib/{name}/{script}"
'''.encode()

    def check(self):
        if self.path.is_symlink() or (self.path.exists() and self.path.read_bytes() != self.data):
            raise ValueError(f'保留已有的自定义服务 {self.path}')

    def systemctl(self, *args):
        subprocess.run(['systemctl', '--user', *args], check=True)

    def verify(self):
        self.check()
        if not self.path.is_file():
            raise ValueError(f'缺少 {self.path}')
        for action in ('is-enabled', 'is-active'):
            self.systemctl(action, '--quiet', self.unit)

    def configure(self, put, restore):
        self.check()
        if restore:
            if self.path.exists():
                self.systemctl('disable', '--now', self.unit)
                self.path.unlink()
                self.systemctl('daemon-reload')
        else:
            put(self.path, self.data, 0o644)
            self.systemctl('daemon-reload')
            self.systemctl('enable', self.unit)
            self.systemctl('restart', self.unit)
            self.verify()
