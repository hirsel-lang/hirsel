root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -O3 -fopenmp-simd -ffp-contract=off -ffunction-sections -fdata-sections -Wl,--gc-sections
src := $(root)peer.c $(root)third_party/scipy/signal.h

.PHONY: all
all: native sse2
	./native generate 44100 1 0 > 44-1.pcm
	./native generate 44100 2 0 > 44-2.pcm
	./native generate 48000 1 0 > 48-1.pcm
	./native generate 48000 2 0 > 48-2.pcm

native: $(src)
	gcc $(flags) -march=x86-64-v3 "$<" -lm -o $@

sse2: $(src)
	gcc $(flags) "$<" -lm -o $@
