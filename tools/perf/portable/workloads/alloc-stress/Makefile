root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
workloads := alloc-test larson xmalloc cache-scratch

.PHONY: check
check: hirsel c rust
	@set -e; for name in $(workloads); do \
		for threads in 1 4 8 16; do \
			for peer in c rust hirsel; do ./$$peer $$name $$threads 1 check > $$peer.seen; done; \
			cmp c.seen rust.seen; \
			cmp c.seen hirsel.seen; \
		done; \
	done; rm -f *.seen

c: $(root)peer.c
	gcc -O3 -march=x86-64-v3 -pthread -Wall -Wextra $< -o $@

rust: $(root)peer.rs
	rustc --edition 2021 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 $< -o $@
