// SPDX-License-Identifier: GPL-3.0-only
//! xdg-shell has no dedicated splash role. Keep hints, never window titles.
#[derive(Default)]
pub struct Startup {
    pub attached: bool,
    pub parent: bool,
    pub modal: bool,
    pub min: (u32, u32),
    pub max: (u32, u32),
    pub tag: Hint,
    pub app_id: Hint,
    pub main: bool,
    titled: bool,
    title_hint: Hint,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Hint {
    #[default]
    Unknown,
    Splash,
    Auxiliary,
}

impl Hint {
    fn label(text: &str) -> Self {
        match text.to_ascii_lowercase().as_str() {
            "splash" | "splash screen" | "splashscreen" | "splashwindow" | "闪屏" | "启动画面"
            | "启动界面" | "启动页" => Self::Splash,
            "login" | "log in" | "sign in" | "signin" | "登录" | "账号登录" | "帐号登录"
            | "扫码登录" | "用户登录" | "dialog" | "modal" | "popup" | "contextmenu"
            | "context menu" | "上下文菜单" | "右键菜单" | "提示" | "对话框" => {
                Self::Auxiliary
            }
            _ => Self::Unknown,
        }
    }

    pub fn marker(text: &str) -> Self {
        let label = Self::label(text);
        if label != Self::Unknown {
            return label;
        }
        text.split(|c: char| !c.is_alphanumeric())
            .map(Self::label)
            .find(|hint| *hint != Self::Unknown)
            .unwrap_or_default()
    }
}

impl Startup {
    pub fn title(&mut self, text: &str) {
        // Never treat later browser tab or document changes as another launch.
        if self.main {
            return;
        }
        let text = text.trim().trim_end_matches(['.', '…']).trim_end();
        self.titled = !text.is_empty();
        self.title_hint = text
            .split(['-', '—', '–', '|', ':', '：'])
            .map(|part| {
                let part = part.trim().trim_end_matches(['.', '…']).trim_end();
                if matches!(
                    part,
                    "正在启动" | "正在加载" | "启动中" | "加载中" | "初始化中" | "正在初始化"
                ) || ["loading", "starting", "initializing", "starting up"]
                    .iter()
                    .any(|word| part.eq_ignore_ascii_case(word))
                {
                    Hint::Splash
                } else {
                    Hint::label(part)
                }
            })
            .find(|hint| *hint != Hint::Unknown)
            .unwrap_or_default();
    }

    // Decoration negotiation happens on the first, bufferless commit.
    pub fn splash(&self) -> bool {
        if self.tag == Hint::Splash || self.app_id == Hint::Splash {
            return true;
        }
        if self.main {
            return false;
        }
        // Untitled fixed landscape cards are common for Qt launch screens.
        // Don't exclude ordinary small resizable windows or child dialogs.
        let (width, height) = self.min;
        let card = !self.parent
            && !self.titled
            && self.min == self.max
            && (240..=960).contains(&width)
            && (100..=600).contains(&height)
            && width > height;
        self.title_hint == Hint::Splash || card
    }

    // A dialog object alone is not a modal hint (GTK also creates one for
    // ordinary windows). Recheck mutable roles even after the first frame.
    pub fn primary(&self) -> bool {
        !self.parent
            && !self.modal
            && (self.max == (0, 0) || self.min != self.max)
            && self.tag != Hint::Auxiliary
            && self.app_id != Hint::Auxiliary
            && self.title_hint != Hint::Auxiliary
            && !self.splash()
    }

    pub fn ready(&mut self) -> bool {
        if !self.attached || !self.primary() {
            return false;
        }
        self.main = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_to_main_and_later_tab_changes() {
        for label in [
            "Example — Splash Screen",
            "Loading...",
            "启动画面",
            "正在启动…",
            "编辑器 - 加载中",
            "Sign in – Example",
            "登录",
            "Example - 提示",
            "Context Menu",
        ] {
            let mut view = Startup::default();
            assert!(!view.ready()); // Initial bufferless xdg_surface.commit
            view.title(label);
            view.attached = true;
            assert!(!view.ready(), "{label}");
            assert!(!view.ready());
            view.title("Editor");
            assert!(view.ready());
            view.title(label);
            assert!(view.ready());
        }
        for label in [
            "Unsplash",
            "login.txt",
            "登录说明",
            "Dialogues",
            "splash.png",
            "启动画面.docx",
            "Loading data in Rust",
        ] {
            let mut view = Startup {
                attached: true,
                ..Default::default()
            };
            view.title(label);
            assert!(view.ready(), "{label}");
        }
    }

    #[test]
    fn only_fixed_untitled_landscape_cards_are_inferred() {
        let fixed = || Startup {
            attached: true,
            min: (480, 320),
            max: (480, 320),
            ..Default::default()
        };
        assert!(!fixed().ready());
        let mut child = Startup {
            parent: true,
            ..fixed()
        };
        assert!(!child.splash());
        assert!(!child.ready());
        assert!(
            Startup {
                min: (0, 0),
                ..fixed()
            }
            .ready()
        );
        assert!(
            Startup {
                max: (0, 0),
                ..fixed()
            }
            .ready()
        );
        let mut login = fixed();
        login.title("Sign in");
        assert!(!login.splash());
        assert!(!login.ready());
        let mut card = fixed();
        assert!(!card.ready());
        card.max = (0, 0);
        assert!(card.ready());
        card.max = card.min;
        assert!(!card.ready());
        card.max = (0, 0);
        assert!(card.ready());
    }
}
