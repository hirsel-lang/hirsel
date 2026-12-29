SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/fft-f64
rust := rustc -L dependency=. --cap-lints allow
lib := $(rust) --crate-type rlib --cfg 'feature="std"'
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
	tar xOf rustfft-6.4.1.crate rustfft-6.4.1/.cargo_vcs_info.json | grep -q 4758ab0dd6f256c50ac8987c75c9cb96152dc2ca
	tar xOf realfft-3.5.1.crate realfft-3.5.1/.cargo_vcs_info.json | grep -q 44f36c40413629566566f3165e92ad20ebb0beed
	@{ for f in Makefile peer.rs corpus.rs crates.sha256; do sha256sum < "$(root)$$f"; done; rustc -Vv; } > inputs
	@if cmp -s inputs peer.inputs && sha256sum --status -c peer.sha256; then exit 0; fi; \
	while read -r sum file; do tar xf "$$file"; done < "$(root)crates.sha256"; \
	$(MAKE) -f "$(root)Makefile" compile; \
	sha256sum peer > peer.sha256; mv inputs peer.inputs

.PHONY: compile
compile:
	$(lib) $(opt) --edition 2021 --crate-name num_traits num-traits-0.2.19/src/lib.rs --cfg has_total_cmp
	$(lib) $(opt) --edition 2018 --crate-name num_integer num-integer-0.1.46/src/lib.rs --extern num_traits=libnum_traits.rlib
	$(lib) $(opt) --edition 2021 --crate-name num_complex num-complex-0.4.6/src/lib.rs --extern num_traits=libnum_traits.rlib
	$(lib) $(opt) --crate-name strength_reduce strength_reduce-0.2.4/src/lib.rs
	$(lib) $(opt) --crate-name transpose transpose-0.2.3/src/lib.rs --extern strength_reduce=libstrength_reduce.rlib --extern num_integer=libnum_integer.rlib
	$(lib) $(opt) --edition 2018 --crate-name primal_check primal-check-0.3.4/src/lib.rs --extern num_integer=libnum_integer.rlib
	$(lib) $(opt) --edition 2021 --crate-name rustfft rustfft-6.4.1/src/lib.rs --cfg 'feature="avx"' --cfg 'feature="sse"' --cfg 'feature="neon"' --extern num_integer=libnum_integer.rlib --extern num_complex=libnum_complex.rlib --extern num_traits=libnum_traits.rlib --extern transpose=libtranspose.rlib --extern strength_reduce=libstrength_reduce.rlib --extern primal_check=libprimal_check.rlib
	$(lib) $(opt) --edition 2018 --crate-name realfft realfft-3.5.1/src/lib.rs --extern rustfft=librustfft.rlib
	$(rust) $(opt) --edition 2021 -C lto=fat --extern rustfft=librustfft.rlib --extern realfft=librealfft.rlib "$(root)peer.rs" -o peer

check: peer
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	@for n in 256 1024 4096 16384 65536 1536 4800 12000 997 4093 16381; do \
	  for op in forward inverse rfft irfft; do \
	    ./hirsel "$$op-$$n" 0; ./peer . "$$op-$$n" 0; \
	  done; \
	done
