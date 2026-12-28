// SPDX-License-Identifier: GPL-3.0-only
include!("../../cosmic-icon-fix/resolver.rs");

// The switcher's pinned libcosmic still reads CosmicTk/v1/icon_theme.
// Current COSMIC stores separate themes for light and dark mode.
pub fn current_theme(fallback: String) -> String {
    use cosmic::cosmic_config::{Config, ConfigGet};
    let theme = Config::new("com.system76.CosmicTheme.Mode", 1)
        .and_then(|c| c.get::<bool>("is_dark"))
        .map(|dark| if dark { "Dark" } else { "Light" })
        .and_then(|mode| Config::new(&format!("com.system76.CosmicTheme.{mode}"), 2))
        .and_then(|c| c.get::<String>("icon_theme"));
    theme
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
}
