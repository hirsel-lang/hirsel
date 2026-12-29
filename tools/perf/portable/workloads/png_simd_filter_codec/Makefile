SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -DPNG_INTEL_SSE_OPT=1 -D_POSIX_C_SOURCE=200809L
png := png pngerror pngget pngmem pngpread pngread pngrio pngrtran pngrutil pngset pngtrans pngwio pngwrite pngwtran intel/intel_init intel/filter_sse2_intrinsics

.PHONY: check peer
peer:
	cd "$(root)" && sha256sum --quiet -c sources.sha256
	tar -xzf "$(root)peer/libpng.tar.gz"
	tar -xzf "$(root)peer/zlib.tar.gz"
	cp libpng/scripts/pnglibconf.h.prebuilt libpng/pnglibconf.h
	$(CC) $(flags) -Ilibpng -Izlib "$(root)peer.c" $(png:%=libpng/%.c) zlib/*.c -lm -o peer

check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel verify
	./peer verify
