SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 62153d98a777e0676876768b79426424c690178b
native := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 -L .
lib := rustc $(native) --cap-lints allow --crate-type rlib
std := --cfg 'feature="default"' --cfg 'feature="std"'

.PHONY: all check
all: peer

check: hirsel peer
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	for shape in u64 bytes; do for mode in unique-owner snapshot-cow; do \
		./hirsel check $$shape $$mode > $$shape-$$mode.log; \
		./peer check $$shape $$mode . | cmp - $$shape-$$mode.log; \
	done; done
	sha256sum --quiet -c $(root)answers.txt

peer: $(root)peer.rs libimbl.rlib
	rustc --edition 2021 $(native) -C lto=fat --extern imbl=libimbl.rlib $< -o $@

libimbl.rlib: $(root)sources.sha256
	curl -fsSL --retry 3 -o imbl.tar.gz https://codeload.github.com/jneem/imbl/tar.gz/$(rev)
	while read -r hash file; do \
		if [[ $$file == *.crate ]]; then \
			curl -fsSL --retry 3 -o "$$file" "https://static.crates.io/crates/$${file%-*}/$$file"; \
		fi; \
	done < $<
	sha256sum --quiet -c $<
	tar -xzf imbl.tar.gz
	for f in *.crate; do tar -xzf "$$f"; done
	$(lib) --edition 2021 --crate-name archery archery-*/src/lib.rs
	$(lib) --edition 2018 --crate-name bytemuck bytemuck-*/src/lib.rs
	$(lib) --edition 2015 --crate-name equivalent equivalent-*/src/lib.rs
	$(lib) --edition 2021 --crate-name imbl_sized_chunks $(std) imbl-sized-chunks-*/src/lib.rs
	$(lib) --edition 2021 --crate-name rand_core rand_core-*/src/lib.rs
	$(lib) --edition 2021 --crate-name rand_xoshiro --extern rand_core=librand_core.rlib rand_xoshiro-*/src/lib.rs
	$(lib) --edition 2018 --crate-name safe_arch --cfg 'feature="bytemuck"' --extern bytemuck=libbytemuck.rlib safe_arch-*/src/lib.rs
	$(lib) --edition 2018 --crate-name wide $(std) --extern bytemuck=libbytemuck.rlib --extern safe_arch=libsafe_arch.rlib wide-*/src/lib.rs
	$(lib) --edition 2018 --crate-name imbl --extern archery=libarchery.rlib --extern equivalent=libequivalent.rlib \
		--extern rand_core=librand_core.rlib --extern rand_xoshiro=librand_xoshiro.rlib \
		--extern imbl_sized_chunks=libimbl_sized_chunks.rlib --extern wide=libwide.rlib imbl-$(rev)/src/lib.rs
