root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: check
check: hirsel c
	@set -e; for engine in c hirsel; do \
		for kind in corpus tar zstd gzip; do ./$$engine pack $$kind $$engine.$$kind; done; \
	done
	cmp c.corpus hirsel.corpus
	cmp c.tar hirsel.tar
	sha256sum -c $(root)corpus.sha256
	@set -e; for from in c hirsel; do \
		for by in c hirsel; do \
			for kind in zstd gzip; do \
				./$$by unpack $$kind $$from.$$kind seen; \
				cmp c.corpus seen; \
			done; \
			./$$by unpack tar $$from.tar $$by.tree; \
		done; \
		cmp c.tree hirsel.tree; \
	done; rm -f seen *.tree

c: $(root)peer.c
	gcc -O3 -march=x86-64-v3 -Wall -Wextra $< -o $@ -l:libzstd.so.1 -l:libz.so.1
