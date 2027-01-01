.PHONY: build release test install update verify restore bars-on bars-off
build:
	./scripts/build build --locked
release:
	CARGO_PROFILE_RELEASE_OPT_LEVEL=1 ./scripts/build build --locked --release --target-dir target --no-default-features
test:
	./scripts/build test --locked
install update: release
	python3 -B scripts/dam.py $@ target/release/cosmic-switcher
bars-on bars-off:
	python3 -B scripts/dam.py $@
verify:
	python3 -B scripts/dam.py verify
restore:
	python3 -B scripts/dam.py restore
