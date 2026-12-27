src := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
peer := $(src)third_party/yoga
sources := $(shell find "$(peer)/yoga" -name '*.cpp' | sort)

.PHONY: check
check: yoga
	cp "$(src)tree8" "$(src)tree64" .
	@set -e; for tree in tree8 tree64; do \
		for mode in full resize; do \
			./yoga $$tree $$mode 2 > $$mode.yoga; \
			./hirsel $$tree $$mode 2 > $$mode.hirsel; \
			cmp $$mode.yoga $$mode.hirsel; \
		done; \
		cmp full.yoga resize.yoga; \
	done

yoga: $(src)peer.cpp $(sources)
	g++ -std=c++20 -O3 -DNDEBUG -ffp-contract=off -I"$(peer)" $^ -lcrypto -o $@
