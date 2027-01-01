// SPDX-License-Identifier: GPL-3.0-only
use super::{
    Message,
    model::{Banner, icon_name},
};
use cosmic::{
    Element,
    iced::{
        self, Alignment, Length,
        core::text::{Ellipsize, EllipsizeHeightLimit, Span},
        font::{Style, Weight},
    },
    widget::{self as w, button, icon},
};
pub const WIDTH: u32 = 364;
fn lines(count: usize) -> Ellipsize {
    Ellipsize::End(EllipsizeHeightLimit::Lines(count))
}
fn actions(card: &Banner) -> impl Iterator<Item = &(String, String)> {
    card.n.actions.iter().filter(|a| a.0 != "default").take(2)
}
pub fn height(card: &Banner) -> u32 {
    82 + if card.n.body.is_empty() {
        0
    } else if card.n.body.chars().count() > 21 || card.n.body.contains('\n') {
        42
    } else {
        23
    } + if actions(card).next().is_some() {
        40
    } else {
        0
    } + if card.progress.is_some() { 12 } else { 0 }
}

#[derive(Default)]
struct Format {
    bold: bool,
    italic: bool,
    under: bool,
    link: Option<String>,
}
fn spans(mut body: &str) -> Vec<Span<'static, String>> {
    let mut format = Format::default();
    let mut out = vec![];
    while !body.is_empty() {
        if let Some(rest) = body.strip_prefix('<')
            && let Some((tag, tail)) = rest.split_once('>')
        {
            let mut handled = true;
            match tag.trim() {
                "b" => format.bold = true,
                "/b" => format.bold = false,
                "i" => format.italic = true,
                "/i" => format.italic = false,
                "u" => format.under = true,
                "/u" => format.under = false,
                "br" | "br/" | "br /" => out.push(Span::new("\n")),
                "/a" => format.link = None,
                t if t.starts_with("a href=") => {
                    format.link = url::Url::parse(t[7..].trim_matches(['"', '\'']))
                        .ok()
                        .filter(|u| matches!(u.scheme(), "http" | "https"))
                        .map(|u| u.to_string());
                }
                t if t.starts_with("img ") => {}
                _ => handled = false,
            }
            if handled {
                body = tail;
                continue;
            }
        }
        let end = body
            .char_indices()
            .skip(1)
            .find(|(_, ch)| *ch == '<')
            .map_or(body.len(), |p| p.0);
        let chunk = body[..end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
        body = &body[end..];
        let han = |ch: char| matches!(ch as u32,0x3000..=0x303f|0x3400..=0x9fff|0xf900..=0xfaff|0xff00..=0xffef|0x20000..=0x323af);
        let mut rest = chunk.as_str();
        while let Some(first) = rest.chars().next() {
            let end = rest
                .char_indices()
                .find(|(_, ch)| han(*ch) != han(first))
                .map_or(rest.len(), |p| p.0);
            let mut font = cosmic::font::default();
            if han(first) {
                font.family = iced::font::Family::Name("OPPO Sans");
            }
            if format.bold {
                font.weight = Weight::Bold;
            }
            if format.italic {
                font.style = Style::Italic;
            }
            let mut span = Span::new(rest[..end].to_owned())
                .font(font)
                .underline(format.under || format.link.is_some());
            if let Some(link) = &format.link {
                span = span
                    .link(link.clone())
                    .color(cosmic::theme::active().cosmic().accent_text_color());
            }
            out.push(span);
            rest = &rest[end..];
        }
    }
    out
}
pub fn card(card: &Banner) -> Element<'_, Message> {
    let n = &card.n;
    let id = n.id;
    let open = Message::Click(id, "default".into());
    let mut header = w::row([])
        .align_y(Alignment::Center)
        .spacing(8)
        .push(card.icon.clone().icon().size(22))
        .push(
            w::text::caption(&n.app)
                .width(Length::Fill)
                .ellipsize(lines(1)),
        );
    if card.urgency == 2 {
        header = header.push(w::text::caption("重要").class(cosmic::theme::Text::Accent));
    }
    let close = button::icon(icon::from_name("window-close-symbolic").size(16))
        .on_press(Message::Dismiss(id));
    let mut title = w::column([])
        .spacing(3)
        .push(
            w::row([])
                .align_y(Alignment::Center)
                .push(header)
                .push(close),
        )
        .push(
            w::text::heading(&n.summary)
                .width(Length::Fill)
                .ellipsize(lines(1)),
        );
    if !n.body.is_empty() {
        title = title.push(
            iced::widget::rich_text(spans(&card.markup))
                .size(14)
                .width(Length::Fill)
                .ellipsize(lines(2))
                .on_link_click(Message::Link),
        );
    }
    let mut content = w::column([])
        .spacing(7)
        .padding([10, 14])
        .push(w::mouse_area(title).on_release(open));
    if let Some(percent) = card.progress {
        content = content.push(iced::widget::progress_bar(0.0..=100.0, percent as f32).girth(4));
    }
    let mut buttons = w::row([]).spacing(8);
    for (key, label) in actions(card) {
        let event = Message::Click(id, key.clone());
        if card.action_icons && icon_name(key) {
            buttons = buttons.push(button::icon(icon::from_name(key.clone())).on_press(event));
        } else {
            buttons = buttons
                .push(button::standard(label.chars().take(16).collect::<String>()).on_press(event));
        }
    }
    if actions(card).next().is_some() {
        content = content.push(buttons);
    }
    w::container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(cosmic::theme::Container::custom(|theme| {
            let t = theme.cosmic();
            let mut style = cosmic::theme::Container::primary(t, false);
            style.border.radius = 12.0.into();
            style.border.width = 1.0;
            style.border.color = t.primary_container_divider().into();
            style
        }))
        .into()
}
