#!/usr/bin/python3
"""AC-only automatic performance mode for COSMIC and system76-power."""
import os
from pathlib import Path
import sys
import time

import dbus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

UPOWER = "org.freedesktop.UPower"

INTERFACE = "org.freedesktop.UPower.PowerProfiles"
OBJECT = "/org/freedesktop/UPower/PowerProfiles"
INTERVAL = 5
HIGH, LOW = 0.40, 0.20
UP, DOWN = 3, 12
MANUAL_PAUSE = 300


def on_ac(supplies=Path("/sys/class/power_supply")):
    # Require positive evidence of mains power. A full battery may not be charging.
    for supply in supplies.iterdir():
        try:
            if (supply / "type").read_text().strip() in {"Mains", "USB_PD"}:
                if (supply / "online").read_text().strip() == "1":
                    return True
        except OSError:
            continue
    return False


def safe_brightness(root=Path("/sys/class")):
    # system76-power's Balanced profile can dim screens and keyboard LEDs.
    for folder, pattern, limit in [("backlight", "*", 40), ("leds", "*kbd_backlight*", 50)]:
        for device in (root / folder).glob(pattern):
            try:
                maximum = int((device / "max_brightness").read_text())
                current = int((device / "brightness").read_text())
            except (ValueError, OSError):
                return False
            if maximum <= 0 or current > maximum * limit // 100:
                return False
    return True


def cpu_ticks():
    with open("/proc/stat") as stats:
        # guest times are already part of user and nice. Don't count iowait as work.
        fields = list(map(int, stats.readline().split()[1:9]))
    return sum(fields), fields[3] + fields[4]


def utilization(old, new):
    total = new[0] - old[0]
    idle = new[1] - old[1]
    return 1 - idle / total if 0 <= idle <= total and total > 0 else None


class Profiles:
    def __init__(self):
        self.bus = dbus.SystemBus()
        obj = self.bus.get_object(INTERFACE, OBJECT, introspect=False)
        self.props = dbus.Interface(obj, dbus.PROPERTIES_IFACE)
        self.dim_blocked = False

    def current(self):
        return str(self.props.Get(INTERFACE, "ActiveProfile", timeout=3))

    def switch(self, expected, target):
        # Recheck immediately before a write, including any visible app holds.
        state = self.props.GetAll(INTERFACE, timeout=3)
        if state["ActiveProfile"] != expected or state.get("ActiveProfileHolds"):
            return False
        if target == "performance" and (state.get("PerformanceInhibited") or not on_ac()):
            return False
        if not safe_brightness():
            if not self.dim_blocked:
                print("Paused to preserve backlight brightness")
            self.dim_blocked = True
            return False
        self.dim_blocked = False
        self.props.Set(INTERFACE, "ActiveProfile", dbus.String(target, variant_level=1), timeout=5)
        if self.current() != target:
            raise RuntimeError("Power profile change was not applied")
        print(f"{expected} -> {target}")
        return True


class Policy:
    def __init__(self, profiles, marker):
        self.profiles = profiles
        self.marker = marker
        self.previous = None
        self.resume = 0
        self.count = 0

    def release(self):
        if self.marker.exists():
            if self.profiles.current() != "performance" or self.profiles.switch("performance", "balanced"):
                self.marker.unlink()
                self.previous = "balanced"
                self.count = 0

    def observe(self, current, now):
        if self.previous is not None and current != self.previous:
            self.marker.unlink(missing_ok=True)
            self.resume = now + MANUAL_PAUSE
            self.count = 0
            print(f"External profile change to {current}, pausing automatic boosts")
        self.previous = current

    def sample(self, ac, load, now):
        if self.marker.exists():
            self.count = self.count + 1 if load is not None and load <= LOW else 0
            if not ac or self.count >= DOWN:
                self.release()
        elif self.previous == "balanced" and ac and now >= self.resume and load is not None and load >= HIGH:
            self.count += 1
            if self.count >= UP:
                self.count = 0
                # ExecStopPost can recover a boost even after abnormal termination.
                if self.profiles.switch("balanced", "performance"):
                    self.marker.touch()
                    self.previous = "performance"
        else:
            self.count = 0


