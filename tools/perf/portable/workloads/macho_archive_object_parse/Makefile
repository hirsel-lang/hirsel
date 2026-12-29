SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
rev := cec6e6eba5bdcec78ec79edc80b3a1f44856039a

.PHONY: peer check libraries
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)crates.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libraries
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	rustc --edition 2024 $(flags) -L dependency=. --extern goblin=libgoblin.rlib "$(root)peer.rs" -o peer

libraries:
	@while read -r hash file; do
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2>/dev/null; then
	        cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	            curl -fsSL --retry 3 "https://static.crates.io/crates/$${file%-*}/$$file" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)crates.sha256"
	grep -q "$(rev)" goblin-0.10.6/.cargo_vcs_info.json
	lib() {
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]*/src/lib.rs )
	    local opts=()
	    for feature in $$2; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$3; do opts+=( --extern "$$dep=lib$$dep.rlib" ); done
	    shift 3
	    rustc --edition 2021 --cap-lints allow -L dependency=. --crate-name "$$name" --crate-type rlib "$${opts[@]}" "$$@" "$${src[0]}" -o "lib$$name.rlib"
	}
	lib unicode-ident '' ''
	lib proc-macro2 proc-macro unicode_ident --cfg wrap_proc_macro
	lib quote proc-macro proc_macro2
	lib syn 'derive parsing printing clone-impls proc-macro extra-traits' 'proc_macro2 quote unicode_ident'
	rustc --edition 2021 --crate-name scroll_derive --crate-type proc-macro -L dependency=. --extern proc_macro --extern proc_macro2=libproc_macro2.rlib --extern syn=libsyn.rlib --extern quote=libquote.rlib scroll_derive-*/src/lib.rs -o libscroll_derive.so
	rustc --edition 2015 $(flags) --cap-lints allow --crate-name plain --crate-type rlib plain-*/src/lib.rs -o libplain.rlib
	lib log '' '' $(flags)
	lib scroll 'std derive' '' $(flags) --extern scroll_derive=libscroll_derive.so
	rustc --edition 2024 $(flags) --cap-lints allow -L dependency=. --crate-name goblin --crate-type rlib \
	    --cfg 'feature="std"' --cfg 'feature="alloc"' --cfg 'feature="endian_fd"' --cfg 'feature="mach64"' --cfg 'feature="archive"' \
	    --extern plain=libplain.rlib --extern log=liblog.rlib --extern scroll=libscroll.rlib goblin-0.10.6/src/lib.rs -o libgoblin.rlib

check: peer
	./peer generate .
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer check . > peer.answers
	cmp "$(root)answers.txt" peer.answers
	./hirsel check > hirsel.answers
	cmp peer.answers hirsel.answers
