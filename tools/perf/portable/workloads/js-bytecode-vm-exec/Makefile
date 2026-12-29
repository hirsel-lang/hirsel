root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
build_root ?= $(root).build
quickjs_rev := 1be9d97be830a174ac53ff64fa3d819d264c62df
quickjs_url := https://github.com/quickjs-ng/quickjs/archive/$(quickjs_rev).tar.gz
archive := $(build_root)/quickjs.tar.gz
src := $(build_root)/quickjs-$(quickjs_rev)
qjs := $(src)/build/qjs
peer := $(build_root)/peer

.PHONY: all check clean
all: $(peer)

$(build_root):
	mkdir -p $@

$(archive): $(build_root) $(root)quickjs.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(quickjs_url)
	( cd $(build_root) && sha256sum --quiet -c $(root)quickjs.sha256 )

$(src): $(archive)
	tar -xzf $< -C $(build_root)
	test -d $@

$(qjs): $(src)
	$(MAKE) -C $(src) -j$${HIRSEL_MAX_JOBS:-4}

tmp_peer := $(build_root)/peer.c
$(tmp_peer): $(root)peer.c $(qjs)
	cp $(root)peer.c $@

$(peer): $(tmp_peer) $(qjs)
	cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -I$(src) $(tmp_peer) \
		$(src)/build/libqjs.a $(src)/build/libqjs-libc.a -lm -ldl -lpthread -o $@

check: $(peer)
	( cd $(root) && sha256sum --quiet -c corpus.sha256 )
	$(peer) check $(root) | cmp - $(root)answers.tsv

clean:
	rm -rf -- $(build_root)
