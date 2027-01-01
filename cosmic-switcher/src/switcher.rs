// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Apps,
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Modifier,
    Explicit,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Overview,
    Cycle {
        mode: Mode,
        reverse: bool,
        release: Release,
    },
    Commit(Mode),
    Cancel,
    Daemon,
}

impl Action {
    pub fn parse(name: &str) -> Option<Self> {
        let (base, reverse) = name
            .strip_suffix("-prev")
            .map_or((name, false), |base| (base, true));
        let mode = match base {
            "overview" if !reverse => return Some(Self::Overview),
            "apps" | "mapped" => Mode::Apps,
            "windows" | "manual" | "mapped-windows" => Mode::Windows,
            "commit" if !reverse => return Some(Self::Commit(Mode::Apps)),
            "windows-commit" if !reverse => return Some(Self::Commit(Mode::Windows)),
            "cancel" if !reverse => return Some(Self::Cancel),
            "daemon" if !reverse => return Some(Self::Daemon),
            _ => return None,
        };
        Some(Self::Cycle {
            mode,
            reverse,
            release: match base {
                "mapped" | "mapped-windows" => Release::Explicit,
                "manual" => Release::Manual,
                _ => Release::Modifier,
            },
        })
    }
}

// Input is already in focus order. Unknown IDs must not collapse into one app.
pub fn order<'a, T>(items: impl Iterator<Item = (T, &'a str)>, mode: Mode) -> Vec<T> {
    let mut seen = HashSet::new();
    items
        .filter_map(|(handle, id)| {
            (mode == Mode::Windows || id.is_empty() || seen.insert(id)).then_some(handle)
        })
        .collect()
}

pub fn cycle(index: usize, count: usize, reverse: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if reverse {
        (index + count - 1) % count
    } else {
        (index + 1) % count
    }
}

// A batch can report the new window first, then repeat the old window's
// previous state many times before clearing it. Only promote on a rising edge.
pub fn focus_index(position: Option<usize>, was_active: bool, active: bool, len: usize) -> usize {
    if active && !was_active {
        0
    } else {
        position.unwrap_or(len)
    }
}

pub fn page(selected: usize, total: usize, capacity: usize) -> std::ops::Range<usize> {
    let len = capacity.max(1).min(total);
    let start = selected.saturating_sub(len / 2).min(total - len);
    start..start + len
}

/// Logical pixels. Include button padding, row gaps and a desktop margin.
/// Capture only the visible page, even with dozens of open windows.
pub struct Layout {
    pub columns: usize,
    pub capacity: usize,
    pub tile_width: u16,
}

impl Layout {
    // Keep the transparent Wayland buffer close to the panel size instead of
    // allocating and repainting a full HiDPI monitor for a small icon strip.
    pub fn surface_size(&self, mode: Mode, count: usize) -> (u32, u32) {
        let width = u32::from(self.tile_width);
        let rows = count.min(self.capacity).div_ceil(self.columns) as u32;
        let height = match mode {
            Mode::Apps => width + 108,
            Mode::Windows => rows * ((width * 9).div_ceil(16) + 72) + 48,
        };
        (self.columns as u32 * (width + 32) + 48, height)
    }
}

