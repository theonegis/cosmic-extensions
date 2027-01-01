"""Run only in nested.sh, with a private compositor and session bus."""
import os, socket, subprocess, time
from pathlib import Path
from gi.repository import Gio, GLib
from PIL import ImageGrab,ImageChops

root=Path(__file__).resolve().parents[1]
assert Path.home().parent == Path('/tmp') and Path.home().name.startswith('dam-shell-test-')
assert os.environ['XDG_RUNTIME_DIR']==str(Path.home()/'run')
config=Path(os.environ['XDG_CONFIG_HOME'])/'cosmic'
folder=config/'com.system76.CosmicNotifications/v1'
folder.mkdir(exist_ok=True,parents=True)
panel=config/'com.system76.CosmicPanel.Panel/v1'
panel.mkdir(exist_ok=True,parents=True)
(panel/'plugins_wings').write_text('Some(([],["local.Tabler.TopbarNotifications"]))')
(panel/'anchor').write_text('Top')
variant=GLib.Variant
session=Gio.bus_get_sync(Gio.BusType.SESSION)
name='org.freedesktop.Notifications'
path='/org/freedesktop/Notifications'
applet='com.system76.NotificationsApplet'
apath='/com/system76/NotificationsApplet'
def connect(fd):
    stream=Gio.Socket.new_from_fd(fd).connection_factory_create_connection()
    return Gio.DBusConnection.new_sync(stream,None,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT,None,None)
def call(method,data=None):
    return session.call_sync(name,path,name,method,data,None,0,2500,None).unpack()
def pump(duration):
    end=time.monotonic()+duration
    ctx=GLib.MainContext.default()
    while time.monotonic()<end:
        while ctx.pending():ctx.iteration(False)
        time.sleep(.01)
def snap(label):
    pump(.36)
    im=ImageGrab.grab(xdisplay=os.environ['DISPLAY']).convert('RGB')
    im.save(root/'build'/('banner-'+label+'.png'))
    return im
def send(summary,replace=0,timeout=0,hints=None,body='正在同步 <b>工作区</b> &amp; 文件',actions=('default','打开','other','查看详情')):
    return call('Notify',variant('(susssasa{sv}i)',('Shell Kit',replace,'folder',summary,body,actions,hints or {},timeout)))[0]
def close(i):
    call('CloseNotification',variant('(u)',(i,)))
def collect(bus,iface):
    events=[]
    bus.signal_subscribe(None,iface,None,None,None,0,lambda c,s,p,i,m,v: events.append((m,v.unpack())))
    return events
def click(x,y,button=1):
    from ctypes import CDLL,c_void_p
    lib=CDLL("libX11.so.6")
    lib.XOpenDisplay.restype=c_void_p
    d=c_void_p(lib.XOpenDisplay(None))
    window=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
    lib.XSetInputFocus(d,window,2,0)
    mouse=CDLL('libXtst.so.6')
    for pos in (x-8,x):mouse.XTestFakeMotionEvent(d,0,pos,y,80)
    for value in (1,0):mouse.XTestFakeButtonEvent(d,button,value,90)
    lib.XSync(d,0)
    lib.XCloseDisplay(d)
    pump(.4)
