SHELL := /bin/bash

.PHONY: deps toolchain install dev build release test check clean

deps:
	sudo apt-get update
	sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf

toolchain:
	command -v cargo >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path
	command -v node >/dev/null || (curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash - && sudo apt-get install -y nodejs)

install:
	npm ci

dev:
	npm run app

build:
	npm ci
	npx tauri build --no-bundle

release:
	npm ci
	npx tauri build

test:
	cd src-tauri && cargo test
	npx tsc --noEmit

check:
	cd src-tauri && cargo check

clean:
	cargo clean --manifest-path src-tauri/Cargo.toml
	rm -rf dist
