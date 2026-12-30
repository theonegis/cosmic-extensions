mod providers;
mod results;
mod settings;
mod ui;

use gtk::{gio, glib, prelude::*};
use ui::Panel;

fn main() -> glib::ExitCode {
    let mut args = std::env::args();
    args.next();
    let (grid, name, id) = match args.next().as_deref() {
        Some("grid") => (true, "cosmic-app-grid", "io.github.theonegis.CosmicAppGrid"),
        Some("light") => (
            false,
            "cosmic-search-light",
            "io.github.theonegis.CosmicSearchLight",
        ),
        _ => {
            eprintln!("usage: cosmic-overlays grid|light [--gapplication-service]");
            return glib::ExitCode::FAILURE;
        }
    };
    glib::set_prgname(Some(name));
    let app = gtk::Application::builder().application_id(id).build();
    app.connect_startup(move |app| {
        if !gtk4_layer_shell::is_supported() {
            eprintln!("Wayland layer shell unavailable");
            app.quit();
            return;
        }
        let ui = Panel::new(app, grid, name);
        let guard = app.hold();
        let panel = ui.clone();
        app.connect_activate(move |_| {
            let _ = &guard;
            panel.toggle(false);
        });
        for verb in ["close", "input", "plain"] {
            let action =
                gio::SimpleAction::new(verb, (verb == "input").then_some(glib::VariantTy::STRING));
            let panel = ui.clone();
            action.connect_activate(move |_, param| match verb {
                "close" => panel.hide(),
                "input" => panel.input(param.and_then(|v| v.str()).unwrap_or_default()),
                _ => panel.toggle(true),
            });
            app.add_action(&action);
        }
    });
    let args = std::iter::once(name.to_owned())
        .chain(args)
        .collect::<Vec<_>>();
    app.run_with_args(&args)
}
