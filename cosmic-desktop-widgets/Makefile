PREFIX ?= $(HOME)/.local
APP = cosmic-desktop-widgets
ENTRY = local.cosmic.DesktopWidgets.desktop
DOTS = cosmic-workspace-dots
DOTS_ENTRY = local.cosmic.WorkspaceDots.desktop

.PHONY: build test install uninstall
build:
	cargo build --locked --release --target-dir target

test:
	cargo test --locked
	cd ../cosmic-weather && python3 -m unittest discover -s tests
	desktop-file-validate data/$(ENTRY) data/$(DOTS_ENTRY)
	python3 -B scripts/test_panel.py

install: build
	install -Dm755 target/release/$(APP) "$(DESTDIR)$(PREFIX)/bin/$(APP)"
	if [ ! -x "$(DESTDIR)$(PREFIX)/lib/desktop-appearance-manager/dam-gui" ]; then install -Dm644 data/$(ENTRY) "$(DESTDIR)$(PREFIX)/share/applications/$(ENTRY)"; fi
	install -Dm755 target/release/$(DOTS) "$(DESTDIR)$(PREFIX)/bin/$(DOTS)"
	install -Dm644 data/$(DOTS_ENTRY) "$(DESTDIR)$(PREFIX)/share/applications/$(DOTS_ENTRY)"

.PHONY: panel remove-panel
panel:
	python3 -B scripts/panel.py
remove-panel:
	python3 -B scripts/panel.py --remove

uninstall:
	rm -f "$(DESTDIR)$(PREFIX)/bin/$(DOTS)" "$(DESTDIR)$(PREFIX)/share/applications/$(DOTS_ENTRY)"
	rm -f "$(DESTDIR)$(PREFIX)/bin/$(APP)" "$(DESTDIR)$(PREFIX)/share/applications/$(ENTRY)"

.PHONY: autostart disable-autostart
autostart:
	install -Dm644 data/$(APP).service "$(HOME)/.config/systemd/user/$(APP).service"
	systemctl --user daemon-reload
	systemctl --user enable --now $(APP).service

disable-autostart:
	systemctl --user disable --now $(APP).service
	rm -f "$(HOME)/.config/systemd/user/$(APP).service"
	systemctl --user daemon-reload
