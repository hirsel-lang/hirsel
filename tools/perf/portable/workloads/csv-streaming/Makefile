SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := a0a3c9e4b493c216fb6d8284c9ac918444ba67f3
csv_url := https://codeload.github.com/BurntSushi/rust-csv/tar.gz/$(rev)
memchr_url := https://static.crates.io/crates/memchr/memchr-2.8.4.crate
cache := $(HOME)/.cache/hirsel-bench-peers/csv-streaming
flags := --edition 2021 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
profiles := telemetry quoted wide stream

.PHONY: all peer check
all: peer check

peer: $(root)peer.rs $(root)sources.sha256
	@set -euo pipefail; \
	if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.rs" peer.rs && \
	     cmp -s "$(root)sources.sha256" sources.sha256 && \
	     sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    curl -fsSL "$(csv_url)" -o rust-csv.tar.gz; \
	    curl -fsSL "$(memchr_url)" -o memchr.crate; \
	    sha256sum --quiet -c "$(root)sources.sha256"; \
	    rm -rf src && mkdir -p src/csv src/memchr; \
	    tar -xzf rust-csv.tar.gz -C src/csv --strip-components=1; \
	    tar -xzf memchr.crate -C src/memchr --strip-components=1; \
	    rustc $(flags) --crate-type rlib --crate-name memchr --cap-lints allow \
	        src/memchr/src/lib.rs -o libmemchr.rlib; \
	    rustc $(flags) --crate-type rlib --crate-name csv_core --cap-lints allow \
	        --extern memchr=libmemchr.rlib src/csv/csv-core/src/lib.rs -o libcsv_core.rlib; \
	    rustc $(flags) -C lto=fat --extern csv_core=libcsv_core.rlib -L . \
	        "$(root)peer.rs" -o peer; \
	    [[ "$(root)" == "$$PWD/" ]] || cp "$(root)peer.rs" "$(root)sources.sha256" .; \
	    sha256sum peer > binaries.sha256; \
	fi

check: peer hirsel
	@set -euo pipefail; \
	./hirsel corpus; \
	sha256sum --quiet -c "$(root)corpus.sha256"; \
	./hirsel refusals; \
	./hirsel dump; \
	./peer dump .; \
	for name in $(profiles); do \
	    for kind in text ends counts csv; do \
	        cmp "$$name.hirsel.$$kind" "$$name.peer.$$kind"; \
	    done; \
	    if [[ "$$name" != stream ]]; then cmp "$$name.csv" "$$name.peer.csv"; fi; \
	    rm -f "$$name".{hirsel,peer}.{text,ends,counts,csv}; \
	done
