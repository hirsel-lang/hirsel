SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 16c9597b73ec5b6b8ed55f4249a5ac854892544c
flags := --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
ucd := https://www.unicode.org/Public/18.0.0/ucd
tinyvec := tinyvec-1.13.3
macros := tinyvec_macros-0.1.1
.DELETE_ON_ERROR:
.PHONY: all check measure
all: check

upstream-$(rev)/src/lib.rs:
	git init -q upstream-$(rev)
	git -C upstream-$(rev) fetch -q --depth=1 https://github.com/unicode-rs/unicode-normalization.git $(rev)
	git -C upstream-$(rev) checkout -q --detach $(rev)

$(tinyvec).crate:
	curl -fsSL --retry 3 https://static.crates.io/crates/tinyvec/$@ -o $@
	echo "fd3ca314f692efd6c868f8408f53fe444634a845f96c028b97d35f6a1f79f0ee  $@" | sha256sum -c -
$(macros).crate:
	curl -fsSL --retry 3 https://static.crates.io/crates/tinyvec_macros/$@ -o $@
	echo "1f3ccbac311fea05f86f61904b462b55fb3df8837a366dfc601a0161d0532f20  $@" | sha256sum -c -

libtinyvec.rlib: $(tinyvec).crate $(macros).crate $(root)Makefile
	tar -xzf $(macros).crate
	tar -xzf $(tinyvec).crate
	rustc $(flags) --crate-type rlib --crate-name tinyvec_macros $(macros)/src/lib.rs
	rustc $(flags) --crate-type rlib --crate-name tinyvec --cfg 'feature="alloc"' \
		--extern tinyvec_macros=libtinyvec_macros.rlib $(tinyvec)/src/lib.rs
libunicode_normalization.rlib: upstream-$(rev)/src/lib.rs libtinyvec.rlib
	rustc $(flags) --crate-type rlib --crate-name unicode_normalization --cfg 'feature="std"' \
		-L dependency=. --extern tinyvec=libtinyvec.rlib $<
NormalizationTest.txt CaseFolding.txt:
	curl -fsSL --retry 3 $(ucd)/$@ -o $@
peer: $(root)peer.rs libunicode_normalization.rlib NormalizationTest.txt CaseFolding.txt
	rustc $(flags) -L dependency=. --extern unicode_normalization=libunicode_normalization.rlib $< -o $@
check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer oracle
	./hirsel oracle
	for f in nfc nfd nfkc nfkd casefold bad; do cmp "$$f.hirsel" "$$f.peer"; done
measure: check
	for op in nfc nfd nfkc casefold validate lossy; do \
		for exe in hirsel peer; do ./$$exe $$op 1 > results-$$op-$$exe.json; done; \
		diff -u <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-hirsel.json) \
			<(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-peer.json); \
	done
