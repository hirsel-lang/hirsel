root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cq := $(root)third_party/concurrentqueue

.PHONY: check
check: peer hirsel
	@set -e; \
	for cap in 64 1024 65536; do \
		for payload in 0 8 64 256; do \
			./peer refuse $$cap $$payload > peer.refuse; \
			./hirsel refuse $$cap $$payload > hirsel.refuse; \
			cmp peer.refuse hirsel.refuse; \
		done; \
	done; \
	for p in 1 2 4 8; do \
		for c in 1 2 4 8; do \
			./peer inputs $$p $$c 1024 8 2048 > peer.in; \
			./hirsel inputs $$p $$c 1024 8 2048 > hirsel.in; \
			cmp peer.in hirsel.in; \
			./peer check $$p $$c 1024 8 2048 > peer.chk; \
			./hirsel check $$p $$c 1024 8 2048 > hirsel.chk; \
			cmp peer.chk hirsel.chk; \
		done; \
	done; \
	for cap in 64 1024 65536; do \
		for payload in 0 8 64 256; do \
			./peer check 4 4 $$cap $$payload 4096 > peer.chk; \
			./hirsel check 4 4 $$cap $$payload 4096 > hirsel.chk; \
			cmp peer.chk hirsel.chk; \
		done; \
	done; \
	rm -f peer.refuse hirsel.refuse peer.in hirsel.in peer.chk hirsel.chk

peer: $(root)peer.cpp $(cq)/concurrentqueue.h $(cq)/blockingconcurrentqueue.h $(cq)/lightweightsemaphore.h
	c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -pthread -I$(cq) $< -o $@
