# The runner builds in a fresh setup directory. Keep both binaries there, even
# when the source files in the portable bundle are read-only.
SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))

.PHONY: peer check
peer: $(root)peer.cpp
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra "$<" -o "$@"

check: peer
	mkdir -p driver
	cp -R "$(root)hirsel/." driver/
	"$(HIRSEL)" lock driver --offline --package-store "$(STORE)"
	"$(HIRSEL)" build driver --release --frozen --package-store "$(STORE)" \
	  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout -o hirsel
	for fixture in $(cases); do
		op=$${fixture%.*}
		n=$${fixture##*.}
		for engine in hirsel peer; do
			./"$$engine" "$$op" "$$n" | sed -E 's/,"kernel_ns":[0-9]+}$$/}/' | \
			  cmp "$(root)expected.$$fixture.json" -
		done
	done
