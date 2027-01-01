SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std-uri-rfc3986-parse/upstream
rev := fe754ef0d62c882747222c4455cb028b03dca33b
ops := parse resolve decode encode query

.PHONY: all check measure
all: check

# Share the pinned upstream objects only. Each setup builds its own driver.
peer: $(root)peer.cpp $(root)Makefile
	@if ! git -C "$(cache)" cat-file -e $(rev) 2>/dev/null; then
		mkdir -p "$(cache)"
		git init -q "$(cache)"
		git -C "$(cache)" fetch -q --depth=1 https://github.com/uriparser/uriparser.git $(rev)
	fi
	mkdir -p uriparser
	git -C "$(cache)" archive $(rev) include src | tar -xf - -C uriparser
	printf '#define PACKAGE_VERSION "1.0.3"\n#define HAVE_REALLOCARRAY 1\n' > uriparser/src/UriConfig.h
	gcc -O3 -DNDEBUG -march=x86-64-v3 -Iuriparser/include -Iuriparser/src \
		"$(root)peer.cpp" uriparser/src/*.c -lstdc++ -o peer

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel oracle
	./peer oracle
	for op in $(ops); do cmp "$$op.hirsel" "$$op.peer"; done

measure: check
	@for op in $(ops); do
		for exe in hirsel peer; do
			./"$$exe" "$$op" 1 > "results-$$op-$$exe.json"
		done
		diff -u <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' "results-$$op-hirsel.json") \
			<(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' "results-$$op-peer.json")
	done
