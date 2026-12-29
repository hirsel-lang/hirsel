SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := a652ce6ed691242f459f468f0a8756cda3b90a82
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check measure
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
		while read -r hash file; do
			if [[ $$file == package/* ]]; then
				(cd "$(root)" && echo "$$hash  $$file" | sha256sum --quiet -c -)
				continue
			fi
			url=https://codeload.github.com/evanw/thumbhash/tar.gz/$(rev)
			if [[ ! -f $$file ]] || ! echo "$$hash  $$file" | sha256sum --status -c -; then
				curl -fsSL --retry 3 "$$url" -o "$$file"
				echo "$$hash  $$file" | sha256sum --quiet -c -
			fi
			rm -rf thumbhash-src
			mkdir -p thumbhash-src
			tar xzf "$$file" --strip-components=1 -C thumbhash-src
		done < "$(root)sources.sha256"
		rustc --edition 2021 --crate-name thumbhash --crate-type rlib $(opt) \
			thumbhash-src/rust/src/lib.rs -o libthumbhash.rlib
		sha256sum libthumbhash.rlib > libs.sha256
		mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum libs.done; sha256sum < "$(root)package/image_core.hpkg"; sha256sum < "$(root)hirsel/hirsel.hdata"; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc --edition 2021 $(opt) -L dependency=. --extern thumbhash=libthumbhash.rlib \
		"$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer . verify
	./hirsel verify
	./peer . compare

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tcache_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for spec in encode:opaque encode:alpha encode:lowres decode:opaque decode:alpha; do
		op=$${spec%%:*}
		tier=$${spec#*:}
		for pair in {0..5}; do
			for exe in hirsel peer; do
				if [[ $$exe == hirsel ]]; then cmd=( ./hirsel "$$op" "$$tier" ); else cmd=( ./peer . "$$op" "$$tier" ); fi
				file=results/$$op-$$tier-$$pair-$$exe
				mkfifo results/perf.ctl results/perf.ack
				taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
					--control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
					-o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u,cache-misses:u \
					-- taskset -c $(CPU) "$${cmd[@]}" results > "$$file.json"
				rm results/perf.ctl results/perf.ack
				values=()
				for event in instructions cycles branches branch-misses cache-misses; do
					grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
					grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\\.00," "$$file.csv"
					values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3==e {print $$1}' "$$file.csv")" )
				done
				units=$$(sed -n 's/.*"units":\([0-9]*\).*/\1/p' "$$file.json")
				ns=$$(sed -n 's/.*"kernel_ns":\([0-9]*\).*/\1/p' "$$file.json")
				digest=$$(sed -n 's/.*"digest":"\([0-9a-f]*\)".*/\1/p' "$$file.json")
				[[ $$units =~ ^[1-9][0-9]*$$ && $$ns =~ ^[1-9][0-9]*$$ && -n $$digest ]]
				grep -F -A2 "\"/op\": \"$$op-$$tier\"" "$(root)workload.json" > "$$file.expect"
				grep -Fq "\"/units\": $$units" "$$file.expect"
				grep -Fq "\"/digest\": \"$$digest\"" "$(root)workload.json"
				printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
					"$$op-$$tier" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
			done
			if [[ $$op == encode ]]; then
				cut -d, -f1-3 "results/$$op-$$tier-$$pair-hirsel.json" > results/hirsel.check
				cut -d, -f1-3 "results/$$op-$$tier-$$pair-peer.json" > results/peer.check
				cmp results/hirsel.check results/peer.check
			else
				cut -d, -f1-2 "results/$$op-$$tier-$$pair-hirsel.json" > results/hirsel.check
				cut -d, -f1-2 "results/$$op-$$tier-$$pair-peer.json" > results/peer.check
				cmp results/hirsel.check results/peer.check
			fi
		done
	done
