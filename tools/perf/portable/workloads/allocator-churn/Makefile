root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
OUT ?= $(HOME)/.cache/hirsel-scratch/allocator-churn
MIMALLOC ?= /tmp/ref-mimalloc
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
CAPS := 256 4096 65536

.PHONY: all traces
all: $(OUT)/model $(OUT)/peer $(OUT)/churn traces

$(OUT):
	mkdir -p $@

$(OUT)/model: $(root)model.c | $(OUT)
	cc -O3 -march=x86-64-v3 $< -o $@

$(OUT)/peer: $(root)peer.c | $(OUT)
	test "$$(git -C $(MIMALLOC) rev-parse HEAD)" = dfa50c37d951128b1e77167dd9291081aa88eea4
	cc -O3 -DNDEBUG -march=x86-64-v3 -DMI_OPTIMIZE=3 -DMI_BUILD_TESTS=OFF -I$(MIMALLOC)/include $< $(MIMALLOC)/src/static.c -o $@ -lpthread

$(OUT)/churn: $(wildcard $(root)hirsel/*) | $(OUT)
	rm -rf $(OUT)/source
	cp -r $(root)hirsel $(OUT)/source
	cd $(OUT) && $(HIRSEL) build source --release --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout --grant Stderr --dir . -o churn

traces: $(OUT)/model
	cd $(OUT) && for cap in $(CAPS); do ./model trace $$cap trace-$$cap; done
	cd $(OUT) && sha256sum -c $(root)trace.sha256
