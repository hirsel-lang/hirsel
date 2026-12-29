SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
xkcp := $(root)peer/xkcp
flags := -std=c11 -O3 -march=x86-64-v3 -flto -Wall -Wextra
sources := $(root)peer/main.c $(addprefix $(xkcp)/,KeccakHash.c KeccakSponge.c SimpleFIPS202.c)

.PHONY: peer corpus check measure
peer: peer-plain64 peer-avx2

peer-plain64: $(sources) $(xkcp)/KeccakP-1600-opt64.c $(wildcard $(xkcp)/*.* $(xkcp)/plain64/*)
	@clang $(flags) -D_GNU_SOURCE -I"$(xkcp)/plain64" -I"$(xkcp)" $(sources) "$(xkcp)/KeccakP-1600-opt64.c" -lcrypto -o $@

peer-avx2: $(sources) $(wildcard $(xkcp)/*.* $(xkcp)/avx2/*)
	@clang $(flags) -D_GNU_SOURCE -I"$(xkcp)/avx2" -I"$(xkcp)" $(sources) "$(xkcp)/avx2/KeccakP-1600-AVX2.s" -lcrypto -o $@

corpus: peer
	@./peer-plain64 . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

parts := permuted short oneshot streams long
check: corpus
	@./peer-avx2 . check "$(root)published.txt"
	for part in $(parts); do mv peer.$$part avx2.$$part; done
	./peer-plain64 . check "$(root)published.txt"
	./hirsel check
	for part in $(parts); do
	    cmp peer.$$part avx2.$$part
	    cmp peer.$$part hirsel.$$part
	done
	sha256sum --quiet -c "$(root)answers.sha256"

CPU ?= 6
rows := permute short-sha3-256 short-keccak-256 short-sha3-256-core sliced-sha3-256 long-sha3-256 long-sha3-512
events := instructions:u,cycles:u,branches:u,branch-misses:u
measure: check
	@export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do test -p $$fifo || mkfifo $$fifo; done
	for pair in 0 1 2 3 4 5; do
	    engines=( hirsel peer-plain64 peer-avx2 )
	    if (( pair % 2 )); then engines=( peer-avx2 peer-plain64 hirsel ); fi
	    for op in $(rows); do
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
	            cut -d, -f1-3 "$$file.json" > "results/$$op-$$exe.check"
	            cmp "results/$$op-$${engines[0]}.check" "results/$$op-$$exe.check"
	        done
	    done
	done
