SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/h264_nal_rbsp_parse
inputs := Cargo.toml Cargo.lock peer.rs corpus.rs
crate := h264-reader-0.10.0
rev := b2c5715d20ea40d47756129c86bbaf2ed0d39e90
rows := sps:16 pps:32 slice:128 rtp:256 refuse:32

.PHONY: peer build check measure
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	cp -p $(addprefix $(root),$(inputs)) .
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	( cd "$$(dirname "$$(ls "$$HOME"/.cargo/registry/cache/index.*/$(crate).crate | head -n 1)")"
	  sha256sum --quiet -c "$(root)crates.sha256"
	  tar xOf $(crate).crate $(crate)/.cargo_vcs_info.json | grep -q $(rev) )
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer

# Each parser is compared with the fields the generator wrote the units from.
check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer check
	./hirsel check

# Interleaved ABAB on one pinned physical P-core. Pair 0 warms up. A `before`
# binary, when there is one, is a driver built with an earlier library.
measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	engines=( hirsel peer )
	if [[ -x before ]]; then engines+=( before ); fi
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for item in $(rows); do
	    op=$${item%:*} passes=$${item#*:}
	    for pair in {0..5}; do
	        order=( "$${engines[@]}" )
	        if (( pair % 2 )); then
	            order=()
	            for exe in "$${engines[@]}"; do order=( "$$exe" "$${order[@]}" ); done
	        fi
	        for exe in "$${order[@]}"; do
	            cmd=( "./$$exe" )
	            if [[ $$exe == peer ]]; then cmd+=( . ); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c $(CPU) perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" "$$passes" results > "$$file.json"
	            values=()
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
	            done
	            IFS=':,}' read -r _ name _ units _ _ _ digest _ ns _ < "$$file.json"
	            [[ $$name == "\"$$op\"" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -Eq "\"/units\": $$units,$$" "$(root)workload.json"
	            grep -Eq "\"/digest\": $$digest$$" "$(root)workload.json"
	            name=$$exe
	            if [[ $$exe == peer ]]; then name=h264-reader; fi
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$name" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	    done
	done
