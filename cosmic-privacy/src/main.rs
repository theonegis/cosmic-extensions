mod daemon;
mod devices;
mod media;
mod model;
mod permissions;
mod portal;
mod ui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("--daemon") => daemon::run()?,
        Some("--status") => println!(
            "{}",
            serde_json::to_string_pretty(&model::Snapshot::read()?)?
        ),
        Some("--manage") => cosmic::app::run::<ui::App>(
            cosmic::app::Settings::default().size(cosmic::iced::Size::new(490., 540.)),
            true,
        )?,
        None => cosmic::applet::run::<ui::App>(false)?,
        _ => return Err("cosmic-privacy [--status|--manage|--daemon]".into()),
    }
    Ok(())
}
