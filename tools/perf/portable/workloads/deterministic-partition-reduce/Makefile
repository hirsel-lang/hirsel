SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/deterministic-partition-reduce
rev := 5a6bcec8168f94b8b7974398bc3cd4776ed94e31
flags := -O3 -DNDEBUG -march=x86-64-v3 -ffp-contract=off

.PHONY: check
check: peer hirsel
	@set -euo pipefail; \
	for mode in uniform hot; do for n in 4095 4096 4097 4194304; do \
	    ./hirsel corpus $$n $$mode > $$mode-$$n; \
	    ./peer corpus $$n $$mode | cmp - $$mode-$$n; \
	done; done; \
	./hirsel oracle > answers; \
	./peer oracle | cmp - answers; \
	sha256sum -c "$(root)corpus.sha256"; \
	rm -f uniform-{4095,4096,4097,4194304} hot-{4095,4096,4097,4194304} answers

tbb-$(rev).tgz:
	@set -euo pipefail; \
	if test -f "$(cache)/$@"; then \
	    cp "$(cache)/$@" "$@"; \
	else \
	    git init -q upstream; \
	    git -C upstream fetch -q --depth=1 https://github.com/uxlfoundation/oneTBB.git $(rev); \
	    git -C upstream archive --format=tar.gz $(rev) > "$@"; \
	fi

libtbb.so.12: tbb-$(rev).tgz
	echo "28e3e1605830fdd2d9fe0ee7180a769fa49e55b106325026a2b076dd349b0c22  $<" | sha256sum -c -
	mkdir -p tbb
	tar -xzf "$<" -C tbb
	cmake -S tbb -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS_RELEASE="$(flags)" -DTBB_TEST=OFF -DTBB_STRICT=OFF -DTBBMALLOC_BUILD=OFF
	cmake --build build --target tbb -j4
	cp -L build/*_release/libtbb.so.12 "$@"

peer: $(root)peer.cpp libtbb.so.12
	$(CXX) -std=c++20 $(flags) -pthread -Itbb/include "$<" -L. -Wl,-rpath,'$$ORIGIN' -l:libtbb.so.12 -o "$@"
