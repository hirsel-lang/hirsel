SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 1fccc46a5d7672df967971b98b3aae47cb0bd67a
cache := $(HOME)/.cache/hirsel-bench-peers/odiff
scenes := hd uhd ui edges quiet noisy alpha ignore layout
files := ui noisy uhd

.PHONY: all binaries inputs verify
all: binaries verify

binaries: peer corpus water.rgba

zig-bin:
	@if command -v zig >/dev/null && [[ $$(zig version) == 0.16.0 ]]; then \
	    ln -s "$$(command -v zig)" zig-bin; \
	else set -e; \
	    curl -fsSL https://ziglang.org/download/0.16.0/zig-x86_64-linux-0.16.0.tar.xz -o zig.tar.xz; \
	    echo '70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00  zig.tar.xz' | sha256sum -c -; \
	    tar xf zig.tar.xz; ln -s zig-x86_64-linux-0.16.0/zig zig-bin; \
	fi

peer: $(root)peer.zig
	@set -e; if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp "$(root)peer.zig" peer-source.zig && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" "$(cache)/water.rgba" .; \
	else \
	    $(MAKE) -f "$(root)Makefile" zig-bin; \
	    if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; \
	    cd upstream; \
	    if ! git cat-file -e $(rev) 2>/dev/null; then git fetch -q --depth=1 https://github.com/dmtrKovalenko/odiff.git $(rev); fi; \
	    git checkout -q --detach $(rev); \
	    test "$$(git rev-parse HEAD)" = "$(rev)"; \
	    cp "$(root)peer.zig" src/main.zig; \
	    ../zig-bin build -j4 -Doptimize=ReleaseFast -Dcpu=x86_64_v3; \
	    cp zig-out/bin/odiff ../peer; \
	    cd ..; ./peer photo upstream/images/water-4k.png water.rgba; \
	    cp "$(root)peer.zig" peer-source.zig; sha256sum peer water.rgba > binaries.sha256; \
	fi

water.rgba: peer
	@echo '7fdddc2a7715f2fa8e081ac768af263ff4a7366dd59a2c0aae3b18f79d52ab9d  water.rgba' | sha256sum -c -

corpus: $(root)corpus.c
	gcc -std=c17 -O3 -Wall -Wextra -Werror $< -o $@

inputs: binaries
	@set -eu; for scene in $(scenes); do \
	    for flags in 0 1 4 5; do ./corpus $$scene $$flags > $$scene-$$flags.in; done; \
	done
	@set -eu; for scene in $(files); do \
	    ./hirsel prepare $$scene-1.in 1 $$scene; \
	    ./corpus $$scene 130 > $$scene-png.cfg; ./corpus $$scene 194 > $$scene-jpg.cfg; \
	done

verify: inputs
	@set -eu; for scene in $(scenes); do \
	    for flags in 0 1 4 5; do \
	        pair=$$scene-$$flags.in; \
	        ./peer batch $$pair 1 zig.answer; ./hirsel batch $$pair 1 hirsel.answer; \
	        cmp zig.answer hirsel.answer; \
	    done; \
	done
	@set -eu; for scene in $(files); do \
	    for ext in png jpg; do \
	        for mode in serial parallel; do \
	            ./peer $$mode $$scene-$$ext.cfg 1 absent absent check.png $$scene-a.$$ext $$scene-b.$$ext > zig.result; \
	            ./hirsel $$mode $$scene-$$ext.cfg 1 . $$scene-a.$$ext $$scene-b.$$ext > hirsel.result; \
	            for key in base comp sha256; do \
	                pattern="\"$$key\":\"[0-9a-f]{64}\""; \
	                a=$$(grep -oE "$$pattern" zig.result); b=$$(grep -oE "$$pattern" hirsel.result); \
	                test "$$a" = "$$b" || { echo "$$scene $$ext $$mode $$key differs" >&2; exit 1; }; \
	            done; \
	        done; \
	    done; \
	done
