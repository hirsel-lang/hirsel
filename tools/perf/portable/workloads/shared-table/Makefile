root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: check
check: hirsel rust
	@set -e; for every in 1024 16; do \
		./rust 1 $$every 1 check > want.seen; \
		for cores in 1 2 4 8; do \
			./rust $$cores $$every 1 check | cmp want.seen -; \
			./hirsel $$cores $$every 1 check | cmp want.seen -; \
		done; \
	done; rm -f want.seen

rust: $(root)peer.rs
	rustc --edition 2021 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 $< -o $@
