# drift: a Rust engine (engine/) linked into a Swift/AppKit shell.
# `make check` is the canonical gate; run it before pushing.

SHELL := /bin/bash
.DEFAULT_GOAL := build

# debug or release, for the engine and the Swift build alike.
CONFIG ?= debug

# Homebrew's rustup is keg-only and rustup-init installs into ~/.cargo/bin;
# neither is necessarily on PATH. Appended, so your own PATH wins. make
# looks programs up with the PATH it started with, hence the full path.
export PATH := $(PATH):/opt/homebrew/opt/rustup/bin:$(HOME)/.cargo/bin
CARGO := $(shell PATH="$(PATH)" command -v cargo)
# The Flatpak builds with the SDK's Rust, inside its sandbox, so it alone
# needs no cargo here.
ifeq ($(CARGO),)
ifneq ($(if $(MAKECMDGOALS),$(filter-out linux-flatpak,$(MAKECMDGOALS)),build),)
$(error cargo not found: install Rust with `brew install rustup && rustup toolchain install stable`)
endif
endif

CARGO_FLAGS := --manifest-path engine/Cargo.toml

# The oldest macOS drift runs on, written only in Package.swift
# (Scripts/macos-target.sh). rustc, the C the engine's crates compile,
# and the grammars (drift-grammars) all build for it, so nothing the
# app carries needs a newer macOS than the app says it does; the
# bundle is held to it (Scripts/minos-check.sh).
ifeq ($(shell uname -s),Darwin)
export MACOSX_DEPLOYMENT_TARGET := $(shell Scripts/macos-target.sh)
endif
ENGINE_LIB := engine/target/$(CONFIG)/libdrift.a
LINKED_LIB := build/engine/$(CONFIG)/libdrift.a

# With only the Command Line Tools selected, Swift Testing's macro plugin is
# outside the default search path; full Xcode does not need this.
TESTING_PLUGINS := /Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing
ENGINE_LINK := -Xlinker "-L$(CURDIR)/build/engine/$(CONFIG)"
TEST_FLAGS := $(ENGINE_LINK) $(if $(findstring CommandLineTools,$(shell xcode-select -p 2>/dev/null)),-Xswiftc -plugin-path -Xswiftc $(TESTING_PLUGINS))

.PHONY: engine build test gate-e2e gate-refuse app debug run smoke bench logs install uninstall register unregister fmt lint check clean \
	release release-key publish check-update grammars pack-types feature notices icons cask-check action-check pack-check \
	linux linux-run linux-test linux-lint linux-smoke linux-gate-check linux-check linux-bench linux-install linux-dist linux-flatpak \
	linux-update-check

# Builds libdrift.a and stages it where Swift links it. SwiftPM does
# not track the archive, so a changed archive touches the C header, which
# makes everything that imports CDrift rebuild and relink.
engine:
	$(CARGO) build $(CARGO_FLAGS) -p drift-ffi $(if $(filter release,$(CONFIG)),--release)
	@# drift check and drift gate (docs/gate.md): a helper of the app.
	$(CARGO) build $(CARGO_FLAGS) -p drift-gate --bin drift-check -p drift-chat --bin drift-chat $(if $(filter release,$(CONFIG)),--release)
	@# The scripted language server the shell's tests start. Not part
	@# of the app, so not built for a release.
	$(if $(filter release,$(CONFIG)),,$(CARGO) build $(CARGO_FLAGS) -p drift-kernel --bin drift-fake-lsp)
	@mkdir -p $(dir $(LINKED_LIB))
	@if ! cmp -s $(ENGINE_LIB) $(LINKED_LIB); then \
		cp $(ENGINE_LIB) $(LINKED_LIB); \
		touch Sources/CDrift/drift.h; \
	fi

build: engine
	swift build -c $(CONFIG) $(ENGINE_LINK)

# Builds the tree-sitter grammar of every language pack (packs/) into
# build/grammars, each from the commit its pack pins. The first run
# fetches them, which needs the network; after that it does nothing
# until a pack changes its pin.
grammars:
	$(CARGO) run $(CARGO_FLAGS) --quiet -p drift-syntax --bin drift-grammars -- packs build/grammars

# One of the lists of file types the app's bundle is built with, as JSON,
# from what the packs say macOS calls their files: KIND=quicklook,
# declarations, or documents. Scripts/bundle.sh asks for each.
pack-types:
	@$(CARGO) run $(CARGO_FLAGS) --quiet -p drift-syntax --bin drift-types -- packs $(KIND)

