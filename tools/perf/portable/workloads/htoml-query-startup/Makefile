SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/htoml-query-startup
export PATH := $(HOME)/.cargo/bin:$(PATH)
export LC_ALL := C
export HIRSEL_RESIDENT_MAX := 0
export RUSTFLAGS := -C target-cpu=x86-64-v3
export CARGO_PROFILE_RELEASE_LTO := fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS := 1
target := x86_64-unknown-linux-gnu
rev := ab68333d17afab9319d0516b311a71bde828f900
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
VENDOR ?= $(firstword $(wildcard $(root)../../../vendor $(root)../../../../../core/vendor))
hflags := --frozen --package-store "$(VENDOR)" --target-cpu x86-64-v3
build := cargo build --release --target $(target) -j 8

.PHONY: check subject peer fixtures measure
check: subject fixtures
	./driver oracle | cmp - "$(root)answers.sha256"

subject:
	cd "$(root)" && "$(HIRSEL)" build hirsel/tools/htoml $(hflags) -o "$(CURDIR)/htoml"
	cd "$(root)" && "$(HIRSEL)" build hirsel/bench $(hflags) -o "$(CURDIR)/bench"

peer: $(root)peer.rs $(root)Makefile $(root)sources.sha256
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    mkdir -p "$(cache)"; \
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; \
	    cp "$(cache)/taplo" "$(cache)/peer" .; \
	    exit 0; \
	fi; \
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; sha256sum < "$(root)peer.rs"; rustc -Vv; } > peer.key; \
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi; \
	if ! sha256sum --status -c "$(root)sources.sha256" >/dev/null 2>&1; then \
	    curl -fsSL --retry 3 --retry-all-errors \
	        "https://codeload.github.com/tamasfe/taplo/tar.gz/$(rev)" -o taplo.tar.gz; \
	    sha256sum --quiet -c "$(root)sources.sha256"; \
	fi; \
	rm -rf taplo-src && mkdir -p taplo-src; \
	tar -xzf taplo.tar.gz -C taplo-src --strip-components=1; \
	mkdir -p taplo-src/crates/taplo-cli/src/bin; \
	cp "$(root)peer.rs" taplo-src/crates/taplo-cli/src/bin/peer.rs; \
	(cd taplo-src && $(build) -p taplo-cli --bin taplo --bin peer); \
	cp taplo-src/target/$(target)/release/{taplo,peer} .; \
	sha256sum taplo peer > peer.sha256; \
	mv peer.key peer.done

driver: $(root)driver.rs $(root)corpus.rs $(root)oracle.rs
	rustc --edition=2024 -O -C target-cpu=x86-64-v3 $< -o $@

fixtures: peer driver
	@if ! sha256sum --status -c "$(root)corpus.sha256" >/dev/null 2>&1; then \
	    ./driver generate; \
	fi
	sha256sum --quiet -c "$(root)corpus.sha256"

stat := perf stat -D -1 --no-big-num -x ';' -e cycles:u,instructions:u,branch-misses:u
count = $(stat) --control=fifo:$(1).ctl,$(1).ack -o $(1).counts --
window = --perf-fifo $(1).ctl $(1).ack

measure: check
	@[[ "$(CPU)" =~ ^[0-9]+$$ ]] && taskset -c "$(CPU)" true
	@rm -rf samples && mkdir -p samples
	@printf 'row\tpair\torder\tengine\tunits\tinstructions\tcycles\tbranch_misses\tkernel_ns\tcore_running_pct\tatom\n' > samples/measurements.tsv
	@for row in cold-check cold-get warm-check warm-get warm-fmt; do \
	    for pair in 1 2 3 4 5 6; do \
	        ord=$$(( (pair + 1) % 2 )); \
	        base=samples/$$row-$$pair; a=$$base-hirsel; b=$$base-taplo; \
	        if [[ $$row == cold-* ]]; then \
	            mkfifo "$$a".{ctl,ack} "$$b".{ctl,ack}; \
	            taskset -c "$(CPU)" $(call count,$$a) $(call count,$$b) \
	                ./driver pair "$$row" "$$ord" $(call window,$$a) $(call window,$$b) \
	                > "$$base.jsonl" 2> "$$base.log"; \
	            rm -f "$$a".{ctl,ack} "$$b".{ctl,ack}; \
	        else \
	            if (( ord == 0 )); then arms=(hirsel taplo); else arms=(taplo hirsel); fi; \
	            for arm in "$${arms[@]}"; do \
	                s=$$base-$$arm; \
	                mkfifo "$$s".{ctl,ack}; \
	                taskset -c "$(CPU)" $(call count,$$s) \
	                    ./driver bench . "$$arm" "$$row" $(call window,$$s) \
	                    >> "$$base.jsonl" 2>> "$$base.log"; \
	                rm -f "$$s".{ctl,ack}; \
	            done; \
	        fi; \
	        if (( ord == 0 )); then arms=(hirsel taplo); else arms=(taplo hirsel); fi; \
	        for i in 0 1; do \
	            arm=$${arms[$$i]}; \
	            line=$$(grep "\"engine\":\"$$arm\"" "$$base.jsonl"); \
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' <<< "$$line"); \
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+),.*/\1/' <<< "$$line"); \
	            awk -F';' -v OFS='\t' -v row="$$row" -v pair="$$pair" -v ord="$$i" \
	                -v arm="$$arm" -v units="$$units" -v ns="$$ns" \
	                '$$3 ~ /^cpu_core\// && $$5 == "100.00" && $$1+0 > 0 {core[$$3]=$$1} \
	                $$3 ~ /^cpu_atom\// && $$1 == "<not counted>" {atom[$$3]=$$1} \
	                END { \
	                    ci="cpu_core/instructions/u"; cc="cpu_core/cycles/u"; cb="cpu_core/branch-misses/u"; \
	                    ai="cpu_atom/instructions/u"; ac="cpu_atom/cycles/u"; ab="cpu_atom/branch-misses/u"; \
	                    if (!core[ci] || !core[cc] || !core[cb] || !atom[ai] || !atom[ac] || !atom[ab]) exit 1; \
	                    print row, pair, ord, arm, units, core[ci], core[cc], core[cb], ns, "100.00", "<not counted>"; \
	                }' "$$base-$$arm.counts" >> samples/measurements.tsv; \
	        done; \
	    done; \
	done
