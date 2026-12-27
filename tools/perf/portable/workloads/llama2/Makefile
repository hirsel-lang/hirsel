root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -O3 -march=x86-64-v3 -ffp-contract=off
prompt := Once upon a time

.PHONY: check
check: hirsel fp q
	./hirsel generate 2
	./hirsel generate 4
	@set -e; for kv in 2 4; do for mode in fp q; do \
		./hirsel trace $$mode$$kv.bin tok.bin "$(prompt)" 128 hirsel.trace; \
		./$$mode trace $$mode$$kv.bin tok.bin "$(prompt)" 128 c.trace; \
		cmp hirsel.trace c.trace; \
	done; done; rm -f hirsel.trace c.trace

fp: $(root)peer.c $(root)upstream/run.c
	gcc $(flags) $< -o $@ -lm

q: $(root)peer.c $(root)upstream/runq.c
	gcc $(flags) -DQ8 $< -o $@ -lm
