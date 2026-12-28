PREFIX ?= $(HOME)/.local
APP_ID = io.github.CosmicWeather
PROFILE ?= release
BIN = target/$(PROFILE)/cosmic-weather
CARGO_FLAGS = $(if $(filter release,$(PROFILE)),--release,)

.PHONY: build test install uninstall

build:
	cargo build --locked $(CARGO_FLAGS)

test:
	cargo test --locked
	python3 -m unittest discover -s tests -v
	desktop-file-validate data/$(APP_ID).desktop

install: build
	install -Dm755 $(BIN) "$(DESTDIR)$(PREFIX)/bin/cosmic-weather"
	install -Dm644 data/$(APP_ID).desktop "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"

uninstall:
	rm -f "$(DESTDIR)$(PREFIX)/bin/cosmic-weather" "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"
