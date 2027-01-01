// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use std::io;
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let kind = from.symlink_metadata()?.file_type();
    if kind.is_dir() {
        fs::create_dir(to)?;
        for child in fs::read_dir(from)? {
            let child = child?;
            copy_tree(&child.path(), &to.join(child.file_name()))?;
        }
    } else if kind.is_file() || kind.is_symlink() {
        gio::File::for_path(from).copy(
            &gio::File::for_path(to),
            gio::FileCopyFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
            None,
        )?;
    } else {
        return Err("不复制特殊设备".into());
    }
    Ok(())
}
fn transfer(from: &Path, parent: &Path, cut: bool) -> Result<()> {
    let to = parent.join(from.file_name().ok_or("缺少文件名")?);
    if to.symlink_metadata().is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    if from.is_dir() && parent.canonicalize()?.starts_with(from.canonicalize()?) {
        return Err("不能把文件夹复制到自身内部".into());
    }
    if cut {
        gio::File::for_path(from).move_(
            &gio::File::for_path(to),
            gio::FileCopyFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
            None,
        )?;
    } else {
        copy_tree(from, &to)?
    }
    Ok(())
}
fn receive(list: gdk::FileList, dest: PathBuf, cut: bool) -> bool {
    let Some(files) = list
        .files()
        .into_iter()
        .map(|f| f.path())
        .collect::<Option<Vec<_>>>()
    else {
        message("无法复制", "只支持本地文件");
        return false;
    };
    if files.is_empty() {
        return false;
    }
    glib::spawn_future_local(async move {
        let outcome = gio::spawn_blocking(move || {
            for file in files {
                transfer(&file, &dest, cut).map_err(|e| format!("{}\n{e}", file.display()))?;
            }
            Ok::<_, String>(())
        })
        .await;
        if let Ok(Err(error)) = outcome {
            message("文件操作未完成", &error)
        }
    });
    true
}
pub(super) fn accept(anchor: &impl IsA<gtk::Widget>, dest: PathBuf) {
    // Always advertise COPY. An external source must never remove its files
    // while the asynchronous transfer is still pending.
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    target.connect_drop(move |_, v, _, _| {
        v.get::<gdk::FileList>()
            .is_ok_and(|list| receive(list, dest.clone(), false))
    });
    anchor.add_controller(target);
}
fn provider(file: &gio::File) -> gdk::ContentProvider {
    gdk::ContentProvider::for_value(
        &gdk::FileList::from_array(std::slice::from_ref(file)).to_value(),
    )
}
pub(super) fn offer(tile: &gtk::Button, file: &gio::File) {
    let source = gtk::DragSource::new();
    source.set_actions(gdk::DragAction::COPY);
    source.set_content(Some(&provider(file)));
    tile.add_controller(source);
}
thread_local! {
    static CUT:RefCell<Option<(gdk::ContentProvider,gio::File)>>=const {RefCell::new(None)};
}
pub(super) fn clip(cb: &gdk::Clipboard, file: &gio::File, cut: bool) {
    let provider = provider(file);
    if cb.set_content(Some(&provider)).is_ok() {
        CUT.with(|old| old.replace(cut.then(|| (provider, file.clone()))));
    }
}
pub(super) fn paste(cb: &gdk::Clipboard, dest: PathBuf) {
    // Honor only an explicit, still-owned cut. Never accept a delete/move
    // instruction from an arbitrary clipboard owner.
    let cut = CUT
        .with(|old| old.take())
        .filter(|(p, _)| cb.content().as_ref() == Some(p));
    if let Some((_, file)) = cut {
        receive(gdk::FileList::from_array(&[file]), dest, true);
        return;
    }
    cb.read_value_async(
        gdk::FileList::static_type(),
        glib::Priority::DEFAULT,
        gio::Cancellable::NONE,
        move |r| {
            if let Some(files) = r.ok().and_then(|v| v.get::<gdk::FileList>().ok()) {
                receive(files, dest, false);
            } else {
                message("无法粘贴", "剪贴板中没有可用的文件")
            }
        },
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_overwrite_or_recursive_drop() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("dam-drop-{}", glib::uuid_string_random()));
        let src = tmp.join("dir");
        let sub = src.join("inside");
        let dest = tmp.join("dest");
        fs::create_dir_all(&sub)?;
        fs::create_dir(&dest)?;
        let file = src.join("文档.txt");
        fs::write(&file, "demo")?;
        assert!(transfer(&src, &sub, false).is_err());
        std::os::unix::fs::symlink(&sub, tmp.join("link"))?;
        assert!(transfer(&src, &tmp.join("link"), true).is_err());
        transfer(&src, &dest, false)?;
        assert_eq!(fs::read_to_string(dest.join("dir/文档.txt"))?, "demo");
        fs::write(&file, "new")?;
        assert!(transfer(&src, &dest, false).is_err());
        assert!(transfer(&file, &dest.join("dir"), true).is_err());
        assert_eq!(fs::read_to_string(dest.join("dir/文档.txt"))?, "demo");
        transfer(&file, &dest, true)?;
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(dest.join("文档.txt"))?, "new");
        fs::remove_dir_all(tmp)?;
        Ok(())
    }
}
