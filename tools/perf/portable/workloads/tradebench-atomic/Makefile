SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: peer check
peer: $(root)peer.cpp
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra $< -o $@

check: peer hirsel
	set -- "$$(mktemp)" "$$(mktemp)" "$$(mktemp)"
	trap 'rm -f "$$@" "$$1" "$$2"' EXIT
	for n in 1 1000; do
		./hirsel atomic "$$n" | sed -E 's/,"kernel_ns":[0-9]+//' >"$$1"
		./peer atomic "$$n" | sed -E 's/,"kernel_ns":[0-9]+//' >"$$2"
		cmp "$(root)expected.atomic.$$n.json" "$$1"
		cmp "$$1" "$$2"
	done
