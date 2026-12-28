//! The nested Wayland compositor in cosmic-panel does not advertise text-input-v3.
//! Ask Fcitx only for events belonging to the focused city field. Feed commits
//! back through the original widget, so selection and cursor handling stay native.
use super::Msg;
use cosmic::{
    Element, Renderer, Theme,
    iced::{
        Event, Length, Rectangle, Size, Subscription,
        core::{
            Clipboard, Layout, Shell, Widget, input_method, layout, mouse, renderer,
            widget::{Operation, Tree, tree},
        },
        futures::{Stream, StreamExt, channel::mpsc},
        keyboard::{Event as KeyEvent, Key, key::Named},
    },
};
use std::{
    sync::mpsc as sync,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use zbus::{
    Proxy,
    zvariant::{OwnedObjectPath, OwnedValue},
};

const SERVICE: &str = "org.freedesktop.portal.Fcitx";
const CLIENT_PANEL: u64 = 1 << 39;
type Reply = (Vec<String>, bool);
#[derive(Debug)]
struct Request {
    sym: u32,
    state: u32,
    release: bool,
    reply: sync::Sender<Reply>,
}
#[derive(Clone, Debug)]
pub struct Input(UnboundedSender<Request>);

pub fn subscription() -> Subscription<Msg> {
    Subscription::run(connect)
}

fn connect() -> impl Stream<Item = Msg> {
    let (out, events) = mpsc::unbounded();
    std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            let _ = runtime.block_on(serve(out));
        }
    });
    events
}

async fn serve(out: mpsc::UnboundedSender<Msg>) -> zbus::Result<()> {
    let bus = zbus::connection::Builder::session()?
        .method_timeout(Duration::from_millis(300))
        .build()
        .await?;
    let im = Proxy::new(
        &bus,
        SERVICE,
        "/org/freedesktop/portal/inputmethod",
        "org.fcitx.Fcitx.InputMethod1",
    )
    .await?;
    let (path, _): (OwnedObjectPath, Vec<u8>) = im
        .call(
            "CreateInputContext",
            &vec![("program", "cosmic-weather"), ("display", "wayland:")],
        )
        .await?;
    let context = Proxy::new(&bus, SERVICE, path, "org.fcitx.Fcitx.InputContext1").await?;
    let mut ui = context.receive_signal("UpdateClientSideUI").await?;
    context
        .call::<_, _, ()>("SetCapability", &CLIENT_PANEL)
        .await?;
    context.call::<_, _, ()>("FocusIn", &()).await?;
    let (tx, mut keys): (UnboundedSender<Request>, UnboundedReceiver<Request>) =
        unbounded_channel();
    if out.unbounded_send(Msg::Connected(Input(tx))).is_err() {
        return Ok(());
    }
    let start = Instant::now();
    loop {
        tokio::select! {
            request=keys.recv()=> {
                let Some(request)=request else {break};
                let time=start.elapsed().as_millis() as u32;
                let (events,mut handled):(Vec<(u32,OwnedValue)>,bool)=context.call("ProcessKeyEventBatch",
                    &(request.sym,0u32,request.state,request.release,time)).await?;
                let mut commits=Vec::new();
                for (kind,value) in events {
                    match kind {
                        0=>if let Ok(text)=String::try_from(value){commits.push(text)},
                        2=>handled=false,
                        _=>{}
                    }
                }
                if request.reply.send((commits,handled)).is_err(){break}
            }
            signal=ui.next()=>{
                let Some(signal)=signal else{break};
                type Text=Vec<(String,i32)>;
                type Panel=(Text,i32,Text,Text,Vec<(String,String)>,i32,i32,bool,bool);
                let (preedit,_,upper,_,items,_,_,_,_):Panel=signal.body().deserialize()?;
                let mut line=preedit.into_iter().chain(upper).map(|(s,_)|s).collect::<String>();
                for (label,word) in items {line.push_str(&format!("  {label}{word}"))}
                if out.unbounded_send(Msg::Candidates(line)).is_err(){break}
            }
        }
        if keys.is_closed() {
            break;
        }
    }
    Ok(())
}

