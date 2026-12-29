SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/toml-document-parse
rev := 2a9b0e63044640a395b332620f55a31b0468c055
flags := -O3 -DNDEBUG -march=x86-64-v3 -std=c++17

HIRSEL ?= hirsel

.PHONY: peer check inputs driver
.DEFAULT_GOAL := check
peer:
	@mkdir -p "$(cache)"
	@cd "$(cache)"; \
	if [[ ! -f tomlplusplus.tar.gz ]]; then \
	    curl -fsSL "https://codeload.github.com/marzer/tomlplusplus/tar.gz/$(rev)" -o tomlplusplus.tar.gz.tmp; \
	    mv tomlplusplus.tar.gz.tmp tomlplusplus.tar.gz; \
	fi; \
	sha256sum --quiet -c "$(root)tomlplusplus.sha256"; \
	(cd "$(root)" && sha256sum peer.cpp digest.hpp Makefile tomlplusplus.sha256) > inputs.sha256; \
	if ! cmp -s inputs.sha256 built.sha256 || ! sha256sum --status -c binary.sha256; then \
	    tar -xzf tomlplusplus.tar.gz "tomlplusplus-$(rev)/include"; \
	    c++ $(flags) -I"tomlplusplus-$(rev)/include" "$(root)peer.cpp" -lcrypto -o peer; \
	    sha256sum peer > binary.sha256; mv inputs.sha256 built.sha256; \
	fi
	@if [[ "$$PWD" != "$(cache)" && "$$PWD/" != "$(root)" ]]; then cp "$(cache)/peer" .; fi

corpus: $(root)corpus.cpp $(root)digest.hpp
	c++ -O2 -std=c++17 -Wall -Wextra -Werror $< -lcrypto -o $@

inputs: corpus
	./corpus "$(root)vectors.hex" > inputs.txt
	sha256sum config.pack invalid.pack valid.pack >> inputs.txt
	cmp inputs.txt "$(root)corpus.sha256"

ifeq ($(CURDIR)/,$(root))
check:
	@mkdir -p "$(HOME)/.cache/hirsel-scratch"; \
	scratch=$$(mktemp -d "$(HOME)/.cache/hirsel-scratch/toml-document-parse.XXXXXXXX"); \
	trap 'rm -rf -- "$${scratch:?}"' EXIT; \
	$(MAKE) -C "$$scratch" -f "$(root)Makefile" check
else
driver:
	mkdir -p driver
	cp "$(root)"hirsel/* driver/
	"$(HIRSEL)" lock driver --offline
	"$(HIRSEL)" build driver --release --frozen --target-cpu x86-64-v3 \
	    --grant Args --grant Clock --grant Stdout --dir "$$PWD" -o "$$PWD/hirsel"

check: peer inputs driver
	@for engine in peer hirsel; do \
	    { ./$$engine check valid.pack | sed 's/^/valid /'; \
	      ./$$engine reject invalid.pack | sed 's/^/invalid /'; \
	      ./$$engine check config.pack | sed 's/^/config /'; } > $$engine.txt; \
	    cmp $$engine.txt "$(root)answers.txt"; \
	done
endif
