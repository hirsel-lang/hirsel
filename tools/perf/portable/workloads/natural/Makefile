SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
export HIRSEL_CACHE_DIR ?= $(HOME)/.cache/hirsel
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
HIRSEL ?= hirsel
STORE ?=
store_flag := $(if $(and $(STORE),$(wildcard $(STORE))),--package-store "$(STORE)")
rust_flags := --edition 2021 -C opt-level=3 -C codegen-units=1 -C lto=fat \
	-C panic=abort -C target-cpu=x86-64-v3 '--check-cfg=cfg(fxhash)'

.PHONY: hirsel rust rust-fx check

hirsel: $(root)hirsel/hirsel.hdata $(root)hirsel/main.hirsel
	rm -rf driver
	mkdir -p driver
	cp -R "$(root)hirsel/." driver/
	"$(HIRSEL)" lock driver --offline $(store_flag)
	"$(HIRSEL)" build driver --frozen $(store_flag) \
	  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout -o "$@"

rust: $(root)peer.rs
	rustc $(rust_flags) "$<" -o "$@"

rust-fx: $(root)peer.rs
	rustc $(rust_flags) --cfg fxhash "$<" -o "$@"

check: hirsel rust rust-fx
	for mode in weblog exprs index; do
		./hirsel "$$mode" | sed -E 's/,"kernel_ns":[0-9]+}$$/}/' > "hirsel.$$mode.out"
		./rust "$$mode" | sed -E 's/,"kernel_ns":[0-9]+}$$/}/' > "rust.$$mode.out"
		./rust-fx "$$mode" | sed -E 's/,"kernel_ns":[0-9]+}$$/}/' > "rust-fx.$$mode.out"
		cmp "hirsel.$$mode.out" "rust.$$mode.out"
		cmp "hirsel.$$mode.out" "rust-fx.$$mode.out"
	done
	rm -f *.out
