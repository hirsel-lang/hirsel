SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
rustc_flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: corpus check measure
peer: $(root)peer.rs $(root)Makefile $(root)sources/SHA256SUMS \
      $(root)sources/bs58-0.5.1.tar.gz $(root)sources/five8-1.0.0.crate $(root)sources/five8_core-1.0.0.crate
	@(cd "$(root)sources" && sha256sum --quiet -c SHA256SUMS)
	rm -rf build
	mkdir -p build
	tar -xzf "$(root)sources/bs58-0.5.1.tar.gz" -C build
	tar -xzf "$(root)sources/five8_core-1.0.0.crate" -C build
	tar -xzf "$(root)sources/five8-1.0.0.crate" -C build
	rustc $(rustc_flags) --crate-type rlib --crate-name bs58 \
	    --cfg 'feature="std"' --cfg 'feature="alloc"' \
	    build/bs58-0.5.1/src/lib.rs -o build/libbs58.rlib
	rustc $(rustc_flags) --crate-type rlib --crate-name five8_core \
	    build/five8_core-1.0.0/src/lib.rs -o build/libfive8_core.rlib
	rustc $(rustc_flags) --crate-type rlib --crate-name five8 \
	    --extern five8_core=build/libfive8_core.rlib \
	    build/five8-1.0.0/src/lib.rs -o build/libfive8.rlib
	rustc $(rustc_flags) \
	    --extern bs58=build/libbs58.rlib \
	    --extern five8=build/libfive8.rlib \
	    -L dependency=build \
	    "$(root)peer.rs" -o $@

corpus: peer
	@./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	@./peer . check
	./hirsel check
	cmp peer.answers hirsel.answers
	diff -u <(cut -f1,2 "$(root)verdicts.tsv") peer.verdicts
	diff -u <(cut -f1,3 "$(root)verdicts.tsv") hirsel.verdicts
	sha256sum --quiet -c "$(root)answers.sha256"

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	for f in results/perf.ctl results/perf.ack; do test -p "$$f" || mkfifo "$$f"; done
	printf 'op\tpair\torder\tengine\tns\tinstructions\tcycles\tbranch_misses\n' > results/samples.tsv
	run_one() {
	    local op=$$1 pair=$$2 idx=$$3 eng=$$4
	    local cmd=(./hirsel "$$op" results)
	    if [[ $$eng != hirsel ]]; then cmd=(./peer . "$$eng" "$$op" results); fi
	    local file="results/$${op}-$${pair}-$${eng}"
	    taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	        --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	        -o "$$file.csv" -e instructions:u,cycles:u,branch-misses:u -- taskset -c "$(CPU)" \
	        "$${cmd[@]}" > "$$file.json"
	    cut -d, -f1-3 "$$file.json" > "results/$$eng.check"
	    local ns counts=()
	    ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	    for event in instructions cycles branch-misses; do
	        grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	        grep -Eq "^[0-9]+,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	        counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	    done
	    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$$op" "$$pair" "$$idx" "$$eng" "$$ns" "$${counts[@]}" >> results/samples.tsv
	}
	for op in encode-20 decode-20 encode-large decode-large refuse; do
	    for pair in 1 2 3 4 5 6; do
	        engines=(hirsel bs58)
	        if (( pair % 2 == 0 )); then engines=(bs58 hirsel); fi
	        for i in 0 1; do
	            run_one "$$op" "$$pair" "$$i" "$${engines[$$i]}"
	        done
	        cmp results/hirsel.check results/bs58.check
	    done
	done
	for op in encode-32 decode-32 encode-64 decode-64; do
	    for pair in 1 2 3 4 5 6; do
	        case $$(( pair % 3 )) in
	            1) engines=(hirsel bs58 five8) ;;
	            2) engines=(bs58 five8 hirsel) ;;
	            0) engines=(five8 hirsel bs58) ;;
	        esac
	        for i in 0 1 2; do
	            run_one "$$op" "$$pair" "$$i" "$${engines[$$i]}"
	        done
	        cmp results/hirsel.check results/bs58.check
	        cmp results/hirsel.check results/five8.check
	    done
	done
	for op in encode-32-onto decode-32-onto encode-64-onto; do
	    for pair in 1 2 3 4 5 6; do
	        case $$(( pair % 3 )) in
	            1) engines=(hirsel bs58-onto five8) ;;
	            2) engines=(bs58-onto five8 hirsel) ;;
	            0) engines=(five8 hirsel bs58-onto) ;;
	        esac
	        for i in 0 1 2; do
	            run_one "$$op" "$$pair" "$$i" "$${engines[$$i]}"
	        done
	        cmp results/hirsel.check results/bs58-onto.check
	        cmp results/hirsel.check results/five8.check
	    done
	done
