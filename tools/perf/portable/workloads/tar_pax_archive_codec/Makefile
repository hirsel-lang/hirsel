SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
flags := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
lib := rustc $(flags) --crate-type rlib -C embed-bitcode=yes -L dependency=.

.PHONY: corpus check measure
peer: $(root)peer.rs $(root)Makefile $(root)crates/SHA256SUMS $(wildcard $(root)crates/*.crate)
	@(cd "$(root)crates" && sha256sum --quiet -c SHA256SUMS)
	mkdir -p build
	cd build
	for crate in "$(root)"crates/*.crate; do tar -xf "$$crate"; done
	$(lib) --edition 2018 --crate-name cfg_if cfg-if-1.0.5/src/lib.rs
	$(lib) --edition 2021 --crate-name libc --cfg 'feature="std"' libc-0.2.192/src/lib.rs
	$(lib) --edition 2018 --crate-name filetime filetime-0.2.30/src/lib.rs --extern cfg_if=libcfg_if.rlib --extern libc=liblibc.rlib
	$(lib) --edition 2021 --crate-name tar tar-0.4.47/src/lib.rs --extern filetime=libfiletime.rlib --extern libc=liblibc.rlib
	rustc --edition 2021 $(flags) -C lto=fat -L dependency=. --extern tar=libtar.rlib "$(root)peer.rs" -o ../$@

corpus: peer
	@./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	@./peer . check
	./hirsel check
	./peer . read-back
	cmp peer.manifest hirsel.manifest
	cmp peer.manifest cross.manifest
	cmp peer.manifest written.manifest
	diff -u <(cut -f1,2 "$(root)verdicts.tsv") peer.verdicts
	diff -u <(cut -f1,3 "$(root)verdicts.tsv") hirsel.verdicts
	sha256sum --quiet -c "$(root)answers.sha256"

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	for f in results/perf.ctl results/perf.ack; do test -p "$$f" || mkfifo "$$f"; done
	printf 'op\tpair\torder\tengine\tns\tinstructions\tcycles\n' > results/samples.tsv
	for op in stream metadata pax write; do
	    for pair in 1 2 3 4 5 6; do
	        engines=(hirsel peer)
	        if (( pair % 2 == 0 )); then engines=(peer hirsel); fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}
	            cmd=(./hirsel)
	            if [[ $$exe == peer ]]; then cmd=(./peer .); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u -- taskset -c "$(CPU)" \
	                "$${cmd[@]}" "$$op" results > "$$file.json"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then cmp results/hirsel.check results/peer.check; fi
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=()
	            for event in instructions cycles; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$$op" "$$pair" "$$i" "$$exe" "$$ns" "$${counts[@]}" >> results/samples.tsv
	        done
	    done
	done
