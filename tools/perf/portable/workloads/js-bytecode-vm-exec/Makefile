root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
build_root ?= $(root).build
quickjs_rev := 1be9d97be830a174ac53ff64fa3d819d264c62df
quickjs_url := https://github.com/quickjs-ng/quickjs/archive/$(quickjs_rev).tar.gz
archive := $(build_root)/quickjs.tar.gz
src := $(build_root)/quickjs-$(quickjs_rev)
lib := $(src)/build/libqjs.a
flags := -march=x86-64-v3 -flto=auto -ffat-lto-objects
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

$(lib): $(src)
	cmake -S $(src) -B $(src)/build -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS="$(flags)"
	cmake --build $(src)/build --target qjs -j$${HIRSEL_MAX_JOBS:-4}

tmp_peer := $(build_root)/peer.c
$(tmp_peer): $(root)peer.c $(lib)
	cp $(root)peer.c $@

$(peer): $(tmp_peer) $(lib)
	cc -std=c11 -O3 -DNDEBUG $(flags) -I$(src) $(tmp_peer) \
		$(lib) -lm -ldl -lpthread -o $@

check: $(peer)
	( cd $(root) && sha256sum --quiet -c corpus.sha256 )
	$(peer) check $(root) | cmp - $(root)answers.tsv

clean:
	rm -rf -- $(build_root)
