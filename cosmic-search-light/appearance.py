"""Read COSMIC's generated theme at each opening. No edits to the desktop."""
import json
from pathlib import Path
import re

import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GLib


PANEL_RADIUS = 16
# Both overlays tint the blurred surface only. Icons and glyphs stay opaque.
FROST_OPACITY = 0.64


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


def text_colors(dark):
    return f"""
    @define-color muted alpha(@ink, {0.91 if dark else 0.82});
    @define-color detail_accent mix(@accent, @ink, {0.80 if dark else 0.58});
    """


def glass_css(selector, dark, opacity=FROST_OPACITY):
    # Darken the dark-theme tint for white windows behind the overlay.
    # Avoid fading the whole widget, which also fades its text and icons.
    tint = 'mix(@surface, black, 0.55)' if dark else '@surface'
    shine = 0.024 if dark else 0.14
    return text_colors(dark) + f"""
    {selector}.frosted {{
        background-color: alpha({tint}, {opacity});
        background-image: linear-gradient(145deg, rgba(255,255,255,{shine}),
            rgba(255,255,255,0) 48%, rgba(255,255,255,{shine * 0.35}));
        border-color: rgba(255,255,255,{0.19 if dark else 0.55});
        border-bottom-color: rgba(255,255,255,{0.10 if dark else 0.25});
        box-shadow: inset 0 1px rgba(255,255,255,{0.13 if dark else 0.52}),
                    inset 0 -1px rgba(0,0,0,0.07),
                    0 14px 38px rgba(0,0,0,0.21), 0 3px 9px rgba(0,0,0,0.09);
    }}
    """


def theme(dark=None):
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
    if icon and icon != Gtk.Settings.get_default().get_property('gtk-icon-theme-name'):
        Gtk.Settings.get_default().set_property('gtk-icon-theme-name', icon)
    return dark, font, f"""
    @define-color ink {ink};
    @define-color accent {accent};
    @define-color surface {surface};
    """


_providers = {}


def apply_css(css, priority):
    # Theme changes must not stack a new provider on every refresh.
    if priority not in _providers:
        provider = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), provider, priority)
        _providers[priority] = provider
    _providers[priority].load_from_data(css.encode())


def style(dark=None):
    opacity = panel_opacity()
    dark, font, palette = theme(dark)
    tint = 'mix(@surface, black, 0.70)' if dark else '@surface'
    css = palette + text_colors(dark) + f"""
    window#search-light, window#search-light decoration, #search-backdrop, #panel box {{
        background: transparent; box-shadow: none; border: none;
    }}
    #panel.frosted {{ background: alpha({tint}, {opacity or 1.0}); }}
    #panel, #panel * {{
        font-family: "{font}", "Inter", sans-serif;
        color: @ink; text-shadow: none; -gtk-icon-shadow: none;
    }}
    #panel {{
        transition: none; background: @surface; border: 1px solid alpha(@ink,0.16);
        border-radius: {PANEL_RADIUS}px; padding: 8px;
        box-shadow: 0 10px 30px rgba(0,0,0,0.17);
    }}
    #panel #head {{ padding: 0 10px 0 3px; min-height: 52px; }}
    #panel entry, #panel button, #panel list, #panel row, #panel viewport, #panel scrolledwindow {{
        border: 0; outline: none; background: transparent; box-shadow: none;
        padding: 0; margin: 0; min-height: 0; min-width: 0;
    }}
    #panel entry {{ font-size: 21px; caret-color: @detail_accent; }}
    #panel entry selection {{ background: alpha(@accent,0.25); color: @ink; }}
    #panel entry placeholder {{ color: @muted; }}
    #panel #choose {{ border-radius: 9px; padding: 9px 7px; }}
    #panel #choose image {{ color: @detail_accent; }}
    #panel #choose:hover, #panel #choose.active {{ background: alpha(@accent,0.10); }}
    #panel #options {{ margin: 6px 13px 3px; padding-top: 7px; border-top: 1px solid alpha(@ink,0.11); }}
    #panel #step {{ min-width: 32px; min-height: 30px; border-radius: 8px; background: alpha(@accent,0.09); }}
    #panel #step label {{ color: @detail_accent; font-size: 18px; }}
    #panel #step:hover {{ background: alpha(@accent,0.18); }}
    #panel #step:disabled {{ opacity: 0.4; }}
    #panel #key {{
        border-radius: 6px; border: 1px solid alpha(@ink,0.20); background-color: alpha(@surface,0.32);
        padding: 2px 7px; color: @muted; font-size: 12px; font-weight: 500;
    }}
    #panel #rule {{ background: alpha(@ink,0.11); min-height: 1px; margin: 6px 9px 7px; }}
    #panel #status {{ padding: 18px; color: @muted; font-size: 14px; }}
    #panel row {{ border-radius: 10px; }}
    #panel row:hover {{ background: alpha(@ink,0.055); }}
    #panel row.chosen {{
        background: alpha(@accent, 0.09);
        box-shadow: inset 3px 0 @detail_accent;
    }}
    #panel #name {{ font-size: 15px; font-weight: 500; }}
    #panel #detail {{ font-size: 12px; color: @muted; }}
    #panel #source {{ font-size: 13px; color: @muted; }}
    #panel row.chosen #source, #panel #enter, #panel #mode {{ color: @detail_accent; }}
    #panel #enter {{ font-family: "DejaVu Sans"; font-size: 18px; }}
    #panel undershoot {{ background: none; }}
    """
    apply_css(css, 800)
    return opacity is not None
