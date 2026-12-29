PREFIX ?= $(HOME)/.local
PROFILE ?= release
APP = cosmic-desktop-widgets
ENTRY = local.cosmic.DesktopWidgets.desktop

.PHONY: build test install uninstall
build:
	cargo build --locked $(if $(filter release,$(PROFILE)),--release,)

test:
	cargo test --locked
	cd ../cosmic-weather && python3 -m unittest discover -s tests
	desktop-file-validate data/$(ENTRY)

install: build
	install -Dm755 target/$(PROFILE)/$(APP) "$(DESTDIR)$(PREFIX)/bin/$(APP)"
	install -Dm644 data/$(ENTRY) "$(DESTDIR)$(PREFIX)/share/applications/$(ENTRY)"

uninstall:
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