# icons/: the pictures the folder tree shows beside its names, and the
# table that says which name gets which, from the icon theme at the
# version Scripts/icons.py pins (docs/icons.md). Needs the network;
# what it writes is committed, so only a change of version runs it.
icons:
	python3 Scripts/icons.py

# THIRD_PARTY_NOTICES.txt: every crate linked into the engine with its
# license files, the grammars' notice (packs/NOTICE.md), and the file
# icons' (icons/NOTICE.md). Written
# again here after a dependency changes; `make test` (and CI) fails
# while it is out of date (engine/crates/drift-ffi/tests/notices.rs).
notices:
	DRIFT_WRITE_NOTICES=1 $(CARGO) test $(CARGO_FLAGS) -p drift-ffi --test notices

test: engine grammars
	python3 -B Scripts/pilot-test.py
	$(CARGO) test $(CARGO_FLAGS) --workspace
	swift test $(TEST_FLAGS)

# Targeted desktop checks for onboarding, interrupted tasks and long sessions.
.PHONY: maturity-check
maturity-check: engine grammars
	$(CARGO) test $(CARGO_FLAGS) -p drift-gate --test first_run
	$(CARGO) test $(CARGO_FLAGS) -p drift-chat --test workspace
	$(CARGO) test $(CARGO_FLAGS) -p drift-kernel --test line_endings maturity_long_session
	swift test $(TEST_FLAGS) --filter 'TabBarTests.accessible'
	python3 -B Scripts/pilot-test.py

# Ownership contracts shared by both shells. The full platform checks
# additionally exercise native window and navigation behavior.
.PHONY: workspace-integrity
workspace-integrity: grammars
	$(CARGO) test $(CARGO_FLAGS) -p drift-kernel -p drift-chat -p drift-workspace workspace_integrity
	$(CARGO) test $(LINUX_FLAGS) -p drift-shell workspace_integrity

# The gate, end to end (docs/assertions-proof.md): a small service
# adopts drift, and a script that only runs git tries each way past it.
# Linux and the Mac both; cargo test -p drift-gate --test e2e runs the
# same script with the debug build.
gate-e2e: grammars
	$(CARGO) build $(CARGO_FLAGS) --release -p drift-gate
	Scripts/gate-e2e.sh engine/target/release/drift-check
	bash Scripts/trial-ci.sh

# The must-refuse suite (docs/gate.md): the ways round the gate that the
# audit tried, each as a real commit in the same scratch repository.
# It fails when something is let through that Scripts/gate-refuse.known
# does not list, and when something listed there is now refused: the
# list of false passes can only shrink.
gate-refuse: grammars
	$(CARGO) build $(CARGO_FLAGS) --release -p drift-gate
	Scripts/gate-refuse.sh engine/target/release/drift-check

# The drift-check action's choice of release (docs/gate.md, In CI): the
# one the folder's seal records. Runs anywhere; with a debug drift-check
# it reads a real seal too, made with a key it throws away.
action-check:
	$(CARGO) build $(CARGO_FLAGS) -p drift-gate --bin drift-check
	Scripts/action-pin-check.sh engine/target/debug/drift-check

# The language packs build/drift.app carries are the checkout's, as
# Linux's and the gate's tarball's are (Scripts/pack-check.sh; docs/gate.md,
# The pin): a seal made on one is checked by the others.
pack-check:
	$(CARGO) build $(CARGO_FLAGS) -p drift-gate --bin drift-check
	Scripts/pack-check.sh engine/target/debug/drift-check build/drift.app
	bash Scripts/mac-checker-test.sh

# build/drift.app, release and debug.
app:
	Scripts/bundle.sh release

debug:
	Scripts/bundle.sh debug

run: debug
	open build/drift.app

# Launches the assembled app, checks its window shows the engine's version,
# and exits. Needs a logged-in GUI session.
smoke:
	build/drift.app/Contents/MacOS/Drift --smoke
	Scripts/check-smoke.sh build/drift.app

