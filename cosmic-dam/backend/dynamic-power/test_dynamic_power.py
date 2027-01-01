import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import dynamic_power as d


class PolicyTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.profile = "balanced"
        self.policy = d.Policy(self, self.root / "boost")

    def current(self):
        return self.profile

    def switch(self, expected, target):
        self.assertEqual(expected, self.profile)
        self.profile = target
        return True

    def repeat(self, count, load=0.7, ac=True, now=0):
        for _ in range(count):
            self.policy.observe(self.profile, now)
            self.policy.sample(ac, load, now)

    def test_hysteresis(self):
        self.repeat(2)
        self.repeat(1, 0.3)
        self.repeat(2)
        self.assertEqual(self.profile, "balanced")
        self.repeat(1)
        self.assertEqual(self.profile, "performance")
        self.repeat(11, 0.1)
        self.repeat(1, 0.3)
        self.repeat(11, 0.1)
        self.assertEqual(self.profile, "performance")
        self.repeat(1, 0)
        self.assertEqual(self.profile, "balanced")

    def test_battery(self):
        self.repeat(3)
        self.repeat(1, ac=False)
        self.assertEqual(self.profile, "balanced")
        self.repeat(20, ac=False)
        self.assertEqual(self.profile, "balanced")

    def test_manual(self):
        self.repeat(3)
        self.profile = "balanced"
        self.repeat(10)
        self.assertEqual(self.profile, "balanced")
        self.repeat(3, now=301)
        self.assertEqual(self.profile, "performance")
        self.profile = "power-saver"
        self.repeat(10, now=1000)
        self.policy.release()
        self.assertEqual(self.profile, "power-saver")

    def test_manual_performance(self):
        self.profile = "performance"
        self.repeat(15, 0, ac=False)
        self.policy.release()
        self.assertEqual(self.profile, "performance")

    def test_cleanup(self):
        self.repeat(3)
        d.Policy(self, self.policy.marker).release()
        self.assertEqual(self.profile, "balanced")
        self.assertFalse(self.policy.marker.exists())

    def test_brightness(self):
        screen = self.root / "backlight" / "panel"
        screen.mkdir(parents=True)
        (screen / "max_brightness").write_text("552")
        (screen / "brightness").write_text("166")
        self.assertTrue(d.safe_brightness(self.root))
        (screen / "brightness").write_text("221")
        self.assertFalse(d.safe_brightness(self.root))

    def test_mains(self):
        self.assertFalse(d.on_ac(self.root))
        ac = self.root / "AC"
        ac.mkdir()
        (ac / "type").write_text("Mains")
        (ac / "online").write_text("0")
        self.assertFalse(d.on_ac(self.root))
        (ac / "online").write_text("1")
        self.assertTrue(d.on_ac(self.root))

    def test_ticks(self):
        self.assertEqual(d.utilization((100, 40), (200, 90)), .5)
        self.assertIsNone(d.utilization((100, 40), (99, 39)))

    def test_recheck_before_write(self):
        with patch("dynamic_power.dbus.SystemBus"), patch("dynamic_power.dbus.Interface"):
            profiles = d.Profiles()
        for state in [
            {"ActiveProfile": "power-saver"},
            {"ActiveProfile": "balanced", "ActiveProfileHolds": [1]},
            {"ActiveProfile": "balanced", "PerformanceInhibited": "lap"},
        ]:
            profiles.props.GetAll.return_value = state
            self.assertFalse(profiles.switch("balanced", "performance"))
        profiles.props.Set.assert_not_called()

    def test_idle_and_manual_profiles_do_not_sample(self):
        driver = d.Driver(self.policy)
        self.policy.observe("balanced", 0)
        self.assertIsNone(driver.plan(0))
        driver.ac = True
        self.assertEqual(driver.plan(0), ("sample", 5))
        driver.blocked = True
        self.assertIsNone(driver.plan(0))
        driver.blocked = False
        self.policy.observe("performance", 10)
        self.assertIsNone(driver.plan(12))
        self.policy.observe("balanced", 15)
        self.assertEqual(driver.plan(20), ("resume", 295))
        self.assertEqual(driver.plan(315), ("sample", 5))

    def test_events_release_owned_boost_and_restart_sampling(self):
        from unittest.mock import Mock
        self.props = Mock()
        self.props.GetAll.side_effect = lambda *a, **k: {"ActiveProfile": self.profile}
        driver = d.Driver(self.policy)
        self.repeat(3)
        with patch.object(d, "on_ac", return_value=False) as mains, \
                patch.object(d, "cpu_ticks", return_value=(100, 10)) as ticks:
            driver.properties(d.UPOWER, {"OnBattery": True}, [])
            self.assertEqual(self.profile, "balanced")
            self.assertIsNone(driver.timer)
            ticks.assert_not_called()
            mains.return_value = True
            driver.properties(d.UPOWER+".Device", {"Online": True}, [])
            self.assertIsNotNone(driver.timer)
            driver.properties(d.UPOWER+".Device", {"Percentage": 75}, [])
            ticks.assert_called_once()
            self.profile = "power-saver"
            driver.properties(d.INTERFACE, {"ActiveProfile":self.profile}, [])
            self.assertIsNone(driver.timer)
            driver.properties(d.UPOWER, {}, ["OnBattery"])
            self.assertEqual(self.profile, "power-saver")

    def test_cpu_timer_uses_only_cpu_ticks_and_stops_on_suspend(self):
        from unittest.mock import Mock
        self.props = Mock()
        self.props.GetAll.return_value = {"ActiveProfile": "balanced"}
        driver = d.Driver(self.policy)
        with patch.object(d, "on_ac", return_value=True) as power, patch.object(
                d, "cpu_ticks", side_effect=[(100, 50), (200, 70), (300, 90)]) as ticks:
            driver.sync()
            self.assertEqual(driver.fire(), d.GLib.SOURCE_CONTINUE)
            self.assertEqual(self.policy.count, 1)
            self.props.GetAll.assert_called_once()
            power.assert_called_once()
            driver.sleep(True)
            driver.sync()
            self.assertIsNone(driver.timer)
            self.assertEqual(ticks.call_count, 2)
            driver.sleep(False)
            self.assertEqual(self.policy.count, 0)
            self.assertEqual(driver.old, (300, 90))
            driver.stop_timer()

    def test_failed_release_on_battery_only_rechecks_safety(self):
        from unittest.mock import Mock
        self.repeat(3)
        self.props = Mock()
        self.props.GetAll.return_value = {"ActiveProfile": "performance"}
        driver = d.Driver(self.policy)
        with patch.object(d, "on_ac", return_value=False), patch.object(d, "cpu_ticks") as ticks:
            with patch.object(self, "switch", return_value=False):
                driver.sync()
                self.assertEqual(driver.mode, "release")
            driver.sync()
            self.assertIsNone(driver.timer)
            self.assertEqual(self.profile, "balanced")
            ticks.assert_not_called()
