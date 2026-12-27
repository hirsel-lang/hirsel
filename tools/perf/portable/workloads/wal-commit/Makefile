root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: check
check: hirsel c
	@set -e; for writers in 1 16; do \
		for engine in hirsel c; do ./$$engine $$writers 500 $$engine-$$writers.log check > $$engine.seen; done; \
		cmp hirsel.seen c.seen; \
		cmp hirsel-$$writers.log c-$$writers.log; \
	done
	sha256sum -c $(root)log.sha256
	rm -f *.seen *-1.log *-16.log

c: $(root)peer.c
	gcc -O3 -march=x86-64-v3 -pthread -Wall -Wextra $< -o $@ -l:libz.so.1
