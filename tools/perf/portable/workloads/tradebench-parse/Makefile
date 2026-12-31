SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

.PHONY: peer check
peer: $(root)peer.cpp
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra $< -o $(root)peer

check: peer
	set -- "$$(mktemp)" "$$(mktemp)"
	trap 'rm -f "$$@" "$$1" "$$2"' EXIT
	./peer parse 1 >"$$1"
	python3 -c 'import json,sys; got=json.load(open(sys.argv[1])); want={"op":"parse","messages":1,"accepted":1,"rejected":0,"new":0,"cancel":1,"checksum":11739705735636750922,"work":1}; assert all(got.get(k)==v for k,v in want.items()), (got,want)' "$$1"
