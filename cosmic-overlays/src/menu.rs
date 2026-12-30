use crate::{
    desktop,
    ui::{Panel, button, image, label},
};
use gtk::{glib, prelude::*};
use std::rc::Rc;

impl Panel {
    pub fn close_menu(&self) {
        let menu = self.menu.take();
        if let Some(menu) = menu {
            menu.popdown();
            menu.unparent();
        }
    }

    pub fn enable_menu(self: &Rc<Self>, tile: &gtk::Button, id: String) {
        let click = gtk::GestureClick::new();
        click.set_button(gtk::gdk::BUTTON_SECONDARY);
        let ui = self;
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_released(glib::clone!(
            #[weak]
            ui,
            #[weak]
            tile,
            move |_, _, x, y| ui.open_menu(&tile, &id, x, y)
        ));
        tile.add_controller(click);
    }

    fn open_menu(self: &Rc<Self>, tile: &gtk::Button, id: &str, x: f64, y: f64) {
        self.close_menu();
        let menu = gtk::Popover::builder()
            .has_arrow(false)
            .autohide(true)
            .build();
        menu.set_widget_name("app-actions");
        menu.set_parent(tile);
        menu.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let hide = button();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 13);
        row.append(&image("view-conceal-symbolic", 16));
        row.append(&label("隐藏图标", "hide"));
        hide.set_child(Some(&row));
        let pin = gtk::CheckButton::with_label("固定到应用托盘");
        let error = label("", "error");
        error.set_visible(false);
        list.append(&hide);
        list.append(&pin);
        list.append(&error);
        menu.set_child(Some(&list));
        match desktop::pinned(id, None) {
            Ok(value) => pin.set_active(value),
            Err(e) => {
                eprintln!("读取应用托盘失败 {e}");
                pin.set_sensitive(false);
                error.set_text("无法读取应用托盘");
                error.set_visible(true);
            }
        }
        let app = id.to_owned();
        pin.connect_toggled(glib::clone!(
            #[weak]
            error,
            move |pin| {
                if !pin.is_sensitive() {
                    return;
                }
                if let Err(e) = desktop::pinned(&app, Some(pin.is_active())) {
                    eprintln!("修改应用托盘失败 {e}");
                    pin.set_sensitive(false);
                    pin.set_active(!pin.is_active());
                    error.set_text("托盘未更新，请重新打开菜单");
                    error.set_visible(true);
                }
            }
        ));
        let ui = self;
        let app = id.to_owned();
        hide.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            error,
            move |_| {
                if let Err(e) = desktop::hide(&app) {
                    eprintln!("隐藏应用失败 {e}");
                    error.set_text("无法隐藏，请检查文件权限");
                    error.set_visible(true);
                    return;
                }
                ui.remove_icon(&app);
            }
        ));
        self.menu.replace(Some(menu.clone()));
        menu.popup();
    }
}
