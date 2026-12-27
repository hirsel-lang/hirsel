root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
blake3 := $(root)third_party/blake3

.PHONY: check
check: peer hirsel
	./peer oracle > peer.oracle & ./hirsel oracle > hirsel.oracle && wait
	cmp peer.oracle hirsel.oracle
	test "$$(wc -l < peer.oracle)" = 730
	rm peer.oracle hirsel.oracle

peer: $(root)peer.c $(wildcard $(blake3)/*.[ch])
	gcc -O3 -DNDEBUG -march=x86-64-v3 -DBLAKE3_NO_AVX512=1 -I$(blake3) $(filter %.c,$^) -o $@
