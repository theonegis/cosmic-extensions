PREFIX ?= $(HOME)/.local
APP_ID = io.github.CosmicWeather
BIN = target/release/cosmic-weather

.PHONY: build test install uninstall

build:
	cargo build --locked --release --target-dir target

test:
	cargo test --locked
	python3 -m unittest discover -s tests -v
	desktop-file-validate data/$(APP_ID).desktop

install: build
	install -Dm755 $(BIN) "$(DESTDIR)$(PREFIX)/bin/cosmic-weather"
	install -Dm644 data/$(APP_ID).desktop "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"

uninstall:
	rm -f "$(DESTDIR)$(PREFIX)/bin/cosmic-weather" "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"
