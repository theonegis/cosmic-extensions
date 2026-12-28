.PHONY: build release test install verify restore
build:
	./scripts/build build --locked
release:
	./scripts/build build --locked --release
test:
	./scripts/build test --locked
install: build
	python3 -B scripts/dam.py install target/debug/cosmic-switcher
verify:
	python3 -B scripts/dam.py verify
restore:
	python3 -B scripts/dam.py restore
