SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/intx-u256-arith
rev := 61abddda70b3da9698dd9651dbb0f73fb74f4d88
flags := -O3 -DNDEBUG -march=x86-64-v3 -std=c++20

.PHONY: check peer
peer:
	@set -euo pipefail; \
	mkdir -p "$(cache)/include/intx"; cd "$(cache)"; \
	if ! test -d upstream/.git; then git init -q upstream; fi; \
	if ! git -C upstream cat-file -e $(rev) 2>/dev/null; then \
	    git -C upstream fetch -q --depth=1 https://github.com/chfast/intx.git $(rev); \
	fi; \
	test "$$(git -C upstream rev-parse $(rev)^{commit})" = "$(rev)"; \
	git -C upstream show $(rev):include/intx/intx.hpp > include/intx/intx.hpp; \
	c++ --version; \
	c++ $(flags) -Iinclude "$(root)peer.cc" -lcrypto -o peer; \
	c++ $(flags) -Iinclude "$(root)corpus.cc" -o corpus
	@if [[ "$$PWD" != "$(cache)" ]]; then cp "$(cache)"/{peer,corpus} .; fi

check: peer hirsel
	./corpus
	sha256sum -c "$(root)corpus.sha256"
	@set -euo pipefail; \
	while read -r row digest; do \
	    ./peer "$$row" 0 . >ref; \
	    ./hirsel "$$row" 0 >our; \
	    cmp our ref || { echo "$$row: different results" >&2; exit 1; }; \
	    echo "$$digest  ref" | sha256sum --quiet -c -; \
	done < "$(root)answers.txt"
