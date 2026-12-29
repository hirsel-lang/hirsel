SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 9c28114a38866f6deeaa826db918293bc28ae410
cache := $(HOME)/.cache/hirsel-bench-peers/snappy-block-decode
CXX ?= c++
flags := -std=c++11 -O3 -DNDEBUG -march=x86-64-v3

.PHONY: all peer inputs verify
all: peer verify

peer: $(root)peer.cpp
	@set -euo pipefail; \
	dest=$$(pwd)/peer; \
	mkdir -p "$(cache)"; \
	if [[ ! -d "$(cache)/upstream/.git" ]]; then git init -q "$(cache)/upstream"; fi; \
	(cd "$(cache)/upstream" && if ! git cat-file -e $(rev) 2>/dev/null; then git fetch -q --depth=1 https://github.com/google/snappy.git $(rev); fi && git checkout -q --detach $(rev) && test "$$(git rev-parse HEAD)" = "$(rev)"); \
	cd "$(cache)/upstream"; \
sed -e 's/$${HAVE_SYS_UIO_H_01}/1/g' -e 's/$${PROJECT_VERSION_MAJOR}/1/g' -e 's/$${PROJECT_VERSION_MINOR}/3/g' -e 's/$${PROJECT_VERSION_PATCH}/1/g' snappy-stubs-public.h.in > snappy-stubs-public.h; \
	$(CXX) $(flags) -I. "$(root)peer.cpp" snappy.cc snappy-sinksource.cc snappy-stubs-internal.cc -o "$(cache)/peer"; \
	cp "$(cache)/peer" "$$dest"

inputs: peer
	./peer generate .
	sha256sum --quiet -c "$(root)corpus.sha256"

verify: inputs
	./peer check .
	./hirsel check
	for mode in declared_length decode_into decode reject; do ./hirsel "$$mode" 1; ./peer run . "$$mode" 1; done
