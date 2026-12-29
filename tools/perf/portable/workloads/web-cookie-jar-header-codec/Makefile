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
# Every engine and every harness run must end with the same digest, fold, count and size.
check: all
	@set -e; cd $(setup); mkdir -p check; \
	for row in $(rows); do \
	  set -- "hirsel-bin $$row check" "hirsel-bin harness-$$row check" "peer $$row . check" "peer harness-$$row . check"; \
	  if test $$row = write-cookie-8; then set -- "$$@" "peer $$row . check push_str"; fi; \
	  want=; \
	  for run in "$$@"; do \
	    got=$$(./$$run | sed -n 's/^{"row":"[^"]*",\(.*\),"kernel_ns":[0-9]*}$$/\1/p'); \
	    want=$${want:-$$got}; \
	    test -n "$$got" -a "$$got" = "$$want" || { echo "check mismatch: $$run: $$got, want $$want" >&2; exit 1; }; \
	  done; \
	done