# Measures the built app's editor (scrolling, jumping, typing) and fails if
# it misses a limit. A window scrolls by itself for a few seconds. Then
# the file finder, over half a million made-up paths, and the search,
# over a made-up checkout of about a gigabyte (written once, under
# build/bench/search). Then the index of what a folder defines, over
# twenty thousand made-up source files (written once, under
# build/bench/symbols), read with the packs' grammars.
bench: grammars
	Scripts/bench.sh
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-workspace --example find-budget
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-workspace --example search-budget
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-kernel --example symbols-budget
	@# A look for flows, over twelve thousand made-up files (written
	@# once, under build/bench/flow). Needs the grammars: make grammars.
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-kernel --example flow-budget
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-buffer --example load-budget
	$(CARGO) run $(CARGO_FLAGS) --release --quiet -p drift-git --example log-budget

# What drift has reported to the system log lately: each start, and
# anything that went wrong. `make logs MINUTES=60` for the last hour.
# Only drift's own processes (Drift, drift-wait, ...): the tests write
# lines under the same subsystem to read them back. Reading the log
# needs an account that administers this Mac.
MINUTES ?= 10

logs:
	log show --last $(MINUTES)m --style compact \
		--predicate 'subsystem == "com.brettbergin.drift" AND process BEGINSWITH[c] "drift"'

# Installs the release app into /Applications and the `drift` launcher into
# ~/.local/bin.
PREFIX_APP ?= /Applications
PREFIX_BIN ?= $(HOME)/.local/bin

# The installed app is part of Finder: it carries the Quick Look
# extension and says which files it opens, which the app `make app`
# builds does not (see Scripts/bundle.sh).
install:
	@if pgrep -xq Drift; then echo "drift is running: quit it (Cmd+Q) and run make install again" >&2; exit 1; fi
	DRIFT_QUICKLOOK=1 Scripts/bundle.sh release
	rm -rf "$(PREFIX_APP)/drift.app"
	cp -R build/drift.app "$(PREFIX_APP)/drift.app"
	mkdir -p "$(PREFIX_BIN)"
	install -m 0755 Scripts/drift "$(PREFIX_BIN)/drift"
	@echo "Installed $(PREFIX_APP)/drift.app and $(PREFIX_BIN)/drift"

uninstall:
	rm -rf "$(PREFIX_APP)/drift.app" "$(PREFIX_BIN)/drift"

# Make a debug build the space-bar preview in Finder for the types the
# packs name (and undo that). Affects this Mac, not just this checkout;
# see Scripts/register.sh. `make app`, `make debug`, and `make check`
# leave the Quick Look extension out, so they never do this.
register:
	DRIFT_QUICKLOOK=1 Scripts/bundle.sh debug
	Scripts/register.sh

unregister:
	Scripts/register.sh --remove

# A release, built into dist/, notarized by Apple, and signed with your
# release key. Nothing goes on GitHub until `make publish`, which asks
# first. `make release-key` makes the key, once.
release:
	Scripts/release.sh

release-key:
	Scripts/release-key.sh

publish:
	Scripts/publish.sh

# Holds drift's Homebrew cask (Casks/drift.rb) and the script that writes
# each release into it (Scripts/cask.sh) to what they say. The workflow
# .github/workflows/cask.yml keeps the cask in step; `Scripts/cask.sh
# VERSION DMG` writes one by hand (docs/releasing.md, Homebrew).
cask-check:
	Scripts/cask-check.sh

# Real self-updates against a local feed: installs, refusals, and a
# rollback. Builds four release apps under build/; windows open and close.
check-update:
	Scripts/check-update.sh

# Starts a feature: a program outside drift that adds commands and
# panels to a drift that is running (docs/extending.md). It is made in
# features/ here unless DIR names another folder, which may be anywhere:
# a feature is not built with drift.
feature:
	@Scripts/feature.sh "$(NAME)" $(if $(DIR),"$(DIR)")

fmt:
	$(CARGO) fmt $(CARGO_FLAGS) --all

