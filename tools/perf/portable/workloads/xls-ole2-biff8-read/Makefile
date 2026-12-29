SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/xls-ole2-biff8-read
rev := 34c7cc6da1c005c1385992c73529546b66838c78
cc := clang
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto

.PHONY: peer corpus generate check measure
peer:
	@cd "$(root)" && grep "  package/" sources.sha256 | sha256sum --quiet -c -
	cd "$(CURDIR)"
	if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer corpus
	    cp "$(cache)/peer" "$(cache)/corpus" .
	    exit 0
	fi
	hash=$$(awk '$$2 == "libxls.tar.gz" { print $$1 }' "$(root)sources.sha256")
	if ! echo "$$hash  libxls.tar.gz" | sha256sum --status -c - 2>/dev/null; then
	    curl -fsSL --retry 3 --retry-all-errors "https://codeload.github.com/libxls/libxls/tar.gz/$(rev)" -o libxls.tar.gz
	    echo "$$hash  libxls.tar.gz" | sha256sum --quiet -c -
	fi
	if [[ ! -d "libxls-$(rev)/src" ]]; then
	    tar xzf libxls.tar.gz
	fi
	{
	    printf '#define _POSIX_C_SOURCE 200809L\n'
	    printf '#define HAVE_ICONV 1\n'
	    printf '#define ICONV_CONST\n'
	    printf '#define PACKAGE_VERSION "1.6.4"\n'
	} > config.h.new
	if ! cmp -s config.h.new config.h 2>/dev/null; then mv config.h.new config.h; else rm config.h.new; fi
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; sha256sum < "$(root)peer.c"; sha256sum config.h; $(cc) --version; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256 2>/dev/null; then exit 0; fi
	src="libxls-$(rev)/src"
	$(cc) $(flags) -I. -I"libxls-$(rev)/include" \
	    "$$src/xls.c" "$$src/ole.c" "$$src/xlstool.c" "$$src/endian.c" "$$src/locale.c" \
	    "$(root)peer.c" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus:
	cd "$(CURDIR)"
	{ sha256sum < "$(root)corpus.c"; $(cc) --version; } > corpus.key
	if cmp -s corpus.key corpus.done && sha256sum --status -c corpus.sha256 2>/dev/null; then exit 0; fi
	$(cc) -std=c11 -O2 -Wall -Wextra -Werror "$(root)corpus.c" -o corpus
	sha256sum corpus > corpus.sha256
	mv corpus.key corpus.done

generate: corpus
	./corpus .

check: peer hirsel
	./corpus .
	./peer . verify
	sha256sum --quiet -c "$(root)answers.txt"
	./hirsel verify
	for id in {0..11}; do cmp "grid-$$id.bin" "hirsel-grid-$$id.bin"; done
	cmp rejected.bin hirsel-rejected.bin

CPU ?= 2
events := instructions:u,cycles:u,branches:u,branch-misses:u
measure: check
	@export LC_ALL=C
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for op in ole2 open cells; do
	    for pair in 0 1 2 3 4 5; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c $(CPU) perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e $(events) -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
