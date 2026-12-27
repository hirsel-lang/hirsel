root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
nanoflann := $(root)third_party/nanoflann

.PHONY: check
check: peer hirsel
	@set -e; for cloud in 0 1 2 3 4 5; do \
		for mode in inputs answers; do \
			./peer $$mode $$cloud > peer.$$mode; \
			./hirsel $$mode $$cloud > hirsel.$$mode; \
			cmp peer.$$mode hirsel.$$mode; \
		done; \
		case $$cloud in 2|5) ;; *) ./peer measured $$cloud | cmp - hirsel.answers ;; esac; \
	done; rm -f peer.inputs peer.answers hirsel.inputs hirsel.answers

peer: $(root)peer.cpp $(nanoflann)/nanoflann.hpp
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -ffp-contract=off -I$(nanoflann) $< -o $@