lint:
	$(CARGO) fmt $(CARGO_FLAGS) --all -- --check
	$(CARGO) clippy $(CARGO_FLAGS) --workspace --all-targets -- -D warnings
	shellcheck Scripts/*.sh Scripts/drift

check: lint test app pack-check smoke bench
	bash Scripts/engine-link-test.sh

# drift for Linux (docs/linux.md): GTK 4 and libadwaita over the same engine,
# a Cargo workspace of its own in linux/. None of this is part of `make check`,
# and it needs GTK 4.14 and libadwaita 1.5 headers (Debian/Ubuntu:
# libgtk-4-dev libadwaita-1-dev); the smoke run also needs xvfb, xdotool,
# dbus-x11 and imagemagick.
LINUX_FLAGS := --manifest-path linux/Cargo.toml

# The app, and the gate it is installed with: `drift check` and `drift
# gate` are the drift-check beside it (docs/gate.md).
linux: grammars
	$(CARGO) build $(LINUX_FLAGS) $(if $(filter release,$(CONFIG)),--release)
	$(CARGO) build $(CARGO_FLAGS) -p drift-gate -p drift-chat $(if $(filter release,$(CONFIG)),--release)
	# The editor looks up drift-chat beside itself, including in a source build.
ifeq ($(strip $(CARGO_TARGET_DIR)),)
	install -m 755 engine/target/$(CONFIG)/drift-chat linux/target/$(CONFIG)/drift-chat
endif

linux-run: linux
	linux/target/$(CONFIG)/drift $(FILE)

linux-test: grammars
	$(CARGO) test $(LINUX_FLAGS) --workspace

linux-lint:
	$(CARGO) fmt $(LINUX_FLAGS) --all -- --check
	$(CARGO) clippy $(LINUX_FLAGS) --workspace --all-targets -- -D warnings

linux-smoke: linux
	Scripts/linux-smoke.sh linux/target/$(CONFIG)/drift build/linux

# The gate as it is installed: the built app laid out under a scratch
# prefix, `drift check` and `drift gate` typed there, and in a scratch
# repository a commit that breaks an assertion refused, with --no-verify
# and without, and one that does not made. No display.
linux-gate-check: linux
	Scripts/linux-gate-check.sh linux/target/$(CONFIG)/drift

linux-check: linux-lint linux-test linux-gate-check linux-smoke

# drift for Linux measured against its limits under a virtual display, as
# make bench on the Mac: a release build scrolls, jumps and types,
# unwrapped and wrapped, then the Markdown preview, the file finder, the
# search, the index and flows over folders written once under build/bench
# (Scripts/linux-bench.sh). Not part of linux-check: it takes a release
# build and some minutes of a quiet machine. NO_LIMITS=1 says the numbers
# without failing.
linux-bench:
	$(MAKE) linux CONFIG=release
	Scripts/linux-bench.sh linux/target/release/drift $(if $(NO_LIMITS),--no-limits)

# Installs the app under PREFIX (~/.local unless set): the binary, the packs,
# grammars and icons it reads, and its desktop file, metadata and icon.
# CONFIG=release for an optimized build.
PREFIX ?= $(HOME)/.local
linux-install: linux
	Scripts/linux-install.sh linux/target/$(CONFIG)/drift "$(DESTDIR)$(PREFIX)"

# The Linux release files in dist/: a tarball of the installed layout
# under one folder, and a .deb (where dpkg-deb is), for distributions with
# GTK 4.14 and libadwaita 1.5 or later. The release workflow makes these
# with the release key in them (docs/releasing.md).
linux-dist:
	$(MAKE) linux CONFIG=release
	Scripts/linux-dist.sh linux/target/release/drift dist

# A Flatpak of this checkout into build/flatpak, and a bundle of it in dist/
# (needs flatpak-builder, and the GNOME 49 runtime and Rust extension from
# Flathub: --install-deps-from fetches them).
linux-flatpak:
	flatpak-builder --user --force-clean --install-deps-from=flathub --repo=build/flatpak-repo \
		build/flatpak linux/flatpak/io.github.brettbergin.drift.yml
	mkdir -p dist
	flatpak build-bundle build/flatpak-repo dist/drift.flatpak io.github.brettbergin.drift

# Real self-updates of a Linux tarball install against a local feed, signed
# with a key made and thrown away here: installs and each refusal. Needs
# gpg, gpgv, apt-ftparchive (apt-utils) and jq.
linux-update-check:
	$(MAKE) linux CONFIG=release
	Scripts/linux-update-check.sh linux/target/release/drift

clean:
	$(CARGO) clean $(CARGO_FLAGS)
	rm -rf .build build

# Native Windows desktop. Cross-compile the same engine from macOS or Linux.
WIN_TARGET := x86_64-pc-windows-gnu
WIN_ENV := PATH="$(CURDIR)/windows/tools:$(PATH)" \
	CC_x86_64_pc_windows_gnu="$(CURDIR)/windows/tools/zig-cc" \
	AR_x86_64_pc_windows_gnu="$(CURDIR)/windows/tools/zig-ar" \
	CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$(CURDIR)/windows/tools/zig-cc"
WIN_CARGO := $(WIN_ENV) $(CARGO)
WIN_FLAGS := --manifest-path windows/Cargo.toml --target $(WIN_TARGET) --locked
WIN_RELEASE = $(if $(filter release,$(CONFIG)),--release)

.PHONY: windows windows-check windows-engine windows-grammars windows-dist \
	windows-test windows-port-test windows-test-exe windows-fmt windows-lint windows-test-kit
build/drift.res: windows/drift.rc windows/drift.ico windows/drift.manifest
	mkdir -p build
	cd windows && zig rc /fo ../build/drift.res drift.rc

windows: build/drift.res
	@$(WIN_CARGO) rustc $(WIN_FLAGS) $(WIN_RELEASE) --bin drift -- \
		-C link-arg="$(CURDIR)/build/drift.res"

windows-check:
	@$(WIN_CARGO) check $(WIN_FLAGS) --all-targets --keep-going

windows-engine:
	@CARGO_PROFILE_RELEASE_STRIP=debuginfo $(WIN_CARGO) build $(CARGO_FLAGS) \
		--locked --target $(WIN_TARGET) -p drift-gate --bin drift-check $(WIN_RELEASE)

# Windows shares the host source cache but writes DLLs to its own folder.
windows-grammars:
	mkdir -p build/windows-grammars
	DRIFT_WINDOWS_CC="$(CURDIR)/windows/tools/zig-cc" $(CARGO) run $(CARGO_FLAGS) \
		--locked --quiet -p drift-syntax --bin drift-grammars -- packs build/windows-grammars

windows-dist:
	$(MAKE) windows windows-engine windows-chat windows-grammars CONFIG=release
	Scripts/packs.sh build/windows-packs
	Scripts/copilot-sdk.sh win32-x64 build/windows-copilot build/windows-copilot
	@$(CARGO) metadata --manifest-path windows/Cargo.toml --filter-platform $(WIN_TARGET) \
		--locked --format-version=1 >build/windows-meta.json
	@set -e; example=$$(mktemp -d build/windows-example.XXXXXX); \
		trap 'rm -rf "$$example"' EXIT; \
		Scripts/feature.sh todo "$$example" >/dev/null; \
		python3 windows/package.py $(WIN_TARGET) "$$example/todo"

# Exercise the model on the host and produce a separate suite for Windows.
windows-test: grammars
	python3 -B -m unittest discover -s windows
	mkdir -p build/windows-host
	ln -sfn ../grammars build/windows-host/grammars
	ln -sfn ../../packs build/windows-host/packs
	DRIFT_TEST_BUNDLE="$(CURDIR)/build/windows-host" $(CARGO) test --locked --manifest-path windows/Cargo.toml

windows-port-test:
	$(CARGO) test $(CARGO_FLAGS) -p drift-lsp --lib

windows-test-exe:
	mkdir -p build
	@$(WIN_CARGO) test $(WIN_FLAGS) --release --no-run --message-format=json >build/windows-tests.json
	python3 windows/package.py --test

MAKENSIS ?= makensis
.PHONY: windows-installer windows-setup
windows-installer: windows-dist
	$(MAKE) windows-setup

# Build from the same portable ZIP, without installing anything on the host.
windows-setup:
	python3 -B -m unittest discover -s windows -p test_installer.py
	@set -e; stage=$$(mktemp -d build/windows-installer.XXXXXX); \
		trap 'rm -r "$$stage"' EXIT; \
		python3 windows/package.py --stage "$$stage"; \
		(cd "$$stage" && $(MAKENSIS) -V2 installer.nsi); \
		python3 windows/package.py --installer "$$stage"

windows-test-kit: windows-dist windows-test-exe
	python3 windows/package.py --kit

windows-fmt:
	$(CARGO) fmt --manifest-path windows/Cargo.toml
	$(CARGO) fmt $(CARGO_FLAGS) --all
	$(CARGO) fmt $(LINUX_FLAGS) -p drift-shell

windows-lint:
	$(CARGO) fmt --manifest-path windows/Cargo.toml -- --check
	@$(WIN_CARGO) clippy $(WIN_FLAGS) --all-targets -- -D warnings
	shellcheck windows/tools/*

.PHONY: windows-chat
windows-chat:
	@CARGO_PROFILE_RELEASE_STRIP=debuginfo $(WIN_CARGO) build $(CARGO_FLAGS) \
		--locked --target $(WIN_TARGET) -p drift-chat --bin drift-chat $(WIN_RELEASE)
