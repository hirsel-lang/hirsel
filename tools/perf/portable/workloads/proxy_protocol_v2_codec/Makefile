SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 9f87faf031b168d69c272fc5c0ab97d37a152654
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer corpus check measure
peer:
	@( cd "$(root)" && { sha256sum peer.rs Makefile rust-peer/Cargo.toml rust-peer/Cargo.lock; rustc -Vv; } ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256 2>/dev/null; then exit 0; fi
	if [[ ! -d ppp-src ]]; then
		if [[ ! -f ppp.tar.gz ]] || ! sha256sum --status -c "$(root)sources.sha256" 2>/dev/null; then
			curl -fsSL --retry 3 https://codeload.github.com/misalcedo/ppp/tar.gz/$(rev) -o ppp.tar.gz
			sha256sum --quiet -c "$(root)sources.sha256"
		fi
		rm -rf ppp-$(rev)
		tar xzf ppp.tar.gz
		mv ppp-$(rev) ppp-src
	fi
	rm -rf rust-peer
	mkdir -p rust-peer
	cp "$(root)rust-peer/Cargo.toml" "$(root)rust-peer/Cargo.lock" rust-peer/
	cp "$(root)peer.rs" rust-peer/main.rs
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --manifest-path rust-peer/Cargo.toml --release --locked --target-dir target
	cp target/release/proxy-peer peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	./peer generate .

check: corpus hirsel
	./peer verify . > peer.verdicts
	./hirsel verify > hirsel.verdicts
	cmp peer.verdicts hirsel.verdicts

measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in v2-parse-min v2-parse-heavy v2-encode v1-parse v1-encode; do
		for pair in {0..5}; do
			if (( pair % 2 == 0 )); then order=( hirsel ppp ); else order=( ppp hirsel ); fi
			for exe in "$${order[@]}"; do
				cmd=( ./hirsel )
				if [[ $$exe == ppp ]]; then cmd=( ./peer ); fi
				file=results/$$op-$$pair-$$exe
				if [[ $$exe == ppp ]]; then argv=( "$$op" . results ); else argv=( "$$op" results ); fi
				taskset -c "$$(cat /sys/devices/cpu_core/cpus)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u -- taskset -c $(CPU) "$${cmd[@]}" "$${argv[@]}" > "$$file.json"
				values=()
				for event in $$events; do
					grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
					grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\\.00," "$$file.csv"
					values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
				done
				IFS=':,}' read -r _ name _ units _ digest _ ns _ < "$$file.json"
				printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
			done
	done
	done