pub fn layout(mode: Mode, (width, height): (i32, i32), count: usize) -> Layout {
    let available = (width - 80).max(100) as usize;
    let count = count.max(1);
    match mode {
        Mode::Apps => {
            // A single row. Shrink icons before resorting to scrolling.
            let columns = count.min((available / 86).max(1));
            let tile_width = (available / columns - 32).min(96) as u16;
            Layout {
                columns,
                capacity: columns,
                tile_width,
            }
        }
        Mode::Windows => {
            let across = (available / 292).clamp(1, 4);
            let rows = if height >= 560 && count > across {
                2
            } else {
                1
            };
            let capacity = across * rows;
            let columns = count.min(capacity).div_ceil(rows);
            let vertical = ((height - 80).max(180) as usize / rows).saturating_sub(66);
            let tile_width = (available / columns - 32).min(vertical * 16 / 9).min(352) as u16;
            Layout {
                columns,
                capacity,
                tile_width,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_recent_window_represents_each_app() {
        let items = [
            (4, "browser"),
            (2, "terminal"),
            (1, "browser"),
            (3, ""),
            (5, ""),
        ];
        assert_eq!(order(items.into_iter(), Mode::Apps), [4, 2, 3, 5]);
        assert_eq!(order(items.into_iter(), Mode::Windows), [4, 2, 1, 3, 5]);
    }

    #[test]
    fn both_directions_wrap() {
        assert_eq!(cycle(0, 3, true), 2);
        assert_eq!(cycle(2, 3, false), 0);
        assert_eq!(cycle(0, 1, false), 0);
        assert_eq!(cycle(0, 0, true), 0);
    }

    #[test]
    fn selected_tile_always_visible() {
        for i in 0..24 {
            for capacity in 1..30 {
                let range = page(i, 24, capacity);
                assert!(range.contains(&i) && range.end <= 24 && range.len() <= capacity);
            }
        }
    }

    #[test]
    fn stale_activated_updates_do_not_undo_a_focus_change() {
        let mut order = vec![0, 1, 2];
        let mut active = [true, false, false];
        for (id, state) in [(1, true), (0, true), (0, true), (0, false)] {
            let pos = order.iter().position(|&item| item == id);
            let next = focus_index(pos, active[id], state, order.len());
            order.remove(pos.unwrap());
            order.insert(next, id);
            active[id] = state;
        }
        assert_eq!(order, [1, 0, 2]);
        assert_eq!(focus_index(None, false, false, 3), 3);
        assert_eq!(focus_index(None, false, true, 3), 0);
    }

    #[test]
    fn layouts_fit_and_only_window_mode_wraps() {
        for count in 1..40 {
            for width in [640, 1024, 1560, 2560] {
                let apps = layout(Mode::Apps, (width, 940), count);
                assert_eq!(apps.columns, apps.capacity);
                assert!(apps.columns * (apps.tile_width as usize + 32) <= width as usize);
                let windows = layout(Mode::Windows, (width, 940), count);
                assert!(count.min(windows.capacity) <= 2 * windows.columns);
                assert!(windows.columns * (windows.tile_width as usize + 32) <= width as usize);
                assert!(windows.capacity <= 8);
                for mode in [Mode::Windows, Mode::Apps] {
                    for height in [480, 560, 940] {
                        let (w, h) = layout(mode, (width, height), count).surface_size(mode, count);
                        assert!(w <= width as u32 && h <= height as u32);
                    }
                }
            }
        }
        assert_eq!(layout(Mode::Windows, (1560, 940), 5).columns, 3);
        assert_eq!(layout(Mode::Windows, (1560, 480), 5).capacity, 4);
    }

    #[test]
    fn routing() {
        assert_eq!(Action::parse("overview"), Some(Action::Overview));
        assert_eq!(Action::parse("overview-prev"), None);
        assert_eq!(
            Action::parse("mapped-prev"),
            Some(Action::Cycle {
                mode: Mode::Apps,
                reverse: true,
                release: Release::Explicit
            })
        );
        assert_eq!(
            Action::parse("windows"),
            Some(Action::Cycle {
                mode: Mode::Windows,
                reverse: false,
                release: Release::Modifier
            })
        );
        assert_eq!(Action::parse("commit-prev"), None);
        assert_eq!(
            Action::parse("windows-commit"),
            Some(Action::Commit(Mode::Windows))
        );
        assert_eq!(Action::parse("commit"), Some(Action::Commit(Mode::Apps)));
        assert_eq!(
            Action::parse("mapped-windows-prev"),
            Some(Action::Cycle {
                mode: Mode::Windows,
                reverse: true,
                release: Release::Explicit
            })
        );
        assert_eq!(
            Action::parse("manual"),
            Some(Action::Cycle {
                mode: Mode::Windows,
                reverse: false,
                release: Release::Manual
            })
        );
    }
}
