SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/ssh-openssh-sig-verify
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer crates corpus check measure
peer:
	@mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" crates
	build() {
	    RUSTFLAGS="-C target-cpu=x86-64-v3 --cfg curve25519_dalek_backend=\"$$1\"" \
	        cargo build --manifest-path "$(root)peer/Cargo.toml" --release --offline --locked --quiet \
	        --target-dir "$(cache)/$$1" --config 'source.crates-io.replace-with="local"' \
	        --config "source.local.local-registry=\"$(cache)/registry\""
	    cp "$(cache)/$$1/release/peer" "peer-$$1"
	}
	build simd
	build serial

crates:
	@mkdir -p registry
	cp -r "$(root)peer/crates/." registry/
	cd registry
	while read -r hash file; do
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2>/dev/null; then
	        curl -fsSL --retry 3 "https://static.crates.io/crates/$${file%-*}/$$file" -o "$$file"
	    fi
	done < "$(root)peer/fetched.sha256"
	sha256sum --quiet -c "$(root)peer/fetched.sha256"

corpus: peer
	@./peer-simd . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	@./peer-simd . check
	for part in keys signatures damaged; do mv peer.$$part simd.$$part; done
	./peer-serial . check
	./hirsel check
	for part in keys signatures damaged; do
	    cmp peer.$$part simd.$$part
	    cmp peer.$$part hirsel.$$part
	done
	sha256sum --quiet -c "$(root)answers.sha256"

CPU ?= 6
rows := key-line key-blob sig-parse verify-short verify-long-sha256 verify-long-sha512
events := instructions:u,cycles:u,branches:u,branch-misses:u
measure: check
	@export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do test -p $$fifo || mkfifo $$fifo; done
	for op in $(rows); do
	    engines=( hirsel peer-simd )
	    if [[ $$op == verify-* ]]; then engines+=( peer-serial ); fi
	    for pair in 0 1 2 3 4 5; do
	        for exe in "$${engines[@]}"; do
	            cmd=( ./hirsel )
	            if [[ $$exe != hirsel ]]; then cmd=( ./$$exe . ); fi
	            file=results/$$op-$$pair-$$exe
	            perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e $(events) -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            cmp results/hirsel.check "results/$$exe.check"
	        done
	    done
	done
