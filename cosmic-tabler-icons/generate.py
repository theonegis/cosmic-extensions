"""Build top-bar-only symbolic SVGs from Tabler Icons 3.63.0."""
from pathlib import Path
import shutil, os, sys
import xml.etree.ElementTree as ET

root=Path(__file__).resolve().parent
os.chdir(root)
assets=Path('assets')
build=Path(sys.argv[2]) if sys.argv[1:2]==['--shell-kit'] else Path('build')

def svg(name):
    file=assets/(name+'.svg')
    return file.read_text().replace('stroke-width="2"', 'stroke-width="1.9"')

def extra(name, body):
    return svg(name).replace('</svg>', body+'</svg>')

out=build/'icons'
out.mkdir(parents=True,exist_ok=True)
mapping={}
def add(key, art):
    source=art if art.startswith('<svg') else svg(art)
    assert ET.fromstring(source).get('viewBox')=='0 0 24 24'
    mapping[key]=source
    (out/(key+'.svg')).write_text(source)

for key, name in {
    'workspace-switcher':'layout-dashboard','view-app-grid':'apps','hub':'activity',
    'system-shutdown':'power','cosmic-applet-bluetooth-active':'bluetooth',
    'bluetooth':'bluetooth','cosmic-applet-bluetooth-disabled':'bluetooth-off',
    'cosmic-applet-notification':'bell','cosmic-applet-notification-new':'bell-ringing',
    'cosmic-applet-notification-disabled':'bell-off',
    'network-wired':'plug-connected','network-wired-disconnected':'plug-connected-x',
    'network-wired-acquiring':'network','network-vpn':'shield-lock',
    'network-wireless-acquiring':'wifi','network-wireless-disconnected':'wifi-off',
    'audio-volume-muted':'volume-off','audio-volume-low':'volume-4',
    'audio-volume-medium':'volume-2','audio-volume-high':'volume',
    'media-skip-backward':'player-skip-back','media-skip-forward':'player-skip-forward',
    'media-playback-pause':'player-pause','media-playback-start':'player-play',
    'battery':'battery','keyboard-brightness':'keyboard','plugged-into-power':'plug',
}.items(): add(key+'-symbolic',name)
add('com.system76.CosmicAppletTiling.On','layout-columns')
add('com.system76.CosmicAppletTiling.Off','layers-subtract')
add('audio-volume-overamplified-symbolic',extra('volume','<path d="M20 3q5 9 0 18" stroke-width="1.4"/>'))
for label,icon in zip(('off','low','medium','high'),('brightness-off','sun-low','brightness-half','sun-high')):
    add('cosmic-applet-battery-display-brightness-'+label+'-symbolic',icon)

# Tabler wifi paths are ordered from the central dot outward.
parts=svg('wifi').split('<path d=')
assert len(parts)==5
for level, name in enumerate(['weak','ok','good','excellent']):
    add('network-wireless-signal-'+name+'-symbolic',parts[0]+''.join(
        ('<path d=' if n<=level else '<path opacity=".22" d=')+part
        for n,part in enumerate(parts[1:])))

# Preserve the full COSMIC state matrix, including the charge-limit flag.
for percent in (0,5,10,20,35,50,80,90,100):
    for limited in ('','limited-'):
        for charging in ('','charging-'):
            detail=''
            if percent:
                detail+=f'<rect x="6" y="9" width="{11*percent/100:.2f}" height="6" rx=".48" stroke="none" fill="currentColor"/>'
            if limited:
                detail+='<path d="M8 20h7" stroke-width="1.6"/>'
            data=extra('battery',detail)
            if charging:
                # Offset the case so the bolt remains visible even at full charge.
                data=data.replace('  <path d="M6 7','  <g transform="translate(-2 2) scale(.92)"><path d="M6 7')
                data=data.replace('</svg>', '</g><path d="M21 2l-4 5h5l-4 5" stroke-width="1.85"/></svg>')
            add(f'cosmic-applet-battery-level-{percent}-{limited}{charging}symbolic', data)

# Keep the moon/sun outline clear of the foreground cloud at XS size.
def partly_cloudy(night):
    sky = ('M6 15a7 7 0 0 1 4 -12a5.6 5.6 0 0 0 4 6' if night else
           'M4.5 12a5 5 0 1 1 9 -4M9 1v1M1 10h1M3 4l.8 .8M15 4l-.8 .8')
    return extra('cloud',f'<path d="{sky}"/>').replace(
        '<path d="M6.657', '<path transform="translate(5 6) scale(.78)" stroke-width="2.4" d="M6.657')

for condition, icon in {
    'clear':'sun','clear-night':'moon-stars','few-clouds':partly_cloudy(False),
    'few-clouds-night':partly_cloudy(True),
    'overcast':'cloud','showers':'cloud-rain',
    'showers-scattered':svg('cloud-rain').replace('M11 13v2m0 3v2m4 -5v2m0 3v2','M11 15l-1 3M15 16l-1 3'),
    'snow':'cloud-snow','storm':'cloud-storm','fog':'cloud-fog','windy':'wind',
    'severe-alert':'cloud-exclamation','freezing-rain':'cloud-snow','hail':'cloud-snow',
}.items():
    add('weather-'+condition+'-symbolic',icon)
    if not condition.endswith('night') and condition not in ('few-clouds','clear'):
        add('weather-'+condition+'-night-symbolic',icon)

def module(dest,weather):
    lines=['pub(crate) fn topbar_icon(name: &str) -> cosmic::widget::icon::Handle {',
           '    use cosmic::widget::icon;', '    let bytes: &[u8] = match name {']
    for name in sorted(mapping):
        if name.startswith('weather-') == weather:
            lines.append(f'        "{name}" => include_bytes!("{out.resolve()}/{name}.svg"),')
    lines+=['        _ => return icon::from_name(name.to_owned()).symbolic(true).handle(),',
            '    };','    let mut handle = icon::from_svg_bytes(bytes);',
            '    handle.symbolic = true;', '    handle','}']
    dest.write_text('\n'.join(lines)+'\n')

if '--shell-kit' in sys.argv:
    module(build/'tabler.rs',False)
    sys.exit(0)
if '--applets-only' in sys.argv:
    sys.exit(0)
w=Path('build/weather')
w.mkdir(exist_ok=True)
for file in ['Cargo.lock','Cargo.toml']:
    shutil.copyfile(Path('../cosmic-weather')/file,w/file)
shutil.copytree('../cosmic-weather/src',w/'src',dirs_exist_ok=True)
for file in ('popup.rs', 'glass.rs'):
    shutil.copyfile(Path('../cosmic-shell-kit/src')/file, w/'src'/file)
p=w/'src/main.rs'
old='.push(symbol(f.map_or("few-clouds", |f| &f.icon), size));'
s=p.read_text().replace('#[path = "../../cosmic-shell-kit/src/popup.rs"]\n','')
assert s.count(old)==1
p.write_text(s.replace(old,'''.push(w::icon(topbar_icon(&format!("weather-{}-symbolic",
                f.map_or("few-clouds", |f| &f.icon)))).size(size));''')+'\ninclude!("tabler.rs");\n')
module(w/'src/tabler.rs',True)
print(len(mapping),'states')
