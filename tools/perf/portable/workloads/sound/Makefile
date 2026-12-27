root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -O3 -ffp-contract=off -ffunction-sections -fdata-sections -Wl,--gc-sections
src := $(root)peer.c $(root)third_party/miniaudio/miniaudio.h

.PHONY: all
all: native scalar
	./native generate "$(root)side.ir"
	@set -e; for v in 1 16 64; do for k in voice mix filter graph pitch hrtf reverb; do \
		n=$$((2048 / v)); peer=native; \
		case $$k in hrtf) n=$$((256 / v)); peer=scalar;; reverb) n=512; peer=scalar;; esac; \
		./$$peer $$k $$v $$n gold; ./native $$k $$v $$n >/dev/null; \
		if test -x ./hirsel; then ./hirsel $$k $$v $$n; fi; \
	done; done

native: $(src)
	gcc $(flags) -march=x86-64-v3 "$<" -lcrypto -lm -o $@

scalar: $(src)
	gcc $(flags) -fno-tree-vectorize -DSCALAR "$<" -lcrypto -lm -o $@
