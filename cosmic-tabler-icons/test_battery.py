import unittest
from pathlib import Path
import subprocess
import tempfile


class Charging(unittest.TestCase):
    def test_icon_tracks_state(self):
        from battery import INDICATOR
        with tempfile.TemporaryDirectory() as d:
            src = Path(d)/'check.rs'
            src.write_text('''
enum BatteryState { Unknown, Charging, Discharging, FullyCharged, PendingCharge, PendingDischarge }
fn test(state: Option<BatteryState>) -> bool {
''' + INDICATOR + '''
}
fn main() {
    use BatteryState::*;
    assert!(test(Some(Charging)));
    for s in [None,Some(Unknown),Some(Discharging),Some(FullyCharged),Some(PendingCharge),Some(PendingDischarge)] {
        assert!(!test(s));
    }
}''')
            subprocess.run(['rustc',src,'-o',Path(d)/'test'],check=True)
            subprocess.run([Path(d)/'test'],check=True)

    def test_upstream_replacement_does_not_touch_vendor(self):
        import battery
        source='let charging = actual_state();'
        self.assertEqual(battery.adapt(source),source)

    def test_unknown_dependency_is_untouched(self):
        import battery
        import contextlib
        with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(tmp):
            crate = Path('vendor/cosmic-settings-upower-subscription')
            (crate/'src').mkdir(parents=True)
            (crate/'src/lib.rs').write_text('unexpected')
            (crate/'.cargo-checksum.json').write_text('{"files":{"src/lib.rs":"old"}}')
            with self.assertRaisesRegex(ValueError,'checksum'):
                battery.adapt('let charging = if on_battery { "" } else { "charging-" };')
            self.assertEqual((crate/'src/lib.rs').read_text(),'unexpected')
