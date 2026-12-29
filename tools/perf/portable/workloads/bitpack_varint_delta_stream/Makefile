SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 15dd2488d17ff21d0b6d5c1579485ae80aa63b07
header := 29872a7f35b3ca51c8ecfd76214ee80c8c3489b19b01b39bdbbb99a0437b9768
.PHONY: check peer
check: peer
	./hirsel check
	./peer read-hirsel

peer:
	@set -eu; if [[ ! -d upstream/.git ]]; then \
	    mkdir upstream; git -C upstream init -q; \
	    git -C upstream fetch -q --no-tags --depth=1 https://github.com/mas-bandwidth/yojimbo.git $(rev); \
	    git -C upstream checkout -q --detach $(rev); \
	fi; \
	test "$$(git -C upstream rev-parse HEAD)" = "$(rev)"; \
	echo "$(header)  upstream/serialize/serialize.h" | sha256sum -c -
	g++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -Iupstream "$(root)peer.cc" -o peer
	./peer generate
	sha256sum -c "$(root)corpus.sha256"
