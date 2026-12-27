root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
mimalloc := $(root)third_party/mimalloc
caps := 256 4096 65536
operations := 2000000

.PHONY: check
check: churn peer model
	for cap in $(caps); do ./model trace $$cap trace-$$cap || exit 1; done
	sha256sum -c $(root)trace.sha256
	@set -e; for cap in $(caps); do \
		truncate -s $$((4 * $(operations))) trace-$$cap; \
		./model expect trace-$$cap $$cap 65536 model.seen; \
		./peer trace-$$cap $$cap malloc 65536 check peer.seen; \
		cmp model.seen peer.seen; \
		./churn trace-$$cap $$cap 65536 check churn.seen; \
		cmp model.seen churn.seen; \
	done; rm -f *.seen

model: $(root)model.c
	gcc -O3 -march=x86-64-v3 $< -o $@

peer: $(root)peer.c $(wildcard $(mimalloc)/src/*.[ch])
	gcc -O3 -DNDEBUG -march=x86-64-v3 -DMI_OPTIMIZE=3 -DMI_BUILD_TESTS=OFF -I$(mimalloc)/include $< $(mimalloc)/src/static.c -o $@ -lpthread
