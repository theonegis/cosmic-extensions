use gtk::{gio, glib, prelude::*};
use regex::Regex;
use rust_decimal::Decimal;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    str::FromStr,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    All,
    Apps,
    Files,
    Calc,
    Run,
}
use Mode::*;
pub const MODES: [(Mode, &str, &str, &str); 5] = [
    (All, "全部", "edit-find-symbolic", ""),
    (Apps, "应用", "view-grid-symbolic", "a"),
    (Files, "文件", "folder-symbolic", "f"),
    (Calc, "计算器", "accessories-calculator-symbolic", "="),
    (Run, "运行命令", "system-run-symbolic", "r"),
];

pub fn parse(text: &str, selected: Mode) -> (Mode, &str) {
    let t = text.trim_start();
    if let Some(rest) = t.strip_prefix(['=', '＝']) {
        return (Calc, rest.trim());
    }
    if let Some((a, b)) = t.split_once(char::is_whitespace) {
        match a.to_ascii_lowercase().as_str() {
            "a" => return (Apps, b.trim()),
            "f" => return (Files, b.trim()),
            "r" => return (Run, b.trim()),
            _ => (),
        }
    }
    (selected, t.trim())
}

pub fn command(query: &str) -> Option<Vec<String>> {
    let mut args = shell_words::split(query).ok()?;
    let first = args.first_mut()?;
    if first.is_empty() {
        return None;
    }
    if let Some(t) = first.strip_prefix("~/") {
        *first = glib::home_dir().join(t).to_string_lossy().into_owned()
    }
    Some(args)
}

pub fn files(query: &str, home: &Path) -> Option<Vec<OsString>> {
    let tool = glib::find_program_in_path("fdfind").or_else(|| glib::find_program_in_path("fd"))?;
    let mut root = home.to_owned();
    let mut pattern = query.to_string();
    if query.contains(char::is_whitespace) || query.starts_with(['\'', '"']) {
        let mut words = shell_words::split(query).ok()?;
        if words.len() == 1 {
            pattern = words.remove(0)
        } else if words.len() > 1 {
            let last = words.last()?;
            let path = if let Some(p) = last.strip_prefix("~/") {
                home.join(p)
            } else {
                PathBuf::from(last)
            };
            if path.is_dir() || last.starts_with('/') || last.starts_with("~/") {
                root = path;
                words.pop();
                pattern = words.join(" ");
            }
        }
    }
    let mut args = vec![tool.into_os_string()];
    args.extend(
        [
            "--color",
            "never",
            "--print0",
            "--max-results",
            "12",
            "--threads",
            "3",
        ]
        .map(OsString::from),
    );
    if let Some(p) = pattern.strip_prefix("glob:") {
        pattern = p.to_owned();
        args.push("--glob".into())
    } else if let Some(p) = pattern.strip_prefix("re:") {
        pattern = p.to_owned()
    } else if !pattern.starts_with('^') && !pattern.ends_with('$') {
        args.push(
            if pattern.contains(['*', '?']) {
                "--glob"
            } else {
                "--fixed-strings"
            }
            .into(),
        );
    }
    if pattern.is_empty() {
        return None;
    }
    args.extend(["--".into(), pattern.into(), root.into_os_string()]);
    Some(args)
}

pub fn normalize(s: &str) -> String {
    glib::casefold(s.nfkc().collect::<String>()).to_string()
}

#[derive(Clone)]
pub struct App {
    pub info: gio::AppInfo,
    pub title: String,
    pub id: String,
    pub settings: bool,
    pub icon: gio::Icon,
    names: Vec<String>,
}
pub fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::with_default_fallbacks(name).upcast()
}
pub fn catalog() -> Vec<App> {
    let aliases = include_str!("aliases.tsv");
    let mut apps = Vec::new();
    for info in gio::AppInfo::all() {
        let Some(id) = info.id().map(|id| id.to_string()) else {
            continue;
        };
        let ident = id.trim_end_matches(".desktop");
        let settings = ident.starts_with("com.system76.CosmicSettings.");
        if !settings && !info.should_show() {
            continue;
        }
        let mut title = info.display_name().to_string();
        let mut names = vec![
            title.clone(),
            info.name().to_string(),
            ident.rsplit('.').next().unwrap_or(ident).to_owned(),
        ];
        if let Some(desktop) = info.downcast_ref::<gio_unix::DesktopAppInfo>() {
            names.extend(desktop.keywords().into_iter().map(|k| k.to_string()));
            let key = glib::KeyFile::new();
            if let Some(path) = desktop.filename()
                && key
                    .load_from_file(path, glib::KeyFileFlags::KEEP_TRANSLATIONS)
                    .is_ok()
            {
                for lang in ["zh_CN", "en"] {
                    if let Ok(local) = key.locale_string("Desktop Entry", "Name", Some(lang)) {
                        if settings && lang == "zh_CN" {
                            title = local.to_string()
                        }
                        names.push(local.to_string());
                    }
                }
            }
        }
        for line in aliases.lines() {
            if let Some((i, a)) = line.split_once('\t')
                && i == ident
            {
                names.extend(a.split_whitespace().map(String::from))
            }
        }
        let icon = info
            .icon()
            .unwrap_or_else(|| themed("application-x-executable"));
        let mut names: Vec<_> = names.iter().map(|s| normalize(s)).collect();
        names.sort();
        names.dedup();
        apps.push(App {
            info,
            id,
            title,
            settings,
            names,
            icon,
        });
    }
    apps.sort_by_cached_key(|a| (glib::CollationKey::from(normalize(&a.title)), a.id.clone()));
    apps
}

