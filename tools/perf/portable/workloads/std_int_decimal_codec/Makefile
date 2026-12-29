SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std_int_decimal_codec
rev := c37664bb94219505c0007d590454337f72411f70
opt := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)
rows := parse-u64-uniform parse-u64-zipf parse-i64-uniform parse-i64-zipf scan-u64-stream scan-i64-stream format-u64 format-i64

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
	if ! sha256sum --status -c "$(root)sources.sha256" >/dev/null 2>&1; then
	    curl -fsSL --retry 3 --retry-all-errors "https://codeload.github.com/Alexhuszagh/rust-lexical/tar.gz/$(rev)" -o lexical.tar.gz
	    sha256sum --quiet -c "$(root)sources.sha256"
	fi
	rm -rf "rust-lexical-$(rev)" build && mkdir -p build
	tar -xzf lexical.tar.gz
	common="--edition 2021 $(opt) -C embed-bitcode=yes --cap-lints allow --crate-type rlib"
	rustc $$common --crate-name lexical_util \
	    --cfg 'feature="parse-integers"' --cfg 'feature="write-integers"' \
	    "rust-lexical-$(rev)/lexical-util/src/lib.rs" -o build/liblexical_util.rlib
	rustc $$common --crate-name lexical_parse_integer \
	    --extern lexical_util=build/liblexical_util.rlib \
	    "rust-lexical-$(rev)/lexical-parse-integer/src/lib.rs" -o build/liblexical_parse_integer.rlib
	rustc $$common --crate-name lexical_write_integer \
	    --extern lexical_util=build/liblexical_util.rlib \
	    "rust-lexical-$(rev)/lexical-write-integer/src/lib.rs" -o build/liblexical_write_integer.rlib
	rustc $$common --crate-name lexical_core \
	    --cfg 'feature="parse-integers"' --cfg 'feature="write-integers"' \
	    --extern lexical_util=build/liblexical_util.rlib \
	    --extern lexical_parse_integer=build/liblexical_parse_integer.rlib \
	    --extern lexical_write_integer=build/liblexical_write_integer.rlib \
	    "rust-lexical-$(rev)/lexical-core/src/lib.rs" -o build/liblexical_core.rlib
	rustc --edition 2021 $(opt) -C lto=fat -L dependency=build \
	    --extern lexical_core=build/liblexical_core.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256" 2>/dev/null || \
	    sha256sum values.u64 values.i64 u64.pack i64.pack u64.stream i64.stream negative.pack > "$(root)corpus.sha256"
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus hirsel
	./peer . check
	./hirsel check
	for f in parse.u64 parse.i64 scan.u64 scan.i64 format.u64 format.i64 invalid.status; do cmp "peer.$$f" "hirsel.$$f"; done
	sha256sum peer.* > answers.sha256
	sha256sum --quiet -c answers.sha256

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	printf 'row\tpair\torder\tengine\tunits\tinstructions\tcycles\tkernel_ns\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 1 2 3 4 5 6; do
	        if (( pair % 2 == 1 )); then engines=(hirsel lexical); else engines=(lexical hirsel); fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}; file=results/$$op-$$pair-$$exe
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack
	            cmd=(./hirsel); if [[ $$exe == lexical ]]; then cmd=(./peer .); fi
	            taskset -c "$(CPU)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o "$$file.csv" -e instructions:u,cycles:u -- taskset -c "$(CPU)" "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm -f results/perf.ctl results/perf.ack
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then cmp results/hirsel.check results/lexical.check; fi
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' "$$file.json"); ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=(); for event in instructions cycles; do grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"; grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"; counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)"); done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' "$$op" "$$pair" "$$i" "$$exe" "$$units" "$${counts[0]}" "$${counts[1]}" "$$ns" >> results/measurements.tsv
	        done
	    done
	done