class Driver:
    """Only a sustained-load decision needs a periodic CPU sample."""

    def __init__(self, policy):
        self.policy = policy
        self.timer = None
        self.mode = None
        self.old = None
        self.ac = False
        self.blocked = False
        self.loop = GLib.MainLoop()
        self.failure = None
        self.sleeping = False

    def watch(self):
        bus = self.policy.profiles.bus
        for name in (UPOWER, INTERFACE):
            bus.add_signal_receiver(self.properties, "PropertiesChanged",
                                    dbus.PROPERTIES_IFACE, bus_name=name)
            bus.add_signal_receiver(self.sync, "NameOwnerChanged", dbus.BUS_DAEMON_IFACE,
                                    bus_name=dbus.BUS_DAEMON_NAME, arg0=name)
        for event in ("DeviceAdded", "DeviceRemoved"):
            bus.add_signal_receiver(self.sync, event, UPOWER, bus_name=UPOWER)
        bus.add_signal_receiver(self.sleep, "PrepareForSleep", "org.freedesktop.login1.Manager",
                                bus_name="org.freedesktop.login1")
        self.sync()

    def sleep(self, sleeping):
        self.sleeping = sleeping
        self.stop_timer()
        if not sleeping:
            self.sync()

    def properties(self, interface, changed, invalid):
        keys = set(changed).union(invalid)
        if interface == INTERFACE and keys.intersection(
                ("ActiveProfile", "ActiveProfileHolds", "PerformanceInhibited")):
            # A rapid manual round trip can precede the next GetAll reply.
            if "ActiveProfile" in changed:
                self.policy.observe(str(changed["ActiveProfile"]), time.monotonic())
            self.sync()
        elif interface in (UPOWER, UPOWER+".Device") and keys.intersection(("Online", "OnBattery")):
            self.sync()

    def stop_timer(self):
        if self.timer is not None:
            GLib.source_remove(self.timer)
        self.timer = self.mode = self.old = None
        self.policy.count = 0

    def plan(self, now):
        policy = self.policy
        if policy.marker.exists():
            return ("sample", INTERVAL) if self.ac else ("release", INTERVAL)
        if not self.ac or self.blocked or policy.previous != "balanced":
            return None
        if now < policy.resume:
            return ("resume", policy.resume - now)
        return ("sample", INTERVAL)

    def schedule(self):
        action = self.plan(time.monotonic())
        if action and action[0] == self.mode:
            return
        self.stop_timer()
        if action:
            self.mode, delay = action
            if self.mode == "sample":
                self.old = cpu_ticks()
            self.timer = GLib.timeout_add(max(1, int(delay * 1000)), self.fire)

    def sync(self, *_):
        if self.sleeping:
            return
        try:
            state = self.policy.profiles.props.GetAll(INTERFACE, timeout=3)
            self.policy.observe(str(state["ActiveProfile"]), time.monotonic())
            self.blocked = bool(state.get("ActiveProfileHolds") or state.get("PerformanceInhibited"))
            self.ac = on_ac()
            if not self.ac:
                self.policy.release()
            self.schedule()
        except (dbus.DBusException, KeyError, OSError) as error:
            # Never continue sampling stale state after a bus disconnect.
            self.stop_timer()
            print(f"Waiting for power service: {error}")
            self.timer = GLib.timeout_add_seconds(INTERVAL, self.fire)

    def fire(self):
        if self.mode != "sample":
            self.timer = self.mode = None
            self.sync()
            return GLib.SOURCE_REMOVE
        try:
            new = cpu_ticks()
            self.policy.sample(self.ac, utilization(self.old, new), time.monotonic())
            self.old = new
            return GLib.SOURCE_CONTINUE
        except (OSError, dbus.DBusException, RuntimeError) as error:
            self.failure = error
            self.loop.quit()
        return GLib.SOURCE_REMOVE

    def run(self):
        self.watch()
        self.loop.run()
        if self.failure:
            raise self.failure


def main():
    DBusGMainLoop(set_as_default=True)
    profiles = Profiles()
    if sys.argv[1:] == ["profile"]:
        print(profiles.current())
        return
    if sys.argv[1:] in (["balanced"], ["performance"]):
        target = sys.argv[1]
        source = "balanced" if target == "performance" else "performance"
        if profiles.current() != target and not profiles.switch(source, target):
            sys.exit("Profile unchanged. Check brightness, AC power and manual profile selection.")
        return

    policy = Policy(profiles, Path(os.environ["RUNTIME_DIRECTORY"]) / "boost")
    if sys.argv[1:] == ["release"]:
        policy.release()
        return
    if sys.argv[1:]:
        sys.exit("Invalid argument")
    Driver(policy).run()


if __name__ == "__main__":
    main()