fn key(event: &KeyEvent) -> Option<(u32, u32, bool)> {
    let (key, mods, release) = match event {
        KeyEvent::KeyPressed {
            modified_key,
            modifiers,
            ..
        } => (modified_key, modifiers, false),
        KeyEvent::KeyReleased {
            modified_key,
            modifiers,
            ..
        } => (modified_key, modifiers, true),
        _ => return None,
    };
    let sym = match key.as_ref() {
        Key::Character(s) if s.len() == 1 => s.as_bytes()[0] as u32,
        Key::Named(n) => match n {
            Named::Backspace => 0xff08,
            Named::Tab => 0xff09,
            Named::Enter => 0xff0d,
            Named::Escape => 0xff1b,
            Named::Delete => 0xffff,
            Named::Home => 0xff50,
            Named::End => 0xff57,
            Named::ArrowLeft => 0xff51,
            Named::ArrowUp => 0xff52,
            Named::ArrowRight => 0xff53,
            Named::ArrowDown => 0xff54,
            Named::PageUp => 0xff55,
            Named::PageDown => 0xff56,
            Named::Shift => 0xffe1,
            Named::Control => 0xffe3,
            _ => return None,
        },
        _ => return None,
    };
    let state = mods.shift() as u32
        | (mods.control() as u32) << 2
        | (mods.alt() as u32) << 3
        | (mods.logo() as u32) << 6;
    Some((sym, state, release))
}

pub fn field<'a>(query: &'a str, input: Option<&'a Input>) -> Element<'a, Msg> {
    let inner = cosmic::widget::text_input("输入城市名或拼音", query)
        .on_input(Msg::Input)
        .on_submit(|_| Msg::Search)
        .on_focus(Msg::Focus(true))
        .on_unfocus(Msg::Focus(false))
        .into();
    Element::new(Field { inner, input })
}
struct Field<'a> {
    inner: Element<'a, Msg>,
    input: Option<&'a Input>,
}
impl Widget<Msg, Theme, Renderer> for Field<'_> {
    fn tag(&self) -> tree::Tag {
        self.inner.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.inner.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.inner.as_widget().children()
    }
    fn diff(&mut self, tree: &mut Tree) {
        self.inner.as_widget_mut().diff(tree)
    }
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.inner.as_widget_mut().layout(tree, r, limits)
    }
    fn draw(
        &self,
        tree: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        view: &Rectangle,
    ) {
        self.inner
            .as_widget()
            .draw(tree, r, theme, style, layout, cursor, view)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        r: &Renderer,
        op: &mut dyn Operation,
    ) {
        self.inner.as_widget_mut().operate(tree, layout, r, op)
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        view: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.inner
            .as_widget()
            .mouse_interaction(tree, layout, cursor, view, r)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        view: &Rectangle,
    ) {
        if let (Some(input), Event::Keyboard(k)) = (self.input, event)
            && tree
                .state
                .downcast_ref::<cosmic::widget::text_input::State>()
                .is_focused()
            && let Some((sym, state, release)) = key(k)
        {
            let (reply, rx) = sync::channel();
            if input
                .0
                .send(Request {
                    sym,
                    state,
                    release,
                    reply,
                })
                .is_ok()
                && let Ok((commits, handled)) = rx.recv_timeout(Duration::from_millis(200))
            {
                if !commits.is_empty() {
                    self.inner.as_widget_mut().update(
                        tree,
                        &Event::InputMethod(input_method::Event::Commit(commits.concat())),
                        layout,
                        cursor,
                        r,
                        clipboard,
                        shell,
                        view,
                    );
                }
                if handled {
                    shell.capture_event();
                    return;
                }
            }
        }
        self.inner
            .as_widget_mut()
            .update(tree, event, layout, cursor, r, clipboard, shell, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::keyboard::{
        Location, Modifiers,
        key::{Code, Physical},
    };

    #[test]
    fn trigger_and_release_use_fcitx_masks() {
        let event = KeyEvent::KeyReleased {
            key: Key::Character(" ".into()),
            modified_key: Key::Character(" ".into()),
            physical_key: Physical::Code(Code::Space),
            location: Location::Standard,
            modifiers: Modifiers::CTRL,
        };
        assert_eq!(key(&event), Some((32, 4, true)));
    }

    #[test]
    fn unicode_text_is_not_sent_back_for_composition() {
        let event = KeyEvent::KeyPressed {
            key: Key::Character("沪".into()),
            modified_key: Key::Character("沪".into()),
            physical_key: Physical::Code(Code::KeyH),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: Some("沪".into()),
            repeat: false,
        };
        assert_eq!(key(&event), None);
    }
}
