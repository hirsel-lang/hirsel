SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := e1e579831465b98a2e0e0b3835556a3bd1c2f97a
cache := $(HOME)/.cache/hirsel-bench-peers/image-resize

.PHONY: all peer check
all: peer check

peer: $(root)peer/Cargo.toml $(root)peer/Cargo.lock $(root)peer/src/main.rs
	@set -euo pipefail; \
	grep -q "$(rev)" "$(root)peer/Cargo.lock"; \
	if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && \
	     cmp -s "$(root)peer/Cargo.toml" peer-Cargo.toml && \
	     cmp -s "$(root)peer/Cargo.lock" peer-Cargo.lock && \
	     cmp -s "$(root)peer/src/main.rs" peer-main.rs && \
	     sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    rm -rf peer-src && cp -R "$(root)peer" peer-src; \
	    (cd peer-src && RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked); \
	    cp peer-src/target/release/image-resize-peer peer; \
	    cp "$(root)peer/Cargo.toml" peer-Cargo.toml; \
	    cp "$(root)peer/Cargo.lock" peer-Cargo.lock; \
	    cp "$(root)peer/src/main.rs" peer-main.rs; \
	    sha256sum peer > binaries.sha256; \
	fi

check: peer hirsel
	@set -euo pipefail; \
	./hirsel corpus > hirsel.corpus.sha256; \
	./peer corpus > peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 "$(root)corpus.sha256"; \
	./hirsel refusals > /dev/null; \
	for light in encoded linear; do \
	    for flt in box bilinear catmullrom mitchell lanczos3; do \
	        ./hirsel dump 64 48 27 19 "$$flt" "$$light" opaque check_out.bin > /dev/null; \
	        ./peer compare 64 48 27 19 "$$flt" "$$light" opaque check_out.bin 1 > /dev/null; \
	        ./hirsel dump 64 48 95 71 "$$flt" "$$light" opaque check_out.bin > /dev/null; \
	        ./peer compare 64 48 95 71 "$$flt" "$$light" opaque check_out.bin 1 > /dev/null; \
	        ./hirsel dump 37 29 19 15 "$$flt" "$$light" opaque check_out.bin > /dev/null; \
	        ./peer compare 37 29 19 15 "$$flt" "$$light" opaque check_out.bin 1 > /dev/null; \
	    done; \
	done; \
	for flt in box bilinear catmullrom lanczos3; do \
	    ./hirsel dump 65 47 29 21 "$$flt" encoded alpha check_out.bin > /dev/null; \
	    ./peer compare 65 47 29 21 "$$flt" encoded alpha check_out.bin 1 > /dev/null; \
	done; \
	./hirsel dump 65 47 29 21 lanczos3 linear alpha check_out.bin > /dev/null; \
	./peer compare 65 47 29 21 lanczos3 linear alpha check_out.bin 1 > /dev/null; \
	for spec in \
	    "3840 2160 1280 720 lanczos3 encoded opaque" \
	    "3840 2160 1280 720 catmullrom encoded opaque" \
	    "3840 2160 1280 720 bilinear encoded opaque" \
	    "3840 2160 1280 720 box encoded opaque" \
	    "1920 1080 640 360 lanczos3 encoded opaque" \
	    "1024 768 256 256 lanczos3 encoded opaque" \
	    "1024 768 1500 1000 catmullrom encoded opaque" \
	    "513 389 256 256 bilinear encoded opaque" \
	    "3840 2160 1280 720 lanczos3 encoded alpha" \
	    "3840 2160 1280 720 lanczos3 linear opaque" \
	    "1920 1080 640 360 lanczos3 linear opaque"; do \
	    set -- $$spec; \
	    ./hirsel dump "$$1" "$$2" "$$3" "$$4" "$$5" "$$6" "$$7" check_out.bin > /dev/null; \
	    ./peer compare "$$1" "$$2" "$$3" "$$4" "$$5" "$$6" "$$7" check_out.bin 0 > /dev/null; \
	done; \
	rm -f hirsel.corpus.sha256 peer.corpus.sha256 check_out.bin
