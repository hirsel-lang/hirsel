SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
setup := $(CURDIR)
LIBPSL_REV := c486db8d221cbac55f87508d4da4db4497760997
PSL_SHA256 := 348a1a96b2f6c11fcb3fcc49ffd1a82b2511fd99a8ab2c5a0ec91bd0c3b13b6c
rows := plain capitals deep wild-excl idn-utf8 idn-punycode unregistrable random-cold registered-owned domain-bucket

.PHONY: all peer corpus check

all: peer corpus

$(setup)/libpsl/.checked_out:
	@set -eu; \
	if [ ! -d $(setup)/libpsl/.git ]; then \
	  git clone --quiet --no-checkout --filter=blob:none https://github.com/rockdaboot/libpsl.git $(setup)/libpsl; \
	fi; \
	git -C $(setup)/libpsl checkout --quiet $(LIBPSL_REV); \
	touch $@

$(setup)/libpsl.h: $(setup)/libpsl/.checked_out
	sed \
	  -e 's/@LIBPSL_VERSION@/0.23.3/g' \
	  -e 's/@LIBPSL_VERSION_MAJOR@/0/g' \
	  -e 's/@LIBPSL_VERSION_MINOR@/23/g' \
	  -e 's/@LIBPSL_VERSION_PATCH@/3/g' \
	  -e 's/@LIBPSL_VERSION_NUMBER@/0x001703/g' \
	  $(setup)/libpsl/include/libpsl.h.in > $@

$(setup)/suffixes_dafsa.h: $(setup)/libpsl/.checked_out $(root)public_suffix_list.dat
	@echo "$(PSL_SHA256)  $(root)public_suffix_list.dat" | sha256sum --quiet -c -
	python3 $(setup)/libpsl/src/psl-make-dafsa --output-format=cxx+ $(root)public_suffix_list.dat $@

peer: $(setup)/libpsl.h $(setup)/suffixes_dafsa.h $(root)peer.c
	clang -std=c11 -O3 -march=x86-64-v3 -flto -DENABLE_BUILTIN -DPACKAGE_VERSION=\"0.23.3\" \
	  -I$(setup)/libpsl/include -I$(setup)/libpsl/src -I$(setup) \
	  $(root)peer.c $(setup)/libpsl/src/psl.c $(setup)/libpsl/src/lookup_string_in_fixed_set.c \
	  -o $(setup)/peer
	@info=$$($(setup)/peer info); \
	echo "$$info" | grep -q '"suffixes":10526,"exceptions":8,"wildcards":324' || { echo "unexpected libpsl rule count: $$info" >&2; exit 1; }

corpus: $(root)corpus.c $(root)public_suffix_list.dat $(root)corpus.sha256
	@echo "$(PSL_SHA256)  $(root)public_suffix_list.dat" | sha256sum --quiet -c -
	clang -std=c11 -O2 $(root)corpus.c -o $(setup)/corpus.gen
	mkdir -p $(setup)/corpus
	(cd $(setup)/corpus && $(setup)/corpus.gen $(root)public_suffix_list.dat && sha256sum --quiet -c $(root)corpus.sha256)

check: all
	@set -eu; mkdir -p $(setup)/check; for row in $(rows); do \
	  ho=$$($(setup)/hirsel-bin "$$row" check); \
	  po=$$($(setup)/peer "$$row" $(setup) $(setup)/check); \
	  hd=$$(echo "$$ho" | sed -n 's/.*"digest":"\([0-9]*\)".*/\1/p'); \
	  pd=$$(echo "$$po" | sed -n 's/.*"digest":"\([0-9]*\)".*/\1/p'); \
	  hl=$$(echo "$$ho" | sed -n 's/.*"live":"\([0-9]*\)".*/\1/p'); \
	  pl=$$(echo "$$po" | sed -n 's/.*"live":"\([0-9]*\)".*/\1/p'); \
	  hf=$$(echo "$$ho" | sed -n 's/.*"found":\([0-9]*\).*/\1/p'); \
	  pf=$$(echo "$$po" | sed -n 's/.*"found":\([0-9]*\).*/\1/p'); \
	  test -n "$$hd" -a "$$hd" = "$$pd" -a "$$hl" = "$$pl" -a "$$hf" = "$$pf" || { \
	    echo "parity mismatch on $$row: hirsel=$$ho peer=$$po" >&2; exit 1; \
	  }; \
	done
