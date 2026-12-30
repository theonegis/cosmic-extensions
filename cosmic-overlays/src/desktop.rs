// User overrides only. Never edit package-managed entries or links' targets.
use gtk::{gio, glib, prelude::*};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FAVORITES: &str = "cosmic/com.system76.CosmicAppList/v1/favorites";

fn stem(id: &str) -> Result<&str> {
    match id.strip_suffix(".desktop") {
        Some(name) if !name.is_empty() && !id.contains(['/', '\0', '\n', '\r']) => Ok(name),
        _ => Err("无效的应用标识".into()),
    }
}

fn favorite(path: &Path, defaults: &Path, id: &str, requested: Option<bool>) -> Result<bool> {
    let name = stem(id)?;
    let file = gio::File::for_path(path);
    let (mut list, etag): (Vec<String>, _) = match file.load_contents(gio::Cancellable::NONE) {
        Ok((bytes, etag)) => (ron::de::from_bytes(&bytes)?, etag),
        Err(e) if e.matches(gio::IOErrorEnum::NotFound) => {
            (ron::de::from_bytes(&fs::read(defaults)?)?, None)
        }
        Err(e) => return Err(e.into()),
    };
    let matches = |s: &String| s == name || s == id;
    let before = list.iter().any(matches);
    let Some(wanted) = requested.filter(|v| *v != before) else {
        return Ok(before);
    };
    if wanted {
        list.push(name.to_owned())
    } else {
        list.retain(|s| !matches(s))
    }
    let data = ron::ser::to_string_pretty(&list, ron::ser::PrettyConfig::default())?;
    fs::create_dir_all(path.parent().unwrap())?;
    if path.is_symlink() {
        return Err("保留自定义配置链接".into());
    }
    // Reject concurrent changes from the Dock instead of overwriting them.
    file.replace_contents(
        data.as_bytes(),
        etag.as_deref(),
        false,
        gio::FileCreateFlags::NONE,
        gio::Cancellable::NONE,
    )?;
    Ok(wanted)
}

pub fn pinned(id: &str, requested: Option<bool>) -> Result<bool> {
    favorite(
        &glib::user_config_dir().join(FAVORITES),
        &Path::new("/usr/share").join(FAVORITES),
        id,
        requested,
    )
}

fn applications() -> PathBuf {
    glib::user_data_dir().join("applications")
}

const MARK: &str = "# cosmic-app-grid hidden ";
fn checksum(data: &str) -> glib::GString {
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, data.as_bytes()).unwrap()
}

fn override_entry(dir: &Path, id: &str, source: Option<&Path>) -> Result<()> {
    stem(id)?;
    let path = dir.join(id);
    let original = dir.join(format!(".{id}.cosmic-original"));
    let Some(source) = source else {
        // Only undo our own unchanged override.
        let data = fs::read_to_string(&path)?;
        let (header, body) = data.split_once('\n').ok_or("未找到隐藏记录")?;
        if header != format!("{MARK}{}", checksum(body)) || path.is_symlink() {
            return Err("隐藏记录已被修改，已保留原文件".into());
        }
        if body.starts_with("# local\n") {
            fs::rename(original, path)?;
        } else {
            fs::remove_file(path)?;
        }
        return Ok(());
    };
    fs::create_dir_all(dir)?;
    let local = path.try_exists()? || path.is_symlink();
    if local && fs::read_to_string(&path)?.starts_with(MARK) {
        return Ok(());
    }
    // Preserve localized names, actions and icon for other consumers (e.g. Dock).
    let entry = glib::KeyFile::new();
    entry.load_from_file(
        if local { &path } else { source },
        glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS,
    )?;
    entry.set_boolean("Desktop Entry", "Hidden", true);
    entry.set_boolean("Desktop Entry", "NoDisplay", true);
    let kind = if local { "local" } else { "override" };
    let body = format!("# {kind}\n{}", entry.to_data());
    let data = format!("{MARK}{}\n{body}", checksum(&body));
    // Link the original instead of writing through symlinks or overwriting
    // existing backups. REPLACE_DESTINATION swaps only the directory entry.
    if local {
        fs::hard_link(&path, &original)?;
    }
    if let Err(e) = gio::File::for_path(&path).replace_contents(
        data.as_bytes(),
        None,
        false,
        gio::FileCreateFlags::REPLACE_DESTINATION,
        gio::Cancellable::NONE,
    ) {
        if local {
            let _ = fs::remove_file(original);
        }
        return Err(e.into());
    }
    Ok(())
}

pub fn hide(id: &str) -> Result<()> {
    let source = gio_unix::DesktopAppInfo::new(id)
        .and_then(|a| a.filename())
        .ok_or("应用已移除")?;
    override_entry(&applications(), id, Some(&source))
}
pub fn unhide(id: &str) -> Result<()> {
    override_entry(&applications(), id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hide_restore() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("grid-hide-{}", glib::uuid_string_random()));
        fs::create_dir(&dir)?;
        let path = dir.join("test.desktop");
        let target = dir.join("package");
        fs::write(
            &target,
            "[Desktop Entry]\nType=Application\nName=Example\nExec=true\n",
        )?;
        for kind in 0..3 {
            if kind == 1 {
                fs::copy(&target, &path)?;
            }
            if kind == 2 {
                std::os::unix::fs::symlink(&target, &path)?;
            }
            override_entry(&dir, "test.desktop", Some(&target))?;
            override_entry(&dir, "test.desktop", Some(&target))?;
            let text = fs::read_to_string(&path)?;
            assert!(text.contains("Hidden=true\nNoDisplay=true"));
            assert!(!fs::read_to_string(&target)?.contains("Hidden"));
            assert!(text.contains("Exec=true"));
            fs::write(&path, format!("{text}# edited"))?;
            assert!(override_entry(&dir, "test.desktop", None).is_err());
            fs::write(&path, text)?;
            override_entry(&dir, "test.desktop", None)?;
            assert_eq!(path.exists(), kind != 0);
            if kind != 0 {
                assert_eq!(path.is_symlink(), kind == 2);
                assert_eq!(fs::read(&path)?, fs::read(&target)?);
                assert!(override_entry(&dir, "test.desktop", None).is_err());
                fs::remove_file(&path)?;
            }
        }
        assert!(override_entry(&dir, "../test.desktop", Some(&target)).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn dock_toggles_in_order() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("grid-dock-{}", glib::uuid_string_random()));
        fs::create_dir(&dir)?;
        let path = dir.join("favorites");
        let default = dir.join("default");
        fs::write(&default, r#"["abc.desktop", "def",]"#)?;
        let pin = |id, value| favorite(&path, &default, id, value);
        assert!(pin("abc.desktop", None)?);
        assert!(!path.exists());
        for _ in 0..2 {
            assert!(pin("xyz.desktop", Some(true))?)
        }
        assert!(pin("xyz.desktop", None)?);
        assert!(!pin("abc.desktop", Some(false))?);
        assert_eq!(
            ron::de::from_bytes::<Vec<String>>(&fs::read(&path)?)?,
            ["def", "xyz"]
        );
        fs::write(&path, "broken")?;
        assert!(pin("xyz.desktop", Some(true)).is_err());
        assert_eq!(fs::read_to_string(&path)?, "broken");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
