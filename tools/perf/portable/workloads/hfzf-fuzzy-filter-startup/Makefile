SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export LC_ALL := C
export HIRSEL_RESIDENT_MAX := 0
export RUSTFLAGS := -C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1
export CARGO_PROFILE_RELEASE_LTO := fat
target := x86_64-unknown-linux-gnu
rev := fe2bfbed9f85712e31d4fd5fedb6f15a81bb1a57
archive := skim-$(rev).tar.gz
checksum := 36c7c8e748ffdbeb295294408f1f5d94a7e9622ece2d0358aab97e58b982efc4
build := cargo build --release --locked --target $(target) -j 6
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
VENDOR ?= $(firstword $(wildcard $(root)../../../vendor $(root)../../../../../core/vendor))
flags := --frozen --package-store "$(VENDOR)" --target-cpu x86-64-v3

.PHONY: check subject fixtures
check: subject fixtures
	{ sha256sum inputs/queries inputs/warm; ./driver oracle; } | cmp - "$(root)answers.txt"

subject:
	cd "$(root)" && "$(HIRSEL)" build hirsel/tools/hfzf $(flags) -o "$(CURDIR)/hfzf"
	cd "$(root)" && "$(HIRSEL)" build hirsel/bench $(flags) -o "$(CURDIR)/bench"

$(archive):
	curl -fsSL --retry 3 "https://codeload.github.com/skim-rs/skim/tar.gz/$(rev)" -o $@

sk peer &: $(archive) $(root)peer.rs $(root)Makefile | driver
	echo "$(checksum)  $(archive)" | sha256sum --quiet -c -
	tar -xzf "$(archive)"
	cd skim-$(rev) && $(build) --bin sk
	cp "$(root)peer.rs" skim-$(rev)/src/bin/peer.rs
	cd skim-$(rev) && $(build) --bin peer
	cp skim-$(rev)/target/$(target)/release/{sk,peer} .

driver: $(root)driver.rs
	rustc --edition=2024 -O -C target-cpu=x86-64-v3 $< -o $@

fixtures: sk peer driver
	./driver generate
	sha256sum --quiet -c "$(root)corpus.sha256"
