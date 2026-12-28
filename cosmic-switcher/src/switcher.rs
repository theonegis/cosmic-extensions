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

pub fn page(selected: usize, total: usize, capacity: usize) -> std::ops::Range<usize> {
    let len = capacity.max(1).min(total);
    let start = selected.saturating_sub(len / 2).min(total - len);
    start..start + len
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
    fn routing() {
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
