SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
cache := $(HOME)/.cache/hirsel-bench-peers/jwt_jws_verify_claims
flags := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
rev := 3b6f68fcd21311143bbeb83e78e3a6001cc15ae5
.PHONY: peer check
peer:
	@mkdir -p "$(cache)"
	@{ cd "$(root)" && sha256sum Makefile crates.mk sources.sha256 corpus.rs peer.rs && rustc -Vv; } > "$(cache)/current.inputs"
	@if ! cmp -s "$(cache)/current.inputs" "$(cache)/built.inputs"; then touch "$(cache)/rebuild"; fi
	$(MAKE) -j4 -C "$(cache)" -f "$(root)Makefile" native
	cp "$(cache)/current.inputs" "$(cache)/built.inputs"
	cp "$(cache)/native" peer
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"

sources: $(wildcard rebuild) $(root)sources.sha256 $(root)crates.mk $(root)Makefile
	@while read -r hash file; do \
	  if ! echo "$$hash  $$file" | sha256sum --status -c -; then \
	    cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	      curl -fsSL --retry 3 -o "$$file" https://static.crates.io/crates/"$${file%-*}"/"$$file"; \
	  fi; \
	  echo "$$hash  $$file" | sha256sum --quiet -c -; tar xf "$$file"; \
	done < "$(root)sources.sha256"
	grep -Fq '$(rev)' jsonwebtoken-12.0.0/.cargo_vcs_info.json
	touch $@

export CARGO_PKG_VERSION_PATCH := 229
export RUSTC := rustc
export TARGET := x86_64-unknown-linux-gnu
cfg-proc-macro2 := --cfg wrap_proc_macro
cfg-curve25519-dalek := --cfg 'curve25519_dalek_bits="64"' --cfg 'curve25519_dalek_backend="simd"'
cfg-num-traits := --cfg has_total_cmp
cfg-serde := --cfg if_docsrs_then_no_serde_core
cfg-serde_json := --cfg 'fast_arithmetic="64"'

define crate
lib$(or $7,$(subst -,_,$1)).$6: sources $(foreach dep,$5,$(lastword $(subst =, ,$(dep))))
	@echo "rustc $1 $2"
	$(if $(filter serde serde_core,$1),@rustc --edition $3 $1-$2/build.rs -o $1-build && OUT_DIR=$(CURDIR)/$1-$2 ./$1-build >/dev/null)
	@OUT_DIR=$(CURDIR)/$1-$2 rustc $(flags) --edition $3 --crate-name $(subst -,_,$1) \
	    --crate-type $(if $(filter so,$6),proc-macro --extern proc_macro,rlib) -L dependency=. \
	    $(cfg-$1) $(foreach f,$4,--cfg 'feature="$(f)"') $(addprefix --extern ,$5) \
	    --cap-lints allow $1-$2/src/lib.rs -o $$@
endef
include $(root)crates.mk

native: $(root)peer.rs $(root)corpus.rs libjsonwebtoken.rlib
	rustc --edition 2024 $(flags) -C lto=fat -C link-arg=-Wl,--wrap=clock_gettime -L dependency=. \
	    --extern jsonwebtoken=libjsonwebtoken.rlib --extern serde=libserde.rlib \
	    --extern serde_json=libserde_json.rlib --extern base64=libbase64.rlib \
	    --extern p256=libp256.rlib --extern ed25519_dalek=libed25519_dalek.rlib $< -o $@

check: peer hirsel
	./peer oracle > peer.answers
	./hirsel oracle > hirsel.answers
	cmp peer.answers hirsel.answers
	./peer cross
	./peer boundary
	sha256sum --quiet -c "$(root)answers.sha256"
