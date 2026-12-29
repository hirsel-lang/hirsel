SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/rrule-recurrence-expand
rev := 7fd9b98b5ecf86bc5c88551bd350affdad7898a4
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export TZ := UTC
.PHONY: peer libraries check

peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" "$(cache)/rules.tsv" .
	    exit 0
	fi
	cp "$(root)rules.tsv" .
	sha256sum --quiet -c "$(root)corpus.sha256"
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libraries
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc $(flags) -L dependency=. --extern rrule=librrule.rlib --extern chrono=libchrono.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == peer.tar.gz ]]; then
	        url=https://codeload.github.com/rrule-rs/rrule/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if ! echo "$$hash  $$file" | sha256sum --status -c -; then
	        curl -fsSL --retry 3 --retry-all-errors "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	lib() {
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]*/src/lib.rs )
	    local opts=()
	    for feature in $$2; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$3; do opts+=( --extern "$$dep=lib$$dep.rlib" ); done
	    shift 3
	    rustc $(flags) -L dependency=. --crate-name "$$name" --crate-type rlib "$${opts[@]}" "$$@" "$${src[0]}" -o "lib$$name.rlib"
	}
	lib unicode-ident '' ''
	lib proc-macro2 proc-macro unicode_ident --cfg wrap_proc_macro
	lib quote proc-macro proc_macro2
	lib syn 'derive parsing printing clone-impls proc-macro full extra-traits' 'proc_macro2 quote unicode_ident'
	export CARGO_PKG_VERSION_PATCH=17 OUT_DIR="$$PWD"
	rustc --edition 2021 --crate-name thiserror_impl --crate-type proc-macro -L dependency=. --extern proc_macro --extern proc_macro2=libproc_macro2.rlib --extern syn=libsyn.rlib --extern quote=libquote.rlib thiserror-impl-*/src/lib.rs -o libthiserror_impl.so
	rustc --edition 2021 thiserror-2.*/build.rs -o thiserror-build
	RUSTC=rustc ./thiserror-build >/dev/null
	lib thiserror std '' --extern thiserror_impl=libthiserror_impl.so
	lib num-traits std '' --cfg has_total_cmp
	lib iana-time-zone '' ''
	lib chrono 'std alloc clock now iana-time-zone oldtime' 'num_traits iana_time_zone'
	lib siphasher std ''
	lib phf_shared std siphasher
	lib phf std phf_shared
	lib chrono-tz std 'chrono phf'
	lib memchr 'std alloc' ''
	lib aho-corasick 'std perf-literal' memchr
	lib regex-syntax std ''
	lib regex-automata 'std alloc syntax meta nfa-pikevm nfa-thompson nfa-backtrack hybrid dfa-onepass perf perf-inline perf-literal perf-literal-substring perf-literal-multisubstring' 'regex_syntax aho_corasick memchr'
	lib regex 'std perf perf-cache perf-dfa perf-onepass perf-backtrack perf-inline perf-literal' 'regex_automata regex_syntax aho_corasick memchr'
	lib log '' ''
	rustc $(flags) -L dependency=. --crate-name rrule --crate-type rlib --extern chrono=libchrono.rlib --extern chrono_tz=libchrono_tz.rlib --extern regex=libregex.rlib --extern thiserror=libthiserror.rlib --extern log=liblog.rlib rrule-$(rev)/rrule/src/lib.rs -o librrule.rlib

check: peer hirsel
	./hirsel generate
	cmp rules.tsv "$(root)rules.tsv"
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel oracle
	./peer . oracle
	cmp oracle.hirsel oracle.peer
	sha256sum --quiet -c "$(root)answers.sha256"

CPU ?= 2
pin := taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" taskset -c $(CPU)
events := instructions:u,cycles:u,branches:u,branch-misses:u

.PHONY: measure
measure: check
	@export LC_ALL=C; mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for spec in 'parse 64' 'expand 4' 'window 64'; do
	    set -- $$spec
	    for sample in 0 1 2 3 4 5; do
	        for exe in hirsel peer; do
	            cmd=./$$exe; if [[ $$exe == peer ]]; then cmd="./peer ."; fi
	            file=results/$$1-$$sample-$$exe
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack
	            $(pin) perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack \
	                --no-big-num -x, -o "$$file.csv" -e $(events) -- \
	                $$cmd $$spec results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-4 "$$file.json" > "results/$$exe.check"
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
