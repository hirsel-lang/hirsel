SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 168eb39ed1e20b7d5c45c2e1ee4570015d6e11ca
cache := $(HOME)/.cache/hirsel-bench-peers/uuid-rfc9562-codec
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer check measure
peer:
	@set -euo pipefail; \
	if [[ -f $(cache)/peer && -f $(cache)/libuuid.rlib ]] && cmp -s $(root)peer.rs $(cache)/peer.rs && cmp -s $(root)Makefile $(cache)/Makefile && sha256sum --status -c $(cache)/binaries.sha256; then \
		cp $(cache)/peer $(cache)/libuuid.rlib .; \
	else \
		mkdir -p uuid-src; \
		if [[ ! -f uuid.tar.gz ]] || ! sha256sum --status -c $(root)sources.sha256; then curl -fsSL --retry 3 https://codeload.github.com/uuid-rs/uuid/tar.gz/$(rev) -o uuid.tar.gz; fi; \
		sha256sum --quiet -c $(root)sources.sha256; tar xzf uuid.tar.gz --strip-components=1 -C uuid-src; \
		rustc --edition 2021 $(flags) --crate-name uuid --crate-type rlib uuid-src/src/lib.rs -o libuuid.rlib; \
		rustc --edition 2021 $(flags) -L dependency=. --extern uuid=libuuid.rlib $(root)peer.rs -o peer; \
		mkdir -p $(cache); cp peer libuuid.rlib $(root)peer.rs $(root)Makefile $(cache)/; sha256sum $(cache)/peer $(cache)/libuuid.rlib > $(cache)/binaries.sha256; \
	fi

check: peer hirsel
	./peer . generate
	sha256sum --quiet -c $(root)corpus.sha256
	./peer . verify
	./hirsel verify
	cmp peer.bin hirsel.bin

measure: check
	@export LC_ALL=C; test -n "$(CPU)"; mkdir -p results; trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tcache_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for row in parse-hyphenated parse-simple-urn format-hyphenated format-simple-urn; do \
		for pair in {0..5}; do \
			for exe in hirsel peer; do \
				if [[ $$exe == hirsel ]]; then cmd=( ./hirsel $$row results/perf.ctl results/perf.ack ); else cmd=( ./peer . $$row results/perf.ctl results/perf.ack ); fi; \
				file=results/$$row-$$pair-$$exe; mkfifo results/perf.ctl results/perf.ack; \
				taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o $$file.csv -e instructions:u,cycles:u,branches:u,branch-misses:u,cache-misses:u -- taskset -c $(CPU) "$${cmd[@]}" > $$file.json; rm results/perf.ctl results/perf.ack; \
				values=(); for event in instructions cycles branches branch-misses cache-misses; do grep -q "^<not counted>,,cpu_atom/$$event/u," $$file.csv; grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\\.00," $$file.csv; values+=("$$(awk -F, -v e="cpu_core/$$event/u" '$$3==e {print $$1}' $$file.csv)"); done; \
				units=$$(sed -n 's/.*"units":\([0-9]*\).*/\1/p' $$file.json); ns=$$(sed -n 's/.*"kernel_ns":\([0-9]*\).*/\1/p' $$file.json); digest=$$(sed -n 's/.*"digest":"\([0-9a-f]*\)".*/\1/p' $$file.json); \
				[[ $$units =~ ^[1-9][0-9]*$$ && $$ns =~ ^[1-9][0-9]*$$ && -n $$digest ]]; printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' $$row $$pair $$exe $$units $${values[@]} $$ns $$digest >> results/measurements.tsv; \
			done; cut -d, -f1-2 results/$$row-$$pair-hirsel.json > results/h.check; cut -d, -f1-2 results/$$row-$$pair-peer.json > results/p.check; cmp results/h.check results/p.check; \
		done; \
	done
