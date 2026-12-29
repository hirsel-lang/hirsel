root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
arm_url := https://github.com/ARM-software/optimized-routines/archive/4be260a5117480382690c6d8c300bc784e927d76.tar.gz
flags := -O3 -DNDEBUG -march=x86-64-v3 -fno-fast-math -ffp-contract=off
math := arm-src/math
sources := exp exp2 log log2 exp_data log_data log2_data pow_log_data math_err
rows := exp exp2 ln log2 pow

.PHONY: all check
.DELETE_ON_ERROR:
all: peer

arm.tar.gz: $(root)arm-routines.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(arm_url)
	sha256sum --quiet -c $<

peer: $(root)peer.c $(root)shared.c $(root)Makefile arm.tar.gz
	sha256sum --quiet -c $(root)arm-routines.sha256
	mkdir -p arm-src
	tar -xzf arm.tar.gz -C arm-src --strip-components=1
	cc $(flags) -I$(math) -I$(math)/include $(root)peer.c $(root)shared.c \
		$(addprefix $(math)/,$(addsuffix .c,$(sources))) -lcrypto -lm -o $@

check: peer hirsel
	sha256sum --quiet -c $(root)arm-routines.sha256
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check
	./peer check > checked.txt
	cmp $(root)answers.txt checked.txt
	rm -f checked.txt $(addsuffix .bits,$(rows)) $(addsuffix .special,$(rows))
