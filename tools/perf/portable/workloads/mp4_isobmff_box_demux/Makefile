SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := dc264854d1f76c370b65b18d9f303a95f7f21ab1
tarball := Bento4-$(rev).tar.gz
src := Bento4-$(rev)
ap4 := $(src)/Source/C++
cxxflags := -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -flto \
	-I$(ap4)/Core -I$(ap4)/Codecs -I$(ap4)/Crypto -I$(ap4)/MetaData

.PHONY: peer check measure
peer:
	@( cd "$(root)"; sha256sum Makefile sources.sha256 peer.cc; clang++ --version | head -n 1 ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	while read -r hash file; do
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2> /dev/null; then
	        curl -fsSL --retry 3 "https://codeload.github.com/axiomatic-systems/Bento4/tar.gz/$(rev)" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    rm -rf "$(src)"
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	rm -rf ap4_obj
	mkdir -p ap4_obj
	srcs=( "$(ap4)"/Core/*.cpp "$(ap4)"/Codecs/*.cpp "$(ap4)"/Crypto/*.cpp "$(ap4)"/MetaData/*.cpp "$(ap4)"/System/StdC/*.cpp "$(ap4)"/System/Posix/Ap4PosixRandom.cpp )
	printf '%s\0' "$${srcs[@]}" | xargs -0 -n 1 -P "$$(nproc)" bash -c '
	    set -euo pipefail
	    f="$$1"
	    base="$$(basename "$$f" .cpp)"
	    clang++ $(cxxflags) -c "$$f" -o "ap4_obj/$$base.o"
	' _
	clang++ $(cxxflags) -c "$(root)peer.cc" -o ap4_obj/peer.o
	clang++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -flto ap4_obj/*.o -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./peer . generate > corpus.txt
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer . verify
	./hirsel verify
	cmp generator.verdicts peer.verdicts
	cmp peer.verdicts hirsel.verdicts
	cmp faststart_expected.verdicts hirsel_faststart.verdicts
	cmp mux_expected.verdicts peer_self_mux.verdicts
	cmp mux_expected.verdicts hirsel_self_mux.verdicts
	./peer . cross
	./hirsel cross
	cmp faststart_expected.verdicts peer_faststart_cross.verdicts
	cmp mux_expected.verdicts peer_cross.verdicts
	cmp mux_expected.verdicts hirsel_cross.verdicts

# Interleaved ABAB on one pinned physical P-core. Pair 0 warms up.
measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tcrc\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in vod fmp4 mux; do
	    for pair in {0..5}; do
	        if (( pair % 2 == 0 )); then order=( hirsel bento4 ); else order=( bento4 hirsel ); fi
	        for exe in "$${order[@]}"; do
	            cmd=( ./hirsel )
	            if [[ $$exe == bento4 ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c $(CPU) perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            values=()
	            for event in $$events; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
	            done
	            IFS=':,}' read -r _ name _ units _ crc _ ns _ < "$$file.json"
	            [[ $$name == "\"$$op\"" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -Eq "\"/units\": $$units,$$" "$(root)workload.json"
	            grep -Eq "\"/crc\": $$crc$$" "$(root)workload.json"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$crc" >> results/measurements.tsv
	        done
	    done
	done
