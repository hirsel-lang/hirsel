SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/x509-pki-chain-verify
rev := 7d4f8d83cc13d3f4169ef774aebb6319a376e000
flags := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
.PHONY: peer libraries check

check: peer hirsel
	./hirsel check > hirsel.check
	./peer check > peer.check
	diff -u "$(root)answers.txt" hirsel.check
	diff -u hirsel.check peer.check

peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" "$(cache)/corpus.txt" .
	    exit 0
	fi
	cp "$(root)corpus.txt" .
	sha256sum --quiet -c "$(root)corpus.sha256"
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libraries
	    sha256sum *.rlib > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc --edition 2021 $(flags) -C lto=fat -L dependency=. --extern webpki=libwebpki.rlib --extern pki_types=libpki_types.rlib --extern ring=libring.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == webpki.tar.gz ]]; then
	        url=https://codeload.github.com/rustls/webpki/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if ! echo "$$hash  $$file" | sha256sum --status -c -; then
	        curl -fsSL --retry 3 "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar -xzf "$$file"
	done < "$(root)sources.sha256"
	lib() {
	    local name=$$1 src=$$2 edition=$$3
	    shift 3
	    rustc --edition "$$edition" --crate-type rlib --crate-name "$$name" -L dependency=. -C embed-bitcode=yes $(flags) --cap-lints allow "$$src/src/lib.rs" "$$@"
	}
	lib shlex shlex-2.0.1 2018 --cfg 'feature="std"'
	lib find_msvc_tools find-msvc-tools-0.1.18 2021
	lib cc cc-1.16.0 2021 --extern shlex=libshlex.rlib --extern find_msvc_tools=libfind_msvc_tools.rlib
	lib libc libc-0.2.192 2021
	lib cfg_if cfg-if-1.0.5 2018
	lib getrandom getrandom-0.2.17 2018 --extern libc=liblibc.rlib --extern cfg_if=libcfg_if.rlib
	lib untrusted untrusted-0.9.0 2018
	lib zeroize zeroize-1.9.2 2024 --cfg 'feature="alloc"'
	lib pki_types rustls-pki-types-1.16.0 2021 --extern zeroize=libzeroize.rlib --cfg 'feature="alloc"' --cfg 'feature="std"'
	export CARGO_PKG_NAME=ring CARGO_PKG_VERSION_MAJOR=0 CARGO_PKG_VERSION_MINOR=17 CARGO_PKG_VERSION_PATCH=14 CARGO_PKG_VERSION_PRE=''
	export CARGO_MANIFEST_LINKS=ring_core_0_17_14_ CARGO_MANIFEST_DIR="$$PWD/ring-0.17.14" OUT_DIR="$$PWD/native"
	export CARGO_CFG_TARGET_ARCH=x86_64 CARGO_CFG_TARGET_OS=linux CARGO_CFG_TARGET_ENV=gnu CARGO_CFG_TARGET_ENDIAN=little
	export HOST=x86_64-unknown-linux-gnu TARGET=x86_64-unknown-linux-gnu OPT_LEVEL=3 DEBUG=false CFLAGS=-march=x86-64-v3
	mkdir -p native
	rustc --edition 2021 -L dependency=. --extern cc=libcc.rlib ring-0.17.14/build.rs -o ring-build
	(cd ring-0.17.14 && ../ring-build > ../ring.log)
	lib ring ring-0.17.14 2021 --cfg 'feature="alloc"' --extern getrandom=libgetrandom.rlib --extern cfg_if=libcfg_if.rlib --extern untrusted=libuntrusted.rlib -L native=native -l static=ring_core_0_17_14_
	lib webpki webpki-$(rev) 2021 --cfg 'feature="std"' --cfg 'feature="alloc"' --cfg 'feature="ring"' --extern ring=libring.rlib --extern pki_types=libpki_types.rlib --extern untrusted=libuntrusted.rlib