// Transliterate one batch off the UI thread. Join by index only for this catalog generation.
pub fn han_names(apps: &[App]) -> Vec<(usize, String)> {
    let han = Regex::new("[一-鿿]{2,}").unwrap();
    let mut result = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        for part in app.names.iter().flat_map(|s| han.find_iter(s)) {
            result.push((index, part.as_str().to_owned()))
        }
    }
    result
}
pub fn apply_pinyin(apps: &mut [App], input: &[(usize, String)], latin: &str) {
    for ((idx, _), v) in input.iter().zip(latin.lines()) {
        apps[*idx].names.push(v.replace(' ', ""));
        apps[*idx].names.push(
            v.split_whitespace()
                .filter_map(|w| w.chars().next())
                .collect(),
        )
    }
}
pub fn matches(apps: &[App], query: &str, only_apps: bool) -> Vec<usize> {
    let q = normalize(query);
    let words: Vec<_> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits = vec![];
    for (i, a) in apps.iter().enumerate() {
        if only_apps && a.settings {
            continue;
        }
        let score: Option<usize> = words
            .iter()
            .map(|w| {
                a.names
                    .iter()
                    .filter_map(|n| {
                        if n == w {
                            Some(0)
                        } else if n.starts_with(w) {
                            Some(1)
                        } else if n.contains(w) {
                            Some(2)
                        } else {
                            None
                        }
                    })
                    .min()
            })
            .sum();
        if let Some(score) = score {
            let t = normalize(&a.title);
            let rank = if t == q {
                0
            } else if t.starts_with(words[0]) {
                1
            } else {
                2
            };
            hits.push((rank, score, a.settings, t.chars().count(), &a.title, i))
        }
    }
    hits.sort();
    hits.into_iter().map(|(_, _, _, _, _, i)| i).collect()
}

// A small checked decimal grammar. No evaluation of program text.
pub fn calculate(text: &str) -> Option<String> {
    let s: String = text
        .nfkc()
        .map(|c| match c {
            '×' => '*',
            '÷' => '/',
            '−' => '-',
            _ => c,
        })
        .collect();
    if s.len() > 192 || !s.is_ascii() {
        return None;
    }
    let mut rest = s.as_str();
    let result = expr(&mut rest, 0)?;
    rest.trim()
        .is_empty()
        .then(|| result.normalize().to_string())
}
fn expr(input: &mut &str, min: u8) -> Option<Decimal> {
    *input = input.trim_start();
    let mut x = match *input.as_bytes().first()? {
        b'(' => {
            *input = &input[1..];
            let n = expr(input, 0)?;
            *input = input.trim_start().strip_prefix(')')?;
            n
        }
        b'+' | b'-' => {
            let neg = input.starts_with('-');
            *input = &input[1..];
            let n = expr(input, 5)?;
            if neg { -n } else { n }
        }
        _ => {
            let len = input
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            let n = Decimal::from_str(&input[..len]).ok()?;
            *input = &input[len..];
            n
        }
    };
    loop {
        *input = input.trim_start();
        let (op, prec, len) = match input.as_bytes() {
            [b'*', b'*', ..] => (b'^', 6, 2),
            [b'/', b'/', ..] => (b'F', 3, 2),
            [op @ (b'+' | b'-'), ..] => (*op, 1, 1),
            [op @ (b'*' | b'/' | b'%'), ..] => (*op, 3, 1),
            [b'^', ..] => (b'^', 6, 1),
            _ => break,
        };
        if prec < min {
            break;
        }
        *input = &input[len..];
        let y = expr(input, if op == b'^' { prec } else { prec + 1 })?;
        x = match op {
            b'+' => x.checked_add(y)?,
            b'-' => x.checked_sub(y)?,
            b'*' => x.checked_mul(y)?,
            b'/' => x.checked_div(y)?,
            b'F' => x.checked_div(y)?.trunc(),
            b'%' => x.checked_rem(y)?,
            _ => {
                let n: i32 = y.try_into().ok()?;
                if y.fract() != Decimal::ZERO || n.unsigned_abs() > 1000 {
                    return None;
                }
                let mut r = Decimal::ONE;
                for _ in 0..n.unsigned_abs() {
                    r = r.checked_mul(x)?
                }
                if n < 0 {
                    Decimal::ONE.checked_div(r)?
                } else {
                    r
                }
            }
        }
    }
    Some(x)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math() {
        for (s, r) in [
            ("-2^2", "-4"),
            ("2×（5−3）÷4", "1"),
            ("(18+6)*7", "168"),
            ("0.1+0.2", "0.3"),
            ("2^-2", "0.25"),
        ] {
            assert_eq!(calculate(s).as_deref(), Some(r))
        }
        for s in ["", "open(1)", "42.__class__", "1/0", "1 2", "2^999999", "x"] {
            assert!(calculate(s).is_none())
        }
    }
    #[test]
    fn input() {
        assert_eq!(parse("a firefox", Files), (Apps, "firefox"));
        assert_eq!(parse("f ", All), (Files, ""));
        assert_eq!(parse("＝ 2 + 3", All), (Calc, "2 + 3"));
        assert_eq!(
            command("echo \"two words\" | cat").unwrap(),
            ["echo", "two words", "|", "cat"]
        );
        assert!(command("echo '").is_none())
    }
    #[test]
    fn filenames() {
        let args = files("\"Project Brief\" \"/tmp/Team Notes\"", Path::new("/tmp")).unwrap();
        assert_eq!(args[args.len() - 2], "Project Brief");
        assert_eq!(args.last().unwrap(), "/tmp/Team Notes");
    }
}
