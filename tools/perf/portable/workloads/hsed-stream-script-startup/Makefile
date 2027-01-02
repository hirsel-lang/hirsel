SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export LC_ALL := C.UTF-8
export HIRSEL_RESIDENT_MAX := 0
export RUSTFLAGS := -C target-cpu=x86-64-v3 -C codegen-units=1
export CARGO_PROFILE_RELEASE_LTO := fat
rev := 3b464d115afddedf2271ff7b3d9564aa2103d752
uutils_url := https://codeload.github.com/uutils/sed/tar.gz/$(rev)
cache := $(HOME)/.cache/hirsel-bench-peers/hsed-stream-script-startup
flags := -std=c++17 -O3 -march=x86-64-v3 -Wall -Wextra -Werror -pthread
HIRSEL ?= $(HOME)/.cache/hirsel/live/hirsel
VENDOR ?= $(firstword $(wildcard $(root)../../../vendor $(root)../../../../../core/vendor))
build_flags := --frozen --package-store "$(VENDOR)" --target-cpu x86-64-v3

.PHONY: all subject bench peer driver check
all: check

subject: $(root)hirsel/tools/hsed/main.hirsel
	cd "$(root)" && "$(HIRSEL)" build hirsel/tools/hsed $(build_flags) -o "$(CURDIR)/hsed"

bench: $(root)hirsel/bench/main.hirsel
	cd "$(root)" && "$(HIRSEL)" build hirsel/bench $(build_flags) --dir "$(CURDIR)" --grant Args --grant Clock --grant Stdout -o "$(CURDIR)/bench"

peer: driver sed
	cp sed peer

sed.tar.gz:
	mkdir -p "$(cache)"
	if [[ -f "$(cache)/sed.tar.gz" ]]; then cp "$(cache)/sed.tar.gz" $@; else curl -fsSL --retry 3 --retry-all-errors "$(uutils_url)" -o $@; cp $@ "$(cache)/sed.tar.gz"; fi

sed: sed.tar.gz
	rm -rf sed-src
	mkdir -p sed-src
	tar -xzf $< -C sed-src --strip-components=1
	cd sed-src && cargo build --release --bin sed
	cp sed-src/target/release/sed $@
	rm -rf sed-src

driver: $(root)driver.cpp
	$(CXX) $(flags) $< -o $@ -lcrypto

check: driver peer subject bench
	./driver generate inputs
	sha256sum --quiet -c "$(root)corpus.sha256"
	./driver oracle | cmp - "$(root)answers.txt"
