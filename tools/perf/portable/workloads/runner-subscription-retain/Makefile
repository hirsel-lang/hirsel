SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rustc_ver := 1.94.0
rustc_rev := 4a4ef493e
rustc_prefix := $(HOME)/.cache/hirsel-bench-peers/rustc-$(rustc_ver)
rustc_bin := $(rustc_prefix)/bin/rustc
rustc_dist := https://static.rust-lang.org/dist
rustc_tar := rustc-$(rustc_ver)-x86_64-unknown-linux-gnu.tar.xz
rust_std_tar := rust-std-$(rustc_ver)-x86_64-unknown-linux-gnu.tar.xz

.PHONY: all peer check
all: peer

peer: $(root)peer.rs $(rustc_bin)
	"$(rustc_bin)" --version | grep -q "$(rustc_ver) ($(rustc_rev)"
	"$(rustc_bin)" --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3 -D warnings $< -o $@

$(rustc_bin): $(root)rustc-1.94.0.sha256
	@set -euo pipefail; \
	if [[ -x "$(rustc_bin)" ]] && "$(rustc_bin)" --version | grep -q "$(rustc_ver) ($(rustc_rev)"; then \
		exit 0; \
	fi; \
	mkdir -p "$(rustc_prefix)"; \
	tmp="$$(mktemp -d "$(rustc_prefix).tmp.XXXXXX")"; \
	trap 'rm -rf "$$tmp"' EXIT; \
	curl -fsSL --retry 3 --retry-all-errors -o "$$tmp/$(rustc_tar)" "$(rustc_dist)/$(rustc_tar)"; \
	curl -fsSL --retry 3 --retry-all-errors -o "$$tmp/$(rust_std_tar)" "$(rustc_dist)/$(rust_std_tar)"; \
	(cd "$$tmp" && sha256sum --quiet -c "$(root)rustc-1.94.0.sha256"); \
	tar -xJf "$$tmp/$(rustc_tar)" -C "$$tmp"; \
	tar -xJf "$$tmp/$(rust_std_tar)" -C "$$tmp"; \
	"$$tmp/rustc-$(rustc_ver)-x86_64-unknown-linux-gnu/install.sh" --prefix="$(rustc_prefix)" --disable-ldconfig >/dev/null; \
	"$$tmp/rust-std-$(rustc_ver)-x86_64-unknown-linux-gnu/install.sh" --prefix="$(rustc_prefix)" --disable-ldconfig >/dev/null; \
	"$(rustc_bin)" --version | grep -q "$(rustc_ver) ($(rustc_rev)"

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check | cmp - $(root)answers.txt
	./peer check . | cmp - $(root)answers.txt
