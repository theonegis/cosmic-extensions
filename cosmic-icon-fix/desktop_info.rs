// SPDX-License-Identifier: GPL-3.0-only
include!("resolver.rs");

pub fn icons(ids: HashSet<String>, theme: &str) -> HashMap<String, PathBuf> {
    lookup(ids, theme)
        .into_iter()
        .filter_map(|(id, info)| info.icon.map(|path| (id, path)))
        .collect()
}
