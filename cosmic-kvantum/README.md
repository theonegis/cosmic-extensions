# Kvantum Manager on COSMIC Wayland

Switching from KvRoughGlass to KvArc triggered a crash in the KF6 6.24.0
Wayland blur plugin with Kvantum 1.1.6. The [launcher](kvantummanager)
disables `ext_background_effect_manager_v1` for the manager on COSMIC
Wayland. It leaves the selected theme and global Qt settings intact.

Run from the repository root. If you already have a custom desktop entry,
edit its `Exec` line to point to the installed launcher instead of replacing it.

```sh
install -Dm755 cosmic-kvantum/kvantummanager "$HOME/.local/bin/kvantummanager"
mkdir -p "$HOME/.local/share/applications"
sed "s|^Exec=kvantummanager$|Exec=$HOME/.local/bin/kvantummanager|" \
    /usr/share/cosmic-kvantum/kvantummanager.desktop \
    > "$HOME/.local/share/cosmic-kvantum/kvantummanager.desktop"
```

Reopen the manager from the application menu. To test the native blur path
after a KF6 update, run `KVANTUM_MANAGER_NATIVE_BLUR=1 ~/.local/bin/kvantummanager`.
