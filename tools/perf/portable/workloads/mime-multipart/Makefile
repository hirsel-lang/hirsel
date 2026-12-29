SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/mime-multipart
rust := rustc --edition 2021 -L dependency=. --cap-lints allow
lib := $(rust) --crate-type rlib
opt := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer check build
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	@while read -r sum file; do \
	  if [[ ! -s "$$file" ]] || ! echo "$$sum  $$file" | sha256sum --status -c; then \
	    cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	      curl -fsSL --retry 3 "https://static.crates.io/crates/$${file%-*}/$$file" -o "$$file"; \
	  fi; \
	done < "$(root)crates.sha256"
	sha256sum --quiet -c "$(root)crates.sha256"
	tar xOf mail-parser-0.11.1.crate mail-parser-0.11.1/.cargo_vcs_info.json | grep -q 6c5d33028530e0ec957f3440ec2ffe65722ecc8c
	@{ for f in Makefile peer.rs corpus.rs crates.sha256; do sha256sum < "$(root)$$f"; done; rustc -Vv; } > inputs
	@if cmp -s inputs peer.inputs && sha256sum --status -c peer.sha256; then exit 0; fi; \
	while read -r sum file; do tar xf "$$file"; done < "$(root)crates.sha256"; \
	$(lib) --crate-name unicode_ident unicode-ident-*/src/lib.rs; \
	$(lib) --crate-name proc_macro2 proc-macro2-*/src/lib.rs --cfg 'feature="proc-macro"' --cfg wrap_proc_macro --extern unicode_ident=libunicode_ident.rlib; \
	$(lib) --crate-name quote quote-*/src/lib.rs --cfg 'feature="proc-macro"' --extern proc_macro2=libproc_macro2.rlib; \
	$(lib) --crate-name syn syn-*/src/lib.rs --cfg 'feature="proc-macro"' --cfg 'feature="parsing"' --cfg 'feature="printing"' --cfg 'feature="full"' --cfg 'feature="derive"' --cfg 'feature="clone-impls"' --extern proc_macro2=libproc_macro2.rlib --extern unicode_ident=libunicode_ident.rlib --extern quote=libquote.rlib; \
	$(rust) --crate-type proc-macro --crate-name hashify hashify-*/src/lib.rs --extern proc_macro --extern syn=libsyn.rlib --extern proc_macro2=libproc_macro2.rlib --extern quote=libquote.rlib; \
	$(lib) $(opt) --crate-name cfg_if cfg-if-*/src/lib.rs; \
	rustc --edition 2018 --cap-lints allow --crate-type rlib $(opt) --crate-name encoding_rs encoding_rs-*/src/lib.rs --cfg 'feature="alloc"' --extern cfg_if=libcfg_if.rlib; \
	$(lib) $(opt) --crate-name mail_parser mail-parser-0.11.1/src/lib.rs --cfg 'feature="full_encoding"' --extern hashify=libhashify.so --extern encoding_rs=libencoding_rs.rlib; \
	$(rust) $(opt) -C lto=fat --extern mail_parser=libmail_parser.rlib "$(root)peer.rs" -o peer; \
	sha256sum peer > peer.sha256; mv inputs peer.inputs

check: peer
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer near-oracle
	./hirsel refusals 0
	@for row in form lines binary tree drop whole qp words; do \
	  ./peer . "$$row" 0; mv peer.out "$$row.want"; \
	  ./hirsel "$$row" 0; cmp hirsel.out "$$row.want"; \
	done
	./hirsel near 0 && cmp hirsel.out near.want
	@for row in form lines binary near; do \
	  ./hirsel "feed-$$row" 0; cmp hirsel.out "$$row.want"; \
	done
