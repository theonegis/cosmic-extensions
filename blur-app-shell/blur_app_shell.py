#!/usr/bin/python3
# SPDX-License-Identifier: GPL-3.0-only
import json
import os
import sys
import tempfile
from pathlib import Path
from typing import NamedTuple

import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk, Pango
from PIL import Image, ImageDraw, ImageFilter

CONFIG = Path(GLib.get_user_config_dir()) / "blur-app-shell/rules.json"
PRESETS = {"磨砂效果": (10, 82), "玻璃效果": (4, 68)}
DEFAULT = next(iter(PRESETS.values()))


class Panel(NamedTuple):
    namespace: str
    title: str
    icon: str
    opacity: int
    shortcut: str
    keywords: str

    def get_id(self):
        return "layer:" + self.namespace

    def get_name(self):
        return self.title

    def get_icon(self):
        return Gio.ThemedIcon.new(self.icon)


PANELS = (
    Panel("cosmic-search-light", "COSMIC Search Light", "system-search-symbolic",
          82, "Super + Space", "搜索 搜索框 聚焦"),
    Panel("cosmic-switcher", "COSMIC Switcher", "focus-windows-symbolic",
          88, "Alt + Tab 和 Super + Tab", "切换器 窗口预览 应用切换"),
)


def applications():
    return [*PANELS, *sorted((a for a in Gio.AppInfo.get_all()
                   if a.get_id() and a.should_show()
                   and not a.get_boolean("Terminal")),
                  key=lambda a: GLib.utf8_collate_key(a.get_name(), -1))]


def app_id(app):
    return app.get_id().removesuffix(".desktop")


def new_rule(app):
    if isinstance(app, Panel):
        return dict(enabled=True, strength=9, opacity=app.opacity, aliases=[],
                    custom_strength=9, custom_opacity=app.opacity)
    wm = app.get_startup_wm_class()
    return dict(enabled=False, strength=DEFAULT[0], opacity=DEFAULT[1],
                aliases=[wm] if wm and wm.lower() != app_id(app).lower() else [])


def read_rules(path):
    if not path.exists():
        return {}
    rules = json.loads(path.read_text())
    if not isinstance(rules, dict):
        raise ValueError("需要 JSON 对象")
    for rule in rules.values():
        if not (isinstance(rule, dict) and type(rule.get("enabled")) is bool
                and type(rule.get("strength")) is int and 1 <= rule["strength"] <= 14
                and type(rule.get("opacity")) is int and 20 <= rule["opacity"] <= 100
                and rule.get("mode", "自定义") in (*PRESETS, "自定义")
                and type(rule.get("custom_strength", 1)) is int
                and 1 <= rule.get("custom_strength", 1) <= 14
                and type(rule.get("custom_opacity", 100)) is int
                and 20 <= rule.get("custom_opacity", 100) <= 100
                and isinstance(rule.get("aliases"), list)
                and all(isinstance(i, str) for i in rule["aliases"])):
            raise ValueError("应用规则格式错误")
    return rules


def save_rules(path, rules):
    path.parent.mkdir(parents=True, exist_ok=True)
    data = json.dumps(rules, indent=2, ensure_ascii=False).encode()
    if len(data) > 1024 * 1024:
        raise ValueError("配置超过 1 MiB")
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        try:
            f.write(data)
            f.close()
            os.replace(f.name, path)
        finally:
            Path(f.name).unlink(missing_ok=True)


def preview(strength, opacity):
    # A synthetic backdrop keeps the preview independent of screen access.
    bg = Image.new("RGB", (480, 260), "#66c7cd")
    d = ImageDraw.Draw(bg)
    d.ellipse((75, -110, 440, 290), "#9682ce")
    d.ellipse((270, -90, 630, 210), "#769fdb")
    d.rounded_rectangle((22, 96, 338, 226), 14, "#317989")
    d.rounded_rectangle((164, 25, 452, 197), 15, "#4a557b")
    for y in (48, 76, 104):
        d.rounded_rectangle((185, y, 423, y+11), 6, "#b4c2ef")
    box = (90, 59, 390, 209)
    pane = bg.filter(ImageFilter.GaussianBlur(strength * 1.45)).crop(box)
    pane = Image.blend(pane, Image.new("RGB", pane.size, "#eef2fa"), opacity / 100)
    mask = Image.new("L", pane.size)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, 299, 149), 16, 255)
    bg.paste(pane, box, mask)
    for x, y, w in [(112, 82, 127), (112, 110, 237), (112, 131, 186)]:
        d.rounded_rectangle((x, y, x+w, y+9), 5, "#526178")
    d.rounded_rectangle((279, 158, 368, 190), 16, "#304f7a")
    return Gdk.MemoryTexture.new(480, 260, Gdk.MemoryFormat.R8G8B8,
                                 GLib.Bytes.new(bg.tobytes()), 1440)


def is_active_backend(exe):
    try:
        return exe.readlink() == Path.home() / ".local/lib/blur-app-shell/cosmic-comp"
    except OSError:
        return False


