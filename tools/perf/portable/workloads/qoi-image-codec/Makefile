SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := ffb2d2cb74a1de60819b21b939f7209aa53e91c1
cflags := -std=c11 -O3 -march=x86-64-v3 -flto

.PHONY: peer check measure
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; clang --version | head -n 1; } > libs.key
	if ! cmp -s libs.key libs.done || [[ ! -f qoi-src/qoi.h ]]; then
		while read -r hash file; do
			if [[ $$file == package/* ]]; then
				(cd "$(root)" && echo "$$hash  $$file" | sha256sum --quiet -c -)
				continue
			fi
			url=https://codeload.github.com/phoboslab/qoi/tar.gz/$(rev)
			if [[ ! -f $$file ]] || ! echo "$$hash  $$file" | sha256sum --status -c -; then
				curl -fsSL --retry 3 "$$url" -o "$$file"
				echo "$$hash  $$file" | sha256sum --quiet -c -
			fi
			rm -rf qoi-src
			mkdir -p qoi-src
			tar xzf "$$file" --strip-components=1 -C qoi-src
		done < "$(root)sources.sha256"
		mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.c"; sha256sum < "$(root)corpus.c"; sha256sum < "$(root)corpus.h"; sha256sum < "$(root)sources.sha256"; sha256sum < "$(root)package/image_core.hpkg"; sha256sum < "$(root)hirsel/hirsel.hdata"; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	clang $(cflags) -Iqoi-src "$(root)peer.c" "$(root)corpus.c" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer . verify
	./hirsel verify
	cmp peer.bin hirsel.bin

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tcache_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in encode decode; do
		for tier in ui gradient noisy sprites; do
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
					grep -Fq "\"/units\": $$units," "$$file.expect"
					grep -Fq "\"/digest\": \"$$digest\"" "$$file.expect"
					cut -d, -f1-3 "$$file.json" > "$$file.check"
					printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
						"$$op-$$tier" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
					done
				cmp "results/$$op-$$tier-$$pair-hirsel.check" "results/$$op-$$tier-$$pair-peer.check"
			done
		done
	done
