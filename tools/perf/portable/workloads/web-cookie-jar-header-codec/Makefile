SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
setup := $(CURDIR)
rows := set-short set-full set-long-4k owned-parse cookie-1 cookie-8 cookie-32 write-set-noexpires write-set-expires write-cookie-8 jar-50 jar-3000 jar-header-3000 jar-replace jar-expiry
.PHONY: all check peer corpus
all: peer corpus
peer:
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked --manifest-path $(setup)/Cargo.toml --target-dir $(setup)/target
	cp $(setup)/target/release/cookie_codec_peer $(setup)/peer
corpus:
	rustc --edition 2021 -O $(root)corpus.rs -o $(setup)/corpus.gen
	$(setup)/corpus.gen $(setup)/corpus
	(cd $(setup)/corpus && sha256sum --quiet -c $(root)corpus.sha256)
check: all
	@set -e; mkdir -p $(setup)/check; for row in $(rows); do \
	  ho=$$($(setup)/hirsel-bin "$$row" $(setup)/check); \
	  po=$$($(setup)/peer "$$row" $(setup) $(setup)/check); \
	  h=$$(printf '%s\n' "$$ho" | sed -n 's/.*"digest":"\([0-9]*\)".*/\1/p'); \
	  p=$$(printf '%s\n' "$$po" | sed -n 's/.*"digest":"\([0-9]*\)".*/\1/p'); \
	  hf=$$(printf '%s\n' "$$ho" | sed -n 's/.*"fold":"\([0-9]*\)".*/\1/p'); \
	  pf=$$(printf '%s\n' "$$po" | sed -n 's/.*"fold":"\([0-9]*\)".*/\1/p'); \
	  test -n "$$h" -a "$$h" = "$$p" -a -n "$$hf" -a "$$hf" = "$$pf" || { echo "check mismatch $$row hirsel=$$ho peer=$$po" >&2; exit 1; }; \
	done
