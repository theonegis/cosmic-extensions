"""Patch panel views and batch Wi-Fi scan events. Preserve popup icon lookup."""
from pathlib import Path
import os
os.chdir(Path(__file__).resolve().parent/'build/cosmic-applets-src')

for app, file, args in [
    ('audio','lib',['self.output_icon_name()','GO_BACK','GO_NEXT','if play { PLAY } else { PAUSE }']),
    ('tiling','window',['if self.autotiled { ON } else { OFF }']),
    ('bluetooth','app',['&self.icon_name']),
    ('notifications','lib',['&self.icon_name']),
    ('power','lib',['&self.icon_name']),
    ('network','app',['&self.icon_name']),
    ('battery','app',[]),
    ('button','lib',[]),
]:
    crate='cosmic-panel-button' if app=='button' else 'cosmic-applet-'+app
    path=Path(crate)/'src'/(file+'.rs')
    original=Path('../before')/path
    original.parent.mkdir(exist_ok=True,parents=True)
    if not original.exists(): original.write_bytes(path.read_bytes())
    s=original.read_text()
    def replace(a,b):
        global s
        if s.count(a)!=1: raise ValueError((app,a))
        s=s.replace(a,b)
    for arg in args:
        replace(f'.icon_button({arg})',f'.icon_button_from_handle(topbar_icon({arg}))')
    if app=='battery':
        import battery
        s=battery.adapt(s)
        replace('icon::from_name(self.panel_icon_name())','cosmic::widget::icon(topbar_icon(self.panel_icon_name()))')
    if app=='button':
        replace('entry.icon().map(|x| icon::from_name(x).handle())','entry.icon().map(topbar_icon)')
    if app=='network':
        # Cluster signal events from one scan without delaying real connection changes.
        replace('    // NM state\n    nm_state: MyNetworkState,',
                '    // NM state\n    scan_pending: bool,\n    nm_state: MyNetworkState,')
        replace('    NetworkEvent(NetworkEvent),',
                '    NetworkEvent(NetworkEvent),\n    ScanReady,')
        replace('            Message::NetworkEvent(event) => {', '''            Message::NetworkEvent(NetworkEvent::AccessPointsChanged) => {
                if self.scan_pending {
                    return Task::none();
                }
                self.scan_pending = true;
                return cosmic::task::future(async {
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    Message::ScanReady
                }).map(cosmic::Action::App);
            }
            Message::ScanReady => {
                self.scan_pending = false;
                return snapshot_task().map(cosmic::Action::App);
            }
            Message::NetworkEvent(event) => {''')
        # Only snapshots share this connection. Authentication and actions keep their own.
        replace('''fn snapshot_task() -> Task<Message> {
    cosmic::task::future(async move {
        let nm = match NmrsManager::new().await {
            Ok(nm) => nm,
            Err(e) => return Message::Error(format!("nmrs init: {e}")),
        };

        match nm.snapshot().await {
            Ok(snapshot) => Message::Snapshot(snapshot_to_applet(snapshot)),
            Err(e) => Message::Error(format!("snapshot: {e}")),
        }
    })
}''', '''fn snapshot_task() -> Task<Message> {
    static CLIENT: tokio::sync::Mutex<Option<NmrsManager>> = tokio::sync::Mutex::const_new(None);
    cosmic::task::future(async move {
        let mut slot = CLIENT.lock().await;
        let nm = match slot.take() {
            Some(nm) => nm,
            None => match NmrsManager::new().await {
                Ok(nm) => nm,
                Err(e) => return Message::Error(format!("nmrs init: {e}")),
            },
        };
        match nm.snapshot().await {
            Ok(snapshot) => {
                *slot = Some(nm);
                Message::Snapshot(snapshot_to_applet(snapshot))
            }
            Err(e) => Message::Error(format!("snapshot: {e}")),
        }
    })
}''')
        start=s.index(') => match self.nm_state.nm_state.connectivity {',s.index('ActiveConnectionInfo::WiFi { strength, .. }',s.index('self.icon_name = self')))
        end=s.index('(_, ActiveConnectionInfo::Wired',start)
        assert 'wifi_icon(*strength)' in s[start:end]
        s=s[:start]+') => wifi_icon(*strength),\n                    '+s[end:]
    path.write_text(s+'\ninclude!("../../../tabler.rs");\n')
