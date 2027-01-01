SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
headers := https://raw.githubusercontent.com/martinus/unordered_dense/4913e0276e113cd98673f854bc286d53277d4fb2/include/ankerl
flags := -std=c++20 -O3 -DNDEBUG -march=x86-64-v3 -I.

.PHONY: all check
all: peer

# answers.txt pins the complete reference log, input name and distinct pair count.
check: peer hirsel
	set -eu; while read -r digest file hint; do \
		./peer generate "$${file%-*}" "$${file#*-}" > "$$file"; \
	done < $(root)answers.txt
	sha256sum --quiet -c $(root)corpus.sha256
	set -euo pipefail; while read -r digest file hint; do \
		for engine in './peer ref' './peer log' './hirsel direct log' './hirsel library log' './hirsel hashed log'; do \
			got=$$($$engine "$$file" "$$hint" | sha256sum); \
			[[ $${got%% *} == "$$digest" ]] || \
			{ echo "$$engine $$file produced $${got%% *}, expected $$digest" >&2; exit 1; }; \
		done; echo "$$file ok"; \
	done < $(root)answers.txt

peer peer-count: $(root)peer.cpp $(root)sources.sha256 unordered_dense.h stl.h
	sha256sum --quiet -c $(root)sources.sha256
	$(CXX) $(flags) $(if $(filter peer-count,$@),-DCOUNT_ALLOCATIONS) $< -o $@

unordered_dense.h stl.h:
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(headers)/$@
