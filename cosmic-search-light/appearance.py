"""Read COSMIC's generated theme at each opening. No edits to the desktop."""
import json
from pathlib import Path
import re

import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GLib


PANEL_RADIUS = 16
# Same panel opacity as Blur App Shell's 磨砂效果 preset.
FROST_OPACITY = 0.82


def panel_opacity(path=None):
    """Return None when the panel effect is explicitly turned off."""
    if path is None:
        path = Path(GLib.get_user_config_dir()) / 'blur-app-shell/rules.json'
    try:
        if path.is_symlink() or not path.is_file() or path.stat().st_size > 1024 * 1024:
            return FROST_OPACITY
        rule = json.loads(path.read_bytes())['layer:cosmic-search-light']
        if rule['enabled'] is False:
            return None
        value = rule['opacity']
        if rule['enabled'] is True and type(value) is int and 20 <= value <= 100:
            return value / 100
    except (OSError, ValueError, KeyError, TypeError, RecursionError):
        pass
    return FROST_OPACITY


def setting(group, key):
    for prefix in (Path.home() / '.config/cosmic', Path('/usr/share/cosmic')):
        try:
            return (prefix / ('com.system76.CosmicTheme.' + group) / key).read_text().strip()
        except OSError:
            continue
    return ''


def style(dark=None):
    opacity = panel_opacity()
    if dark is None:
        dark = setting('Mode/v1', 'is_dark') == 'true'
    group = ('Dark' if dark else 'Light') + '/v2'

    def color(key, prop, fallback):
        hit = re.search(r'^    ' + prop + r': "(#[0-9A-Fa-f]{6})', setting(group, key), re.M)
        return hit[1] if hit else fallback

    surface = color('secondary', 'base', '#292929' if dark else '#fcfcfc')
    ink = color('secondary', 'on', '#ffffff' if dark else '#191919')
    accent = color('accent', 'base', '#63d0df' if dark else '#2e496d')
    family = re.search('family: "([^"\\\\]+)"', setting(group, 'font'))
    font = family[1] if family else 'Sans'
    icon = setting(group, 'icon_theme').strip('"')
    if icon:
        Gtk.Settings.get_default().set_property('gtk-icon-theme-name', icon)
    css = f"""
    @define-color ink {ink};
    @define-color accent {accent};
    @define-color surface {surface};
    window#search-light {{ background: rgba(0,0,0,0.07); }}
    #panel, #panel * {{
        font-family: "{font}", "Inter", sans-serif;
        color: @ink; text-shadow: none; -gtk-icon-shadow: none;
    }}
    #panel {{
        background: alpha(@surface,{0.985 if opacity is not None else 1.0}); border: 1px solid alpha(@ink,0.16);
        border-radius: {PANEL_RADIUS}px; padding: 8px;
        box-shadow: 0 12px 34px rgba(0,0,0,0.19), 0 3px 9px rgba(0,0,0,0.08);
    }}
    #panel.frosted {{ background-color: alpha(@surface,{opacity or 1.0}); }}
    #panel #head {{ padding: 0 10px 0 3px; min-height: 52px; }}
    #panel entry, #panel button, #panel list, #panel row, #panel viewport, #panel scrolledwindow {{
        border: 0; outline: none; background: transparent; box-shadow: none;
        padding: 0; margin: 0; min-height: 0; min-width: 0;
    }}
    #panel entry {{ font-size: 21px; caret-color: @accent; }}
    #panel entry selection {{ background: alpha(@accent,0.25); color: @ink; }}
    #panel entry placeholder {{ color: alpha(@ink,0.46); }}
    #panel #choose {{ border-radius: 9px; padding: 9px 7px; }}
    #panel #choose image {{ color: @accent; }}
    #panel #choose:hover, #panel #choose.active {{ background: alpha(@accent,0.10); }}
    #panel #options {{ margin: 6px 13px 3px; padding-top: 7px; border-top: 1px solid alpha(@ink,0.11); }}
    #panel #step {{ min-width: 32px; min-height: 30px; border-radius: 8px; background: alpha(@accent,0.09); }}
    #panel #step label {{ color: @accent; font-size: 18px; }}
    #panel #step:hover {{ background: alpha(@accent,0.18); }}
    #panel #step:disabled {{ opacity: 0.4; }}
    #panel #key {{
        border-radius: 6px; border: 1px solid alpha(@ink,0.14);
        padding: 2px 7px; color: alpha(@ink,0.55); font-size: 12px; font-weight: 500;
    }}
    #panel #rule {{ background: alpha(@ink,0.11); min-height: 1px; margin: 6px 9px 7px; }}
    #panel #status {{ padding: 18px; color: alpha(@ink,0.56); font-size: 14px; }}
    #panel row {{ border-radius: 10px; }}
    #panel row:hover {{ background: alpha(@ink,0.045); }}
    #panel row.chosen {{ background: alpha(@accent,0.13); }}
    #panel #name {{ font-size: 15px; font-weight: 500; }}
    #panel #detail {{ font-size: 12px; color: alpha(@ink,0.57); }}
    #panel #source {{ font-size: 13px; color: alpha(@ink,0.54); }}
    #panel row.chosen #source, #panel #enter, #panel #mode {{ color: @accent; }}
    #panel #enter {{ font-family: "DejaVu Sans"; font-size: 18px; }}
    #panel undershoot {{ background: none; }}
    """
    provider = Gtk.CssProvider()
    provider.load_from_data(css.encode())
    Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), provider, 800)
    return opacity is not None
