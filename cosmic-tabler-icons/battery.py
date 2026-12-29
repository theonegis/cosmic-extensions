"""Keep AC presence separate from actual charging in the battery applet."""
from pathlib import Path
import hashlib
import json

INDICATOR = 'matches!(state, Some(BatteryState::Charging))'


def once(text, old, new):
    if text.count(old) != 1:
        raise ValueError('Unrecognized battery subscription: '+old)
    return text.replace(old,new)


def adapt(text):
    old = 'let charging = if on_battery { "" } else { "charging-" };'
    if old not in text:
        # An upstream change to the charging decision takes precedence.
        return text
    crate = Path('vendor/cosmic-settings-upower-subscription')
    source = crate/'src/lib.rs'
    checksum = crate/'.cargo-checksum.json'
    index = json.loads(checksum.read_text())
    raw = source.read_bytes()
    if hashlib.sha256(raw).hexdigest() != index['files']['src/lib.rs']:
        raise ValueError('UPower source checksum mismatch')
    code = raw.decode()
    field = 'on_battery: bool,'
    text = once(text,field,field+'\n    charging_now: bool,')
    text = once(text,'                    on_battery,','                    on_battery, charging_now,')
    text = once(text,'self.update_battery(percent, on_battery);',
                'self.charging_now = charging_now;\n                    self.update_battery(percent, on_battery);')
    text = once(text,old,'let charging = if self.charging_now && !on_battery { "charging-" } else { "" };')
    if 'charging_now: bool,' not in code:
        code = once(code,field,field+'\n            charging_now: bool,')
        stream = 'device.receive_percentage_changed()'
        code = once(code,stream,'device.receive_state_changed().await.map(|_| ()),\n            '+stream)
        code = once(code,'on_battery: upower','''charging_now: {
                    use upower_zbus::BatteryState;
                    let state = device.cached_state().ok().flatten();
                    '''+INDICATOR+'''
                },
                on_battery: upower''')
        source.write_text(code)
        index['files']['src/lib.rs'] = hashlib.sha256(source.read_bytes()).hexdigest()
        checksum.write_text(json.dumps(index,separators=(',',':')))
    elif INDICATOR not in code:
        raise ValueError('Ambiguous charging state')
    return text
