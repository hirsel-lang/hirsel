SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std_hex_simd_codec
rev := 4faf3e65811acb25cacba75a70a9400e2c936d03
opt := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

rows := encode-lower-32 encode-upper-32 decode-fixed32 \
        encode-lower-odd encode-upper-odd decode-odd \
        encode-lower-bulk encode-upper-bulk decode-bulk

.PHONY: peer corpus check measure
peer: $(root)peer.rs $(root)Makefile $(root)sources.sha256
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; sha256sum < "$(root)peer.rs"; rustc -Vv; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	tarball="faster-hex-$(rev).tar.gz"
	if ! sha256sum --status -c "$(root)sources.sha256" >/dev/null 2>&1; then
	    curl -fsSL --retry 3 --retry-all-errors \
	        "https://codeload.github.com/nervosnetwork/faster-hex/tar.gz/$(rev)" -o "$$tarball"
	    sha256sum --quiet -c "$(root)sources.sha256"
	fi
	rm -rf build && mkdir -p build
	tar -xzf "$$tarball" -C build
	rustc --edition 2018 $(opt) -C embed-bitcode=yes --cap-lints allow --crate-type rlib \
	    --crate-name faster_hex --cfg 'feature="std"' --cfg 'feature="alloc"' \
	    "build/faster-hex-$(rev)/src/lib.rs" -o build/libfaster_hex.rlib
	rustc --edition 2021 $(opt) -C lto=fat -L dependency=build \
	    --extern faster_hex=build/libfaster_hex.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	@if ! sha256sum --status -c "$(root)corpus.sha256" >/dev/null 2>&1; then
	    ./peer . generate
	fi
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus hirsel
	@./peer . check
	sha256sum --quiet -c "$(root)answers.sha256"
	./hirsel check
	for f in fixed32.lower fixed32.upper fixed32.dec odd.lower odd.upper odd.dec bulk.lower bulk.upper bulk.dec invalid.status; do
	    cmp "peer.$$f" "hirsel.$$f"
	done

# Paired ABAB P-core measurement. Set CPU=<pcore>.
measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\torder\tengine\tunits\tinstructions\tcycles\tkernel_ns\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 1 2 3 4 5 6; do
	        if (( pair % 2 == 1 )); then
	            engines=(hirsel faster-hex)
	        else
	            engines=(faster-hex hirsel)
	        fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}
	            cmd=(./hirsel)
	            if [[ $$exe == faster-hex ]]; then cmd=(./peer .); fi
	            file=results/$$op-$$pair-$$exe
	            rm -f results/perf.ctl results/perf.ack
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$(CPU)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u -- taskset -c "$(CPU)" \
	                "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm -f results/perf.ctl results/perf.ack
	            cut -d, -f1-4 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then
	                cmp results/hirsel.check results/faster-hex.check
	            fi
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' "$$file.json")
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=()
	            for event in instructions cycles; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$i" "$$exe" "$$units" "$${counts[0]}" "$${counts[1]}" "$$ns" >> results/measurements.tsv
	        done
	    done
	done