def check():
    bridge=connect(client.detach())
    def center():
        _,fds=bridge.call_with_unix_fd_list_sync(None,'/com/system76/NotificationsSocket','com.system76.NotificationsSocket','GetFd',None,None,0,3000,None,None)
        peer=connect(fds.get(0))
        history=collect(peer,applet)
        peer.call_sync(None,apath,applet,'SyncHistory',None,None,0,2000,None)
        return peer,history
    peer,history=center()
    events=collect(session,name)
    assert call('GetServerInformation')[0]=='COSMIC Shell Kit'
    assert len(call('GetCapabilities')[0])>=8
    base=snap('base')
    first=send('文件同步完成',timeout=1800,hints={'value':variant('i',68)})
    # The software renderer may need a few frames for its first blurred surface.
    for _ in range(3):
        screen=snap('shown')
        delta=ImageChops.difference(base,screen).getbbox()
        if delta:
            break
    print('banner bounds',delta)
    assert delta and delta[0]>800 and delta[1]<40 and delta[2]-delta[0]>320
    assert len(history)==1 and history[0][1][1]==first,history
    assert send('更新后的通知',first)==first
    second=send('重要提醒',hints={'urgency':variant('y',2)},body='这是一条较长的通知，用于测试中文显示效果及自动换行。')
    snap('stack')
    assert [v[1] for m,v in history]==[first,first,second]
    close(second)
    pump(1.65)
    assert events.count(('NotificationClosed',(second,3)))==1,events
    assert not any(m=='NotificationClosed' and v[0]==first for m,v in events)
    assert ImageChops.difference(base,snap('replacement')).getbbox()
    peer.call_sync(None,apath,applet,'InvokeAction',variant('(us)',(first,'other')),None,0,3000,None)
    pump(.4)
    assert ('ActionInvoked',(first,'other')) in events and ('NotificationClosed',(first,2)) in events,events
    assert not ImageChops.difference(base,snap('closed')).getbbox()
    temp=send('临时通知',timeout=300,hints={'transient':variant('b',True)})
    pump(.65)
    assert ('NotificationClosed',(temp,1)) in events and len(history)==3,events
    (folder/'do_not_disturb').write_text('true')
    pump(.4)
    muted=send('勿扰通知')
    assert not ImageChops.difference(base,snap('muted')).getbbox()
    assert history[-1][1][1]==muted
    (folder/'do_not_disturb').write_text('false')
    pump(.35)
    assert not ImageChops.difference(base,snap('unmuted')).getbbox()
    regular=send('保留历史',timeout=330)
    pump(.75)
    assert not ImageChops.difference(base,snap('expired')).getbbox()
    peer2,replay=center()
    pump(.3)
    assert [v[1] for m,v in replay]==[muted,regular],replay
    for i in (muted,regular):close(i)
    resident=send('持续显示',hints={'resident':variant('b',True)})
    peer2.call_sync(None,apath,applet,'InvokeAction',variant('(us)',(resident,'default')),None,0,3000,None)
    pump(.35)
    assert ('ActionInvoked',(resident,'default')) in events and ('NotificationClosed',(resident,2)) not in events
    close(resident)
    for x,y,expected in [(1238,38,None),(964,115,'other'),(985,69,'default')]:
        notice=send('鼠标测试')
        pump(.5)
        click(x,y)
        invoked=[v[1] for m,v in events if m=='ActionInvoked' and v[0]==notice]
        assert invoked==([expected] if expected else []),(expected,invoked,events)
        assert events.count(('NotificationClosed',(notice,2)))==1,events
    # Measure actual layer bounds, including replacements, explicit breaks,
    # mixed scripts and a long token with no word boundary.
    def bounds(label):
        rect=ImageChops.difference(base,snap(label)).getbbox()
        assert rect and rect[2]-rect[0]==364,rect
        return rect[3]-rect[1]
    notice=send('短标题',body='一行')
    short=bounds('short')
    title='长标题需要根据实际宽度换行显示，不能只保留第一行。'
    send(title,notice,body='一行')
    wrapped=bounds('title')
    send(title,notice,body='第一行<br/>第二行\n<b>第三行</b>\n第四行\n最后一行')
    lines=bounds('multiline')
    assert short<wrapped and lines>=wrapped+60,(short,wrapped,lines)
    send(title,notice,body='https://example.org/'+'x'*168)
    assert bounds('url')>wrapped+35
    send(title,notice,body='测试很长的正文和滚动区域。'*70)
    assert bounds('scroll')==320
    before=snap('scroll-start')
    click(1020,159,5)
    after=snap('scroll-down')
    assert ImageChops.difference(before,after).crop((921,65,1239,280)).getbbox()
    assert not ImageChops.difference(before,after).crop((920,293,1239,330)).getbbox()
    send('短标题',notice,body='一行')
    assert bounds('shrunk')==short
    close(notice)
    print('PASS dynamic notification height',short,wrapped,lines)
    print('PASS real mouse events for close, button and body')
    print('PASS private peer, actions, cancellation, stacking, replacement, expiry, replay, resident, transient, DND')
def with_panel():
    entries=config/'com.system76.CosmicPanel/v1'
    entries.mkdir(parents=True)
    (entries/'entries').write_text('["Panel"]')
    (panel/'plugins_center').write_text('None')
    (panel/'output').write_text('All')
    (panel/'size').write_text('XS')
    apps=Path(os.environ['XDG_DATA_HOME'])/'applications'
    apps.mkdir(exist_ok=True,parents=True)
    (apps/'local.Tabler.TopbarNotifications.desktop').write_text(f"""[Desktop Entry]
Name=Notifications
Type=Application
NoDisplay=true
Exec={root}/target/release/cosmic-shell-kit notifications
Icon=com.system76.CosmicAppletNotifications-symbolic
X-CosmicApplet=true
X-NotificationsApplet=true
""")
    with open(root/'build/banner-panel.log','w') as log:
        p=subprocess.Popen([os.environ.get('TEST_PANEL','/usr/bin/cosmic-panel')],pass_fds=[client.fileno()],
            env=dict(os.environ,PANEL_NOTIFICATIONS_FD=str(client.fileno())),stdout=log,stderr=log)
        client.close()
        try:
            pump(2)
            assert p.poll() is None
            base=snap('panel')
            i=send("通知中心集成测试",timeout=850)
            snap('panel-display')
            pump(1)
            click(1256,18)
            opened=snap('center')
            events=collect(session,name)
            # The action row is aligned with the right edge of the popup.
            click(1220,298)
            assert ('ActionInvoked',(i,'other')) in events and ('NotificationClosed',(i,2)) in events,events
            click(1256,18)
            snap('cleared')
            print("PASS applet history and action from stock panel")
        finally:
            p.terminate()
            p.wait(timeout=5)
# Only trace the private test daemon, never a real desktop or panel session.
blur = os.environ.get("BANNER_BLUR")
client,server=socket.socketpair()
env = dict(os.environ, DAEMON_NOTIFICATIONS_FD=str(server.fileno()))
if blur is not None:
    assert blur in ('0', '1')
    for mode in ('Light', 'Dark'):
        theme = config/f'com.system76.CosmicTheme.{mode}/v2'
        theme.mkdir(parents=True, exist_ok=True)
        (theme/'frosted_system_interface').write_text('true' if blur == '1' else 'false')
    env['WAYLAND_DEBUG'] = 'client'
proc=subprocess.Popen([root/'target/release/cosmic-shell-kit','banners'],pass_fds=[server.fileno()],
                      env=env,stderr=open(root/'build/banner.log','w'))
server.close()
try:
    if os.environ.get("BANNER_PANEL")=="1":with_panel()
    else:check()
finally:
    proc.terminate()
    proc.wait(timeout=4)

if blur is not None:
    trace = (root/'build/banner.log').read_text(errors='replace')
    assert 'get_layer_surface(' in trace, 'missing banner trace'
    requested = '.set_blur_region(wl_region' in trace
    assert requested == (blur == '1'), (requested, blur)
    print('PASS banner blur request', requested)
