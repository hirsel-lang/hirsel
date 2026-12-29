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
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then mkdir -p "$(cache)"; $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; cp "$(cache)/peer" .; exit 0; fi
	{ sha256sum < "$(root)peer.cpp"; clang++ --version; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	clang++ $(flags) "$(root)peer.cpp" -o peer
	sha256sum peer > peer.sha256; mv peer.key peer.done
boost-source:
	@if [[ ! -d "$(boost)/.git" ]]; then mkdir -p "$(cache)"; git clone --filter=blob:none --no-checkout https://github.com/boostorg/math.git "$(boost)"; fi
	@git -C "$(boost)" fetch --quiet origin $(boost_rev)
	@git -C "$(boost)" checkout --quiet $(boost_rev)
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
	trap 'rm -f results/*.perf results/*.json' EXIT
	printf 'row\tpair\tengine\tqueries\tinstructions\tcycles\tkernel_ns\tguard\tcore_running_pct\tatom\n' > results/measurements.tsv
	for row in normal binomial poisson; do
	  for pair in 1 2 3 4 5 6 7; do
	    for exe in hirsel boost-math; do
	      file=results/$$row-$$pair-$$exe
	      cmd=(./hirsel "$$row" 1)
	      if [[ $$exe == boost-math ]]; then cmd=(./peer run "$$row" 1); fi
	      taskset -c "$(CPU)" perf stat -x, --no-big-num -o "$$file.perf" \
	        -e instructions:u,cycles:u -- "$${cmd[@]}" > "$$file.json"
	      grep -Eq '^<not counted>,,cpu_atom/(instructions|cycles)/u,' "$$file.perf"
	      instructions=$$(awk -F, '$$3=="instructions:u" || $$3=="cpu_core/instructions/u" {if ($$1 ~ /^[0-9]+$$/) {print $$1; exit}}' "$$file.perf")
	      cycles=$$(awk -F, '$$3=="cycles:u" || $$3=="cpu_core/cycles/u" {if ($$1 ~ /^[0-9]+$$/) {print $$1; exit}}' "$$file.perf")
	      core_running=$$(awk -F, '$$3=="cpu_core/instructions/u" || $$3=="instructions:u" {print $$5; exit}' "$$file.perf")
	      queries=$$(sed -n 's/.*"queries":\([0-9][0-9]*\).*/\1/p' "$$file.json")
	      kernel_ns=$$(sed -n 's/.*"kernel_ns":\([0-9][0-9]*\).*/\1/p' "$$file.json")
	      guard=$$(sed -n 's/.*"guard":"\([^"]*\)".*/\1/p' "$$file.json")
	      [[ -n $$instructions && -n $$cycles && -n $$queries && -n $$kernel_ns && $$core_running == 100.00 ]]
	      [[ $$(sed -n 's/.*"row":"\([^"]*\)".*/\1/p' "$$file.json") == "$$row" ]]
	      expected=$$(case $$row in normal) echo 131072;; *) echo 196608;; esac)
	      [[ $$queries == $$expected ]]
	      [[ -n $$guard ]] || guard=$$(sed -n 's/.*"digest":"\([^"]*\)".*/\1/p' "$$file.json")
	      printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t<not counted>\n' \
	        "$$row" "$$pair" "$$exe" "$$queries" "$$instructions" "$$cycles" "$$kernel_ns" "$$guard" "$$core_running" >> results/measurements.tsv
	    done
	    hirsel_check=$$(sed -n 's/.*"row":"\([^"]*\)".*"queries":\([0-9][0-9]*\).*/\1 \2/p' "results/$$row-$$pair-hirsel.json")
	    peer_check=$$(sed -n 's/.*"row":"\([^"]*\)".*"queries":\([0-9][0-9]*\).*/\1 \2/p' "results/$$row-$$pair-boost-math.json")
	    [[ $$hirsel_check == "$$peer_check" ]]
	  done
	done
	cp results/measurements.tsv "$(root)measurements.tsv"
