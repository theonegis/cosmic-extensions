"""Run via ONLY_ISLAND=1 cosmic-shell-kit/tests/nested.sh on a private desktop."""
from pathlib import Path
import os
import sqlite3
import subprocess
import sys
import time
from PIL import ImageGrab, ImageChops, Image

home = Path.home()
assert home.parent == Path('/tmp') and home.name.startswith('dam-shell-test-')
assert Path(os.environ['XDG_RUNTIME_DIR']) == home/'run'
assert Path(os.environ['XDG_CONFIG_HOME']) == home/'.config'
assert (home/'run'/os.environ['WAYLAND_DISPLAY']).parent == home/'run'
assert os.environ['DBUS_SESSION_BUS_ADDRESS'].startswith('unix:path=/tmp/')
log = Path('cosmic-shell-kit/build')
if 'player' in sys.argv:
    import dbus.service
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    interface = 'org.mpris.MediaPlayer2.Player'

    art = home/'Cover art.png'
    Image.new('RGB', (128, 96), (218, 74, 72)).save(art)

    class Player(dbus.service.Object):
        position = 45_000_000
        playing = False

        @dbus.service.signal('org.freedesktop.DBus.Properties', signature='sa{sv}as')
        def PropertiesChanged(self, name, changed, invalidated):
            pass

        @dbus.service.method('org.freedesktop.DBus.Properties', in_signature='s', out_signature='a{sv}')
        def GetAll(self, name):
            return dict(PlaybackStatus='Playing' if self.playing else 'Paused',
                        CanGoPrevious=True, CanPlay=True, CanPause=True, CanGoNext=True,
                        Position=dbus.Int64(self.position), Rate=1.0, CanSeek=True,
                        Metadata=dbus.Dictionary({'xesam:title': 'Ocean Light',
                          'mpris:artUrl': art.as_uri(), 'mpris:length': dbus.Int64(180_000_000),
                          'mpris:trackid': dbus.ObjectPath('/test/track1'),
                          'xesam:artist': dbus.Array(['岛屿电台'], signature='s')}, signature='sv'))

        @dbus.service.signal(interface, signature='x')
        def Seeked(self, position):
            pass

        @dbus.service.method(interface, in_signature='ox')
        def SetPosition(self, track, target):
            self.position = int(target)
            with (home/'seeks').open('a') as out:
                print(track, target, file=out)
            self.Seeked(target)

        @dbus.service.method(interface)
        def PlayPause(self):
            self.playing = not self.playing
            self.PropertiesChanged(interface, {'PlaybackStatus': 'Playing' if self.playing else 'Paused'}, [])
            (home/'toggle').touch()

        @dbus.service.method(interface)
        def Next(self):
            (home/'next').touch()

        @dbus.service.method(interface)
        def Previous(self):
            (home/'previous').touch()

    name = dbus.service.BusName('org.mpris.MediaPlayer2.IslandTest', bus)
    player = Player(name, '/org/mpris/MediaPlayer2')
    GLib.MainLoop().run()
    sys.exit()

config = home/'.config/cosmic-desktop-widgets'
config.mkdir(parents=True)
(config/'visible.json').write_text('[false,false,false,false,true]')
(config/'layout.json').write_text('[{"x":0,"y":0},{"x":0,"y":0},{"x":0,"y":0},{"x":0,"y":0},{"x":342,"y":100}]')
dbdir = home/'.local/share/com.follow.clash'
dbdir.mkdir(parents=True)
with sqlite3.connect(dbdir/'usage.sqlite') as db:
    db.execute('CREATE TABLE usage_hours(day,direct,up,down)')
    db.execute('INSERT INTO usage_hours VALUES(?,0,42000000,1500000000)', (int(time.strftime('%Y%m%d')),))
driver = ['python3','cosmic-shell-kit/tests/overview.py']

def click(x, y, ex=None, ey=None):
    subprocess.run([*driver, *map(str, [x, y, ex or x, ey or y])], check=True)

