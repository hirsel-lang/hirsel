SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 35ee5c10a5ff119d9e9197a475bd27fbe260978f
flags := --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
ucd := https://www.unicode.org/Public/18.0.0/ucd
inputs := GraphemeBreakTest.txt GraphemeBreakProperty.txt DerivedGeneralCategory.txt \
          DerivedCoreProperties.txt EastAsianWidth.txt HangulSyllableType.txt emoji-data.txt
.DELETE_ON_ERROR:
.PHONY: all prepare check measure
all: check

upstream-$(rev)/src/lib.rs:
	git init -q upstream-$(rev)
	git -C upstream-$(rev) fetch -q --depth=1 https://github.com/unicode-rs/unicode-segmentation.git $(rev)
	git -C upstream-$(rev) checkout -q --detach $(rev)

libunicode_segmentation.rlib: upstream-$(rev)/src/lib.rs $(root)Makefile
	test "$$(git -C upstream-$(rev) rev-parse HEAD)" = "$(rev)"
	rustc $(flags) --crate-type rlib --crate-name unicode_segmentation $<
peer: $(root)peer.rs libunicode_segmentation.rlib
	rustc $(flags) --extern unicode_segmentation=libunicode_segmentation.rlib $< -o $@

GraphemeBreakTest.txt GraphemeBreakProperty.txt: subdir := auxiliary/
DerivedGeneralCategory.txt: subdir := extracted/
emoji-data.txt: subdir := emoji/
$(inputs):
	curl -fsSL --retry 3 $(ucd)/$(subdir)$@ -o $@

prepare: peer $(inputs)
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
check: prepare hirsel
	./peer oracle
	./hirsel oracle
	cmp oracle.peer oracle.hirsel
measure: check
	for op in graphemes next-boundary cluster-cells cells span-cells; do \
		for exe in hirsel peer; do ./$$exe $$op 1 > results-$$op-$$exe.json; done; \
		diff -u <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-hirsel.json) \
			<(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-peer.json); \
	done
