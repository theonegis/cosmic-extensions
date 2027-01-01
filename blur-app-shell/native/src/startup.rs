// SPDX-License-Identifier: GPL-3.0-only
//! xdg-shell has no dedicated splash role. Keep hints, never window titles.
#[derive(Default)]
pub struct Startup {
    pub attached: bool,
    pub parent: bool,
    pub min: (u32, u32),
    pub max: (u32, u32),
    pub tagged: bool,
    pub splash_id: bool,
    pub main: bool,
    titled: bool,
    title_splash: bool,
}

pub fn splash_marker(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|word| {
        word.eq_ignore_ascii_case("splash")
            || word.eq_ignore_ascii_case("splashscreen")
            || word.eq_ignore_ascii_case("splashwindow")
            || matches!(word, "闪屏" | "启动画面" | "启动界面" | "启动页")
    })
}

impl Startup {
    pub fn title(&mut self, text: &str) {
        // Never treat later browser tab or document changes as another launch.
        if self.main {
            return;
        }
        let text = text.trim().trim_end_matches(['.', '…']).trim_end();
        self.titled = !text.is_empty();
        self.title_splash = text.split(['-', '—', '|', ':', '：']).any(|part| {
            let part = part.trim().trim_end_matches(['.', '…']).trim_end();
            matches!(
                part,
                "闪屏"
                    | "启动画面"
                    | "启动界面"
                    | "启动页"
                    | "正在启动"
                    | "正在加载"
                    | "启动中"
                    | "加载中"
                    | "初始化中"
                    | "正在初始化"
            ) || [
                "splash",
                "splash screen",
                "splashscreen",
                "loading",
                "starting",
                "initializing",
                "starting up",
            ]
            .iter()
            .any(|word| part.eq_ignore_ascii_case(word))
        });
    }

    // Decoration negotiation happens on the first, bufferless commit.
    pub fn splash(&self) -> bool {
        if self.tagged || self.splash_id {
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
        self.title_splash || card
    }

    pub fn ready(&mut self) -> bool {
        if !self.attached || self.splash() {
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
    fn splash_to_main_and_later_tab_changes() {
        for label in [
            "Example — Splash Screen",
            "Loading...",
            "启动画面",
            "正在启动…",
            "编辑器 - 加载中",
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
        assert!(
            Startup {
                parent: true,
                ..fixed()
            }
            .ready()
        );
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
        login.title("微信");
        assert!(login.ready());
        let mut card = fixed();
        assert!(!card.ready());
        card.max = (0, 0);
        assert!(card.ready());
    }
}