def box(vertical=False, spacing=10, margin=0):
    return Gtk.Box(orientation=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL,
                   spacing=spacing, margin_top=margin, margin_bottom=margin,
                   margin_start=margin, margin_end=margin)


def label(text, style=None):
    item = Gtk.Label(label=text, xalign=0, wrap=True)
    if style:
        item.add_css_class(style)
    return item


class Settings(Gtk.ApplicationWindow):
    def __init__(self, app, rules):
        super().__init__(application=app, title="应用背景模糊", default_width=980, default_height=680)
        self.rules = rules
        self.loading = True
        self.current = None
        root = box(spacing=0)
        self.set_child(root)
        sidebar = box(True, 8, 12)
        sidebar.set_size_request(292, -1)
        root.append(sidebar)
        root.append(Gtk.Separator(orientation=Gtk.Orientation.VERTICAL))
        self.search = Gtk.SearchEntry(placeholder_text="搜索应用名称或 ID")
        sidebar.append(self.search)
        self.count = label("", "dim-label")
        sidebar.append(self.count)
        self.apps = Gtk.ListBox(css_classes=["navigation-sidebar"])
        self.apps.set_header_func(self.group_header)
        self.apps.set_placeholder(label("没有匹配的应用"))
        scroll = Gtk.ScrolledWindow(vexpand=True, child=self.apps,
                                   hscrollbar_policy=Gtk.PolicyType.NEVER)
        sidebar.append(scroll)
        self.rows = []
        for info in applications():
            row = Gtk.ListBoxRow()
            row.info = info
            row.is_panel = isinstance(info, Panel)
            key = app_id(info)
            row.rule = rules.get(key, new_rule(info))
            row.set_tooltip_text(key)
            body = box(margin=6)
            icon = info.get_icon() or Gio.ThemedIcon.new("application-x-executable")
            body.append(Gtk.Image(gicon=icon, pixel_size=28))
            name = info.get_name().removeprefix("COSMIC ") if row.is_panel else info.get_name()
            body.append(Gtk.Label(label=name, xalign=0, hexpand=True,
                                  ellipsize=Pango.EllipsizeMode.END, max_width_chars=18))
            row.switch = Gtk.Switch(active=row.rule["enabled"], valign=Gtk.Align.CENTER)
            row.switch.connect("notify::active", self.toggle, row)
            body.append(row.switch)
            row.set_child(body)
            self.apps.append(row)
            self.rows.append(row)
        self.detail = box(True, 16, 24)
        root.append(Gtk.ScrolledWindow(child=self.detail, hexpand=True,
                    hscrollbar_policy=Gtk.PolicyType.NEVER, min_content_width=490))
        self.current_backend = any(is_active_backend(p) for p in Path("/proc").glob("[0-9]*/exe"))
        self.notice = label("", "dim-label")
        self.notice.set_visible(not self.current_backend)
        self.detail.append(self.notice)
        self.title_label = label("", "title-1")
        self.detail.append(self.title_label)
        self.identity = label("", "dim-label")
        self.identity.set_selectable(True)
        self.detail.append(self.identity)
        cards = box()
        cards.set_homogeneous(True)
        self.detail.append(cards)
        self.cards = {}
        for name in [*PRESETS, "自定义"]:
            content = box(True, 8, 3)
            pic = Gtk.Picture(can_shrink=True, height_request=82)
            if name in PRESETS:
                pic.set_paintable(preview(*PRESETS[name]))
            else:
                self.sample = pic
            content.append(pic)
            content.append(Gtk.Label(label=name))
            button = Gtk.ToggleButton(child=content)
            button.connect("clicked", self.preset, name)
            self.cards[name] = button
            cards.append(button)
        self.values = {}
        for key, text, low, high in (("strength", "磨砂厚度", 1, 14), ("opacity", "玻璃不透明度", 20, 100)):
            strip = box()
            strip.append(Gtk.Label(label=text, width_chars=12, xalign=0))
            slider = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, low, high, 1)
            slider.set_hexpand(True)
            slider.set_round_digits(0)
            slider.connect("value-changed", self.adjust)
            strip.append(slider)
            value = Gtk.Label(width_chars=5, xalign=1)
            strip.append(value)
            self.detail.append(strip)
            self.values[key] = slider, value
        self.tip = label("", "dim-label")
        self.detail.append(self.tip)
        self.alias_box = box(True)
        self.detail.append(self.alias_box)
        self.alias_box.append(Gtk.Separator())
        self.alias_box.append(label("额外匹配的窗口 ID"))
        self.alias = Gtk.Entry(placeholder_text="Wayland app_id 或 X11 WM_CLASS，多个用逗号分隔")
        self.alias.connect("changed", self.alias_changed)
        self.alias_box.append(self.alias)
        self.status = label("")
        self.detail.append(self.status)
        self.apps.connect("row-selected", self.select)
        self.apps.set_filter_func(self.matches)
        self.search.connect("search-changed", self.filter_rows)
        self.filter_rows()

    @staticmethod
    def group_header(row, before):
        if before is not None and before.is_panel == row.is_panel:
            row.set_header(None)
            return
        header = label("COSMIC 浮层" if row.is_panel else "应用程序", "heading")
        header.set_margin_top(10)
        header.set_margin_bottom(5)
        header.set_margin_start(8)
        row.set_header(header)

    def matches(self, row):
        query = self.search.get_text().strip().casefold()
        terms = [row.info.get_name(), app_id(row.info), *row.rule["aliases"]]
        if row.is_panel:
            terms.extend([row.info.keywords, row.info.shortcut, row.info.shortcut.replace(" ", ""), "浮层"])
        return query in " ".join(terms).casefold()

    def filter_rows(self, *_):
        self.apps.invalidate_filter()
        self.update_count()
        if not self.current or not self.matches(self.current):
            self.apps.select_row(next((r for r in self.rows if self.matches(r)), None))
        self.detail.set_visible(self.apps.get_selected_row() is not None)

    def update_count(self):
        self.count.set_text(f"{sum(self.matches(r) for r in self.rows)} 项   ·   已开启 {sum(r.rule['enabled'] for r in self.rows)} 个")

    def toggle(self, switch, _, row):
        self.apps.select_row(row)
        row.rule["enabled"] = switch.get_active()
        self.update_count()
        self.commit()

    def select(self, _, row):
        self.current = row
        if not row:
            return
        self.loading = True
        self.title_label.set_text(row.info.get_name())
        self.alias_box.set_visible(not row.is_panel)
        if row.is_panel:
            self.identity.set_text(f"{row.info.namespace}  ·  {row.info.shortcut}")
            self.tip.set_text("只调整浮层底板，文字、图标与窗口预览保持清晰。关闭开关后使用不透明底板。下次打开浮层时应用设置。")
            self.notice.set_text("底板不透明度可直接使用。独立磨砂强度需要加载新版合成器，安装后请注销并重新登录。")
        else:
            self.identity.set_text(app_id(row.info))
            self.tip.set_text("预览为示意图。降低不透明度会让整个窗口变淡，包括文字和图标。应用已有透明背景时可设为 100%。")
            self.notice.set_text("当前未检测到模糊版合成器。可以先保存设置，安装并重新登录后生效。")
        self.alias.set_text(", ".join(row.rule["aliases"]))
        for key, (slider, _) in self.values.items():
            slider.set_value(row.rule[key])
        self.loading = False
        self.refresh()
        self.status.set_text("已开启" if row.rule["enabled"] else "未开启，可先调整参数再打开左侧开关。")

    def preset(self, _, name):
        self.loading = True
        rule = self.current.rule
        pair = PRESETS.get(name, (rule.get("custom_strength", rule["strength"]),
                                  rule.get("custom_opacity", rule["opacity"])))
        rule["mode"] = name
        for (key, (slider, _)), val in zip(self.values.items(), pair):
            slider.set_value(val)
            rule[key] = val
        self.loading = False
        self.refresh()
        self.commit()

    def highlight(self, name):
        for title, button in self.cards.items():
            button.set_active(title == name)

    def refresh(self):
        rule = self.current.rule
        pair = rule["strength"], rule["opacity"]
        self.sample.set_paintable(preview(*pair))
        mode = next((k for k, v in PRESETS.items() if v == pair), "自定义")
        self.highlight(rule.get("mode", mode))
        self.values["strength"][1].set_text(str(pair[0]))
        self.values["opacity"][1].set_text(f"{pair[1]}%")

    def adjust(self, *_):
        if self.loading:
            return
        for key, (slider, _) in self.values.items():
            self.current.rule[key] = round(slider.get_value())
            self.current.rule["custom_" + key] = self.current.rule[key]
        self.current.rule["mode"] = "自定义"
        self.refresh()
        self.commit()

    def alias_changed(self, entry):
        if not self.loading and self.current and not self.current.is_panel:
            self.current.rule["aliases"] = [s.strip() for s in entry.get_text().replace("，", ",").split(",") if s.strip()]
            self.commit()

    def commit(self):
        self.rules[app_id(self.current.info)] = self.current.rule
        try:
            save_rules(CONFIG, self.rules)
            self.status.set_text("已保存 · 已开启" if self.current.rule["enabled"] else "已保存 · 开启左侧开关后应用")
        except (ValueError, OSError) as exc:
            self.status.set_text(f"保存失败  {exc}")


def activate(app):
    if window := app.get_active_window():
        window.present()
        return
    try:
        window = Settings(app, read_rules(CONFIG))
    except (OSError, ValueError) as exc:
        window = Gtk.ApplicationWindow(application=app, title="读取配置失败")
        body = box(True, margin=24)
        body.append(label(f"请检查 {CONFIG}\n{exc}"))
        window.set_child(body)
    window.present()


if __name__ == "__main__":
    if "--list" in sys.argv:
        for info in applications():
            print(app_id(info), info.get_name(), sep="\t")
    else:
        app = Gtk.Application(application_id="io.github.BlurAppShell")
        app.connect("activate", activate)
        sys.exit(app.run(sys.argv))
