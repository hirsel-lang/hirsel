SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 5178060ce73d91938f8582d0360e3be031380440
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer corpus check measure
peer:
	@( cd "$(root)" && { sha256sum peer.rs Makefile rust-peer/Cargo.toml rust-peer/Cargo.lock; rustc -Vv; } ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256 2>/dev/null; then exit 0; fi
	if [[ ! -d aho-corasick-src ]]; then
		if [[ ! -f aho-corasick.tar.gz ]] || ! sha256sum --status -c "$(root)sources.sha256" 2>/dev/null; then
			curl -fsSL --retry 3 https://codeload.github.com/BurntSushi/aho-corasick/tar.gz/$(rev) -o aho-corasick.tar.gz
			sha256sum --quiet -c "$(root)sources.sha256"
		fi
		rm -rf aho-corasick-$(rev)
		tar xzf aho-corasick.tar.gz
		mv aho-corasick-$(rev) aho-corasick-src
	fi
	rm -rf build-peer
	mkdir -p build-peer
	cp "$(root)rust-peer/Cargo.toml" "$(root)rust-peer/Cargo.lock" build-peer/
	cp "$(root)peer.rs" build-peer/main.rs
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --manifest-path build-peer/Cargo.toml --release --locked --target-dir target
	cp target/release/formats-scan-peer peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	if [[ -f "$(root)corpus.sha256" ]] && sha256sum --status -c "$(root)corpus.sha256" 2>/dev/null; then exit 0; fi
	./peer generate .
	if [[ -f "$(root)corpus.sha256" ]]; then sha256sum --quiet -c "$(root)corpus.sha256"; fi

check: corpus hirsel
	./peer verify . > peer.verdicts
	./hirsel verify > hirsel.verdicts
	cmp peer.verdicts hirsel.verdicts
	if [[ -f "$(root)answers.sha256" ]]; then cp peer.verdicts answers.txt && sha256sum --quiet -c "$(root)answers.sha256"; fi

measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in compile first first_where all; do
		for pair in {0..5}; do
			if (( pair % 2 == 0 )); then order=( hirsel aho-corasick ); else order=( aho-corasick hirsel ); fi
			for exe in "$${order[@]}"; do
				cmd=( ./hirsel )
				if [[ $$exe == aho-corasick ]]; then cmd=( ./peer ); fi
				file=results/$$op-$$pair-$$exe
				if [[ $$exe == aho-corasick ]]; then argv=( "$$op" . results ); else argv=( "$$op" results ); fi
				taskset -c "$$(cat /sys/devices/cpu_core/cpus)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u -- taskset -c $(CPU) "$${cmd[@]}" "$${argv[@]}" > "$$file.json"
				values=()
				for event in $$events; do
					grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
					grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\\.00," "$$file.csv"
					values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
				done
				IFS=':,}' read -r _ name _ units _ digest _ ns _ < "$$file.json"
				digest=$${digest//\"/}
				printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
			done
		done
	done
