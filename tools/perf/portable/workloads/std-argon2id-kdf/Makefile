SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std-argon2id-kdf
rev := 62358ba2123abd17fccf2a108a301d4b52c01a7c
archive := argon2-$(rev).tar

$(archive):
	@set -euo pipefail; \
	if test -f "$(cache)/$@"; then \
	    cp "$(cache)/$@" "$@"; \
	else \
	    repo=$$(mktemp -d ./source.XXXXXXXX); \
	    git init -q "$$repo"; \
	    git -C "$$repo" fetch -q --depth=1 https://github.com/P-H-C/phc-winner-argon2.git $(rev); \
	    test "$$(git -C "$$repo" rev-parse FETCH_HEAD)" = "$(rev)"; \
	    git -C "$$repo" archive --format=tar $(rev) include src > "$@.tmp"; \
	    mv "$@.tmp" "$@"; \
	fi

peer: $(root)peer.c $(archive) $(root)Makefile
	echo "c4ce6981069f1c7e5ac45e6eabb7f801b1c285dc1c73598b888e6a8a73de6b0a  $(archive)" | sha256sum -c -
	mkdir -p libargon2
	tar -xf $(archive) -C libargon2
	cc -O3 -DNDEBUG -march=x86-64-v3 -pthread -Ilibargon2/include -Ilibargon2/src \
	    "$<" libargon2/src/{argon2,core,encoding,thread,opt,blake2/blake2b}.c -o "$@"

.PHONY: check
check: peer hirsel
	@set -euo pipefail; \
	mapfile -t malformed < "$(root)malformed.txt"; \
	./peer oracle "$${malformed[@]}" > answers; \
	grep '^input ' answers > inputs; \
	grep '^phc ' answers > phcs; \
	sha256sum -c "$(root)corpus.sha256"; \
	./hirsel oracle "$${malformed[@]}" > actual; \
	cmp answers actual
