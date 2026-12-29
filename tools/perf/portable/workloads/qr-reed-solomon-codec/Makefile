SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := 720f62bddb7226106071d4728c292cb1df519ceb
cflags := -std=c99 -O3 -DNDEBUG -march=x86-64-v3 -flto

.PHONY: peer check
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; clang --version | head -n 1; } > libs.key
	if ! cmp -s libs.key libs.done || [[ ! -f qrcodegen-src/c/qrcodegen.c ]]; then
	    while read -r hash file; do
	        if [[ $$file == package/* ]]; then
	            (cd "$(root)" && echo "$$hash  $$file" | sha256sum --quiet -c -)
	            continue
	        fi
	        url=https://codeload.github.com/nayuki/QR-Code-generator/tar.gz/$(rev)
	        if [[ ! -f $$file ]] || ! echo "$$hash  $$file" | sha256sum --status -c -; then
	            curl -fsSL --retry 3 "$$url" -o "$$file"
	            echo "$$hash  $$file" | sha256sum --quiet -c -
	        fi
	        rm -rf qrcodegen-src
	        mkdir -p qrcodegen-src
	        tar xzf "$$file" --strip-components=1 -C qrcodegen-src
	    done < "$(root)sources.sha256"
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.c"; sha256sum < "$(root)corpus.c"; sha256sum < "$(root)corpus.h"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	clang $(cflags) -I"$(root)" -Iqrcodegen-src/c \
	    "$(root)peer.c" "$(root)corpus.c" qrcodegen-src/c/qrcodegen.c -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./peer . generate
	./peer . verify
	./hirsel verify
	cmp peer.bin hirsel.bin
	sha256sum --quiet -c "$(root)corpus.sha256"

.PHONY: measure
measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tcache_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in small medium large fixed; do
	    for pair in {0..5}; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u,cache-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            values=()
	            for event in instructions cycles branches branch-misses cache-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3==e {print $$1}' "$$file.csv")" )
	            done
	            IFS='"' read -r _ _ _ name _ _ units _ _ digest _ _ ns < "$$file.json"
	            units=$${units//[^0-9]/}
	            ns=$${ns//[^0-9]/}
	            [[ $$name == "$$op" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -F -A2 "\"/op\": \"$$op\"" "$(root)workload.json" > "$$file.expect"
	            grep -Fq "\"/units\": $$units," "$$file.expect"
	            grep -Fq "\"/digest\": \"$$digest\"" "$$file.expect"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