def frames(*args):
    boxes = []
    with subprocess.Popen([*driver, *map(str, args)]) as action:
        until = time.monotonic() + 1.25
        while time.monotonic() < until:
            im = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
            diff = ImageChops.difference(base, im)
            box = diff.getbbox()
            assert box, "blank frame"
            l,t,r,b = box
            # Expansion keeps its top edge and center stable. A buffer at
            # the previous size would produce a visible jump or square corners.
            if args[0] == 'hover':
                assert t == 100 or t == 172, box
                assert abs((l+r) - (960 if t == 100 else 1240)) <= 1, box
            for x in (l, r-5):
                for y in (t, b-5):
                    assert not diff.crop((x,y,x+5,y+5)).getbbox(), (args,box,x,y)
            if not boxes or box != boxes[-1]:
                boxes.append(box)
            time.sleep(.01)
        assert action.wait() == 0
    print(args, len(boxes), "positions", boxes[0], "→", boxes[-1])
    return boxes

def snap(name):
    time.sleep(.85)
    im = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    im.save(log/f'island-{name}.png')
    return ImageChops.difference(base, im).getbbox()

wall = subprocess.Popen([*driver, 'wallpaper'], env=dict(os.environ, NO_AT_BRIDGE='1'))
player = subprocess.Popen([sys.executable, __file__, 'player'])
(home/'Desktop').mkdir()
icons = subprocess.Popen(['cosmic-overlays/target/release/cosmic-overlays', 'desktop'])
try:
    time.sleep(1)
    base = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    with subprocess.Popen(['cosmic-desktop-widgets/target/release/cosmic-desktop-widgets'],
                          env=dict(os.environ, DBUS_SYSTEM_BUS_ADDRESS='unix:path=/nonexistent'),
                          stderr=open(log/'island.log','w')) as app:
        try:
            time.sleep(1)
            first = snap('clock')
            assert first == (342, 100, 618, 156), first
            assert icons.poll() is None
            import dbus
            remote = dbus.Interface(dbus.SessionBus().get_object(
                'org.mpris.MediaPlayer2.IslandTest', '/org/mpris/MediaPlayer2'),
                'org.mpris.MediaPlayer2.Player')
            remote.PlayPause()
            assert snap('mini') == first
            def same_header(a,b):
                from PIL import Image, ImageStat
                images = [Image.open(log/f'island-{name}.png').crop((355,110,393,146)) for name in (a,b)]
                # Rounding and clock movement affect a few pixels.
                return max(ImageStat.Stat(ImageChops.difference(*images)).mean) < 10
            assert not same_header('clock','mini')
            def check_cover(name, point):
                with Image.open(log/f'island-{name}.png') as im:
                    r,g,b = im.getpixel(point)[:3]
                    assert r > 190 and g < 100 and b < 100, (name,r,g,b)
            check_cover('mini', (375,128))
            (home/'toggle').unlink()
            click(552,128)
            time.sleep(.45)
            assert (home/'toggle').exists()
            (home/'toggle').unlink()
            frames('hover',900,500)
            assert snap('paused') == first
            assert same_header('clock','paused')

            assert len(frames("hover",470,128)) > 2
            expanded = snap('device')
            assert expanded == (260,100,700,454), expanded
            for x, tab in [(625, 'apps'), (421, 'media'), (530, 'clips')]:
                click(x,174)
                if tab == 'apps':
                    # Check the percentage column before a full interval.
                    for attempt in ('cold','warm'):
                        if attempt == 'warm':
                            click(320,174)
                            click(625,174)
                        time.sleep(.30)
                        frame = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
                        frame.save(log/f'island-apps-{attempt}.png')
                        # Three equally spaced rows on each card.
                        for y in (244,272,300,364,392,420):
                            values = frame.crop((614,y-8,672,y+8)).convert('L')
                            low, high = values.getextrema()
                            assert high-low > 75, (attempt,y,low,high)
                    time.sleep(2)
                assert snap(tab) == expanded
                if tab == 'media':
                    check_cover('media', (325,262))
                    click(360,318,580,318)
                    snap('seek')
                    track, target = (home/'seeks').read_text().split()
                    assert track == '/test/track1' and 130_000_000 < int(target) < 150_000_000
                    for button, y in [(410,362), (480,362), (550,362)]:
                        click(button, y)
                    snap('playing')
                    assert all((home/m).exists() for m in ('previous','toggle','next'))
            pref = config/'clipboard-recording.json'
            assert not pref.exists()
            click(470,385)
            snap('enabled')
            assert pref.read_text() == 'true'
            for entry in ['星光测试  ·  sample', 'second entry']:
                subprocess.run(['wl-copy', entry], timeout=3, check=True)
                time.sleep(.3)
            snap('text')
            click(431,316)
            time.sleep(.5)
            assert subprocess.check_output(['wl-paste','-n'],timeout=3).decode()=='星光测试  ·  sample'
            # A second selection forces a real recall instead of checking the original owner.
            png = next(Path('/usr/share/icons/hicolor/48x48/apps').glob('*.png')).read_bytes()
            for mime, payload in [('image/png', png), ('text/uri-list', b'file:///tmp/notes.pdf\r\nfile:///tmp/folder\r\n')]:
                subprocess.run(['wl-copy','--type',mime],input=payload,timeout=3,check=True)
                time.sleep(.45)
                subprocess.run(['wl-copy','another'],timeout=3,check=True)
                time.sleep(.45)
                click(431,316)
                time.sleep(.6)
                assert subprocess.check_output(['wl-paste','-n','--type',mime],timeout=3)==payload, mime
            snap('mixed')
            click(470,128)
            assert snap('header') == expanded
            assert len(frames('hover',802,490)) > 2
            assert snap('closed') == first
            frames('hover',470,128)
            assert snap('reopened') == expanded
            check_cover('reopened', (325,262))
            drag = frames(470,128,610,200)
            moved = snap('expanded-moved')
            assert moved == (400,172,840,526), moved
            assert all((r-l,b-t)==(440,354) for l,t,r,b in drag)
            closing = frames(895,610,895,610)
            assert len(closing) > 2
            assert snap('dismissed') == (482,172,758,228)
            click(895,610)
            assert snap('still-closed') == (482,172,758,228)
            quick = frames('grab',610,200,470,128)
            assert first in quick, quick
            assert all((r-l, b-t) == (276,56) for l,t,r,b in quick[:quick.index(first)])
            frames('hover',895,610)
            assert snap('released') == first
            frames('hover',470,128)
            assert snap('after-drag') == expanded
            # The clear area between the clock and date should show the low
            # frequency wallpaper color, without stripes or painted highlights.
            from PIL import ImageStat
            def tint(name, box):
                x,y = box[:2]
                with Image.open(log/f'island-{name}.png') as im:
                    sample = ImageStat.Stat(im.crop((x+174,y+9,x+248,y+47)))
                assert max(sample.stddev) < 3, (name, sample.stddev)
                return sample.mean
            before = tint('reopened', expanded)
            away = tint('expanded-moved', moved)
            back = tint('after-drag', expanded)
            assert max(abs(a-b) for a,b in zip(before,away)) > 2, (before, away)
            assert max(abs(a-b) for a,b in zip(before,back)) < 1, (before, back)
            frames('hover',895,610)
            assert snap('returned') == first
            player.terminate()
            player.wait()
            assert snap('no-player') == first
            assert same_header('clock','no-player')
            assert app.poll() is None
            print('PASS hover, tabs, media, clipboard, rounded drag and collapse')
        finally:
            app.terminate()

    # Restart the real widget with the same isolated XDG config. Only the
    # preference survives. Compare the body without the clock/player header.
    def clipboard_panel(name):
        snap(name)
        with Image.open(log/f'island-{name}.png') as im:
            return im.crop((280,210,680,430))

    for expected in ('enabled', 'clips'):
        with subprocess.Popen(app.args, stderr=open(log/'island.log','a')) as restarted:
            try:
                time.sleep(1)
                frames('hover',470,128)
                click(530,174)
                panel = clipboard_panel('restored-'+expected)
                with Image.open(log/f'island-{expected}.png') as reference:
                    diff = ImageChops.difference(reference.crop((280,210,680,430)), panel)
                assert max(ImageStat.Stat(diff).mean) < 1, expected
                if expected == 'enabled':
                    for value in ('after restart', 'latest'):
                        subprocess.run(['wl-copy',value],timeout=3,check=True)
                        time.sleep(.4)
                    click(431,316)
                    time.sleep(.5)
                    assert subprocess.check_output(['wl-paste','-n'],timeout=3)==b'after restart'
                    click(550,232)
                    time.sleep(.3)
                    assert pref.read_text() == 'true'
                    click(625,232)
                    time.sleep(.3)
                assert pref.read_text() == 'false'
                frames('hover',895,610)
            finally:
                restarted.terminate()
    print('PASS clipboard preference on/off across restarts, fresh history and capture')
finally:
    icons.terminate()
    wall.terminate()
    player.terminate()
