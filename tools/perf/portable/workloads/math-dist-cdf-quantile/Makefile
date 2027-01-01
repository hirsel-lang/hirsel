SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/math-dist-cdf-quantile
boost := $(cache)/boostmath
boost_rev := fc7881cffec58231af1d11b2b21938053380af75
flags := -std=c++20 -O3 -march=x86-64-v3 -flto -fno-fast-math -DBOOST_MATH_STANDALONE -I$(boost)/include
.PHONY: peer check measure boost-source
peer: boost-source
	clang++ $(flags) "$(root)peer.cpp" -lcrypto -o peer
boost-source:
	@if [[ ! -d "$(boost)/.git" ]]; then mkdir -p "$(cache)"; git clone --filter=blob:none --no-checkout https://github.com/boostorg/math.git "$(boost)"; fi
	if [[ $$(git -C "$(boost)" rev-parse HEAD) != "$(boost_rev)" ]]; then
	  git -C "$(boost)" fetch --quiet origin $(boost_rev)
	  git -C "$(boost)" checkout --quiet $(boost_rev)
	fi
	git -C "$(boost)" diff --exit-code "$(boost_rev)" -- include
check: peer hirsel
	./hirsel generate
	./hirsel check
	./peer verify
	sha256sum --quiet -c "$(root)corpus.sha256"
.PHONY: measure
measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	mkfifo results/perf.ctl results/perf.ack
	trap 'rm -f results/perf.ctl results/perf.ack results/*.perf results/*.json' EXIT
	printf 'row\tpair\tengine\tqueries\tinstructions\tcycles\tkernel_ns\tguard\tcore_running_pct\tatom\n' > results/measurements.tsv
	for row in normal binomial poisson; do
	  for pair in 1 2 3 4 5 6 7; do
	    for exe in hirsel boost-math; do
	      file=results/$$row-$$pair-$$exe
	      cmd=(./hirsel "$$row" 1 results)
	      oracle=$$row.bits
	      if [[ $$exe == boost-math ]]; then cmd=(./peer run "$$row" 1 . results); oracle=$$row.boost.bits; fi
	      taskset -c "$(CPU)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o "$$file.perf" \
	        -e instructions:u,cycles:u -- "$${cmd[@]}" > "$$file.json"
	      grep -Eq '^<not counted>,,cpu_atom/(instructions|cycles)/u,' "$$file.perf"
	      instructions=$$(awk -F, '$$3=="instructions:u" || $$3=="cpu_core/instructions/u" {if ($$1 ~ /^[0-9]+$$/) {print $$1; exit}}' "$$file.perf")
	      cycles=$$(awk -F, '$$3=="cycles:u" || $$3=="cpu_core/cycles/u" {if ($$1 ~ /^[0-9]+$$/) {print $$1; exit}}' "$$file.perf")
	      core_running=$$(awk -F, '$$3=="cpu_core/instructions/u" || $$3=="instructions:u" {print $$5; exit}' "$$file.perf")
	      queries=$$(sed -n 's/.*"queries":\([0-9][0-9]*\).*/\1/p' "$$file.json")
	      kernel_ns=$$(sed -n 's/.*"kernel_ns":\([0-9][0-9]*\).*/\1/p' "$$file.json")
	      guard=$$(sed -n 's/.*"digest":"\([^"]*\)".*/\1/p' "$$file.json")
	      [[ -n $$instructions && -n $$cycles && -n $$queries && -n $$kernel_ns && $$core_running == 100.00 ]]
	      [[ $$(sed -n 's/.*"row":"\([^"]*\)".*/\1/p' "$$file.json") == "$$row" ]]
	      expected=$$(case $$row in normal) echo 131072;; *) echo 196608;; esac)
	      [[ $$queries == $$expected ]]
	      [[ -n $$guard && $$guard == $$(awk -v path="$$oracle" '$$2==path {print $$1}' "$(root)corpus.sha256") ]]
	      printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t<not counted>\n' \
	        "$$row" "$$pair" "$$exe" "$$queries" "$$instructions" "$$cycles" "$$kernel_ns" "$$guard" "$$core_running" >> results/measurements.tsv
	    done
	    hirsel_check=$$(sed -n 's/.*"row":"\([^"]*\)".*"queries":\([0-9][0-9]*\).*/\1 \2/p' "results/$$row-$$pair-hirsel.json")
	    peer_check=$$(sed -n 's/.*"row":"\([^"]*\)".*"queries":\([0-9][0-9]*\).*/\1 \2/p' "results/$$row-$$pair-boost-math.json")
	    [[ $$hirsel_check == "$$peer_check" ]]
	  done
	done
	cp results/measurements.tsv "$(root)measurements.tsv"
