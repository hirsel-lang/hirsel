SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
src := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/tensor-autograd
tn := ee9d40856117c4ea2ed5ef812cfa7f2deab2b225
ob := 993fad6aebbce34a97d3f8c34d6d79d35b64cc48
nim := nim-2.4.4
flags := -O3 -march=x86-64-v3 -ffp-contract=off -Wall -Wextra -Werror
.PHONY: setup sources peers verify

sources:
	for item in kbelludoo/torchnim/$(tn) OpenMathLib/OpenBLAS/$(ob); do
		rev=$${item##*/}; repo=$${item%/*}
		if [[ ! -d $$rev/.git ]]; then
			git init -q "$$rev"
		fi
		if ! git -C "$$rev" cat-file -e "$$rev^{commit}" 2>/dev/null; then
			git -C "$$rev" fetch --quiet --depth=1 "https://github.com/$$repo.git" "$$rev"
		fi
		git -C "$$rev" checkout -q --detach "$$rev"
		test "$$(git -C "$$rev" rev-parse HEAD)" = "$$rev"
		git -C "$$rev" diff --quiet HEAD
	done
	if [[ ! -f nim.tar.xz ]]; then
		curl -fLsS --retry 3 https://nim-lang.org/download/$(nim)-linux_x64.tar.xz -o nim.tmp
		mv nim.tmp nim.tar.xz
	fi
	echo '8b6b8f7c633d2dd90051dbf22ab3b7cbac24a59d33dcf9a6426dceac2ac4ecd2  nim.tar.xz' | sha256sum -c -
	if [[ ! -x $(nim)/bin/nim ]]; then tar xf nim.tar.xz; fi
	if [[ ! -f blas-$(ob)/lib/libopenblas.a ]]; then
		opts=(CC=gcc TARGET=HASWELL DYNAMIC_ARCH=0 USE_THREAD=1 USE_OPENMP=0 NO_FORTRAN=1 NO_LAPACK=1 NO_SHARED=1)
		$(MAKE) -C $(ob) -j8 "$${opts[@]}" libs > blas.log 2>&1
		$(MAKE) -C $(ob) "$${opts[@]}" PREFIX="$(CURDIR)/blas-$(ob)" install >> blas.log 2>&1
	fi
	while read -r name gz raw; do
		if ! echo "$$gz  $$name.gz" | sha256sum -c --status -; then
			for mirror in ossci-datasets.s3.amazonaws.com storage.googleapis.com/cvdf-datasets; do
				if curl --retry 2 -fsSL "https://$$mirror/mnist/$$name.gz" -o "$$name.gz.tmp" &&
					echo "$$gz  $$name.gz.tmp" | sha256sum -c -; then mv "$$name.gz.tmp" "$$name.gz"; break; fi
			done
		fi
		echo "$$gz  $$name.gz" | sha256sum -c -
		gzip -dc "$$name.gz" > "$$name"
		echo "$$raw  $$name" | sha256sum -c -
	done < "$(src)mnist.sha256"

nimflags := c -d:release --opt:speed --mm:orc --cc:gcc --path:$(CURDIR)/$(tn)/src --hints:off --passC:-O3 --passC:-march=x86-64-v3
peers: sources
	$(nim)/bin/nim $(nimflags) --passC:-ffp-contract=off --nimcache:nim-strict -o:torchnim-strict $(src)drivers/peer_torchnim.nim
	$(nim)/bin/nim $(nimflags) --passC:-ffast-math --passC:-mfma --nimcache:nim-fast -o:torchnim-fast $(src)drivers/peer_torchnim.nim
	gcc $(flags) -Iblas-$(ob)/include $(src)drivers/peer_openblas.c blas-$(ob)/lib/libopenblas.a -lm -lpthread -o openblas
	gcc $(flags) $(src)drivers/reduce.c -o reduce

setup:
	mkdir -p "$(cache)"
	$(MAKE) -s -C "$(cache)" -f "$(src)Makefile" peers
	cp "$(cache)"/{torchnim-strict,torchnim-fast,openblas,reduce,train-*-ubyte} .
	gcc $(flags) $(src)corpus.c -o corpus
	gcc $(flags) $(src)check.c -lm -o check
	./corpus
	sha256sum -c "$(src)corpus.sha256"
	rm train-*-ubyte
	$(MAKE) -s -f "$(src)Makefile" verify

verify:
	./hirsel edges
	for name in dyadic_small_exact reduce_max_tie defect_max_neginf; do
		./hirsel vec "$$name" > "$$name.out"
	done
	sha256sum -c "$(src)exact.sha256"
	for name in view_chain_noncontig view_expand_bwd bmm_4d_partial_bcast; do
		./hirsel vec "$$name" > "$$name.out"
		./check "$$name" cand "$$name.ref" "$$name.out"
	done
	./torchnim-strict trace cand 10 . trace.ref
	./hirsel trace first.trace
	./hirsel trace resumed.trace resume
	cmp first.trace resumed.trace
	./check trace cand trace.ref first.trace
	for size in cand large; do
		for row in strided_view_bwd broadcast_bwd bmm_contig bmm_strided bmm_bcast train_step; do
			ref="$$row-$$size.ref"
			./torchnim-strict "$$row" "$$size" 1 . "$$ref"
			./torchnim-fast "$$row" "$$size" 1 . out
			./check "$$row" "$$size" "$$ref" out
			if [[ $$row == bmm_* ]]; then
				for threads in 1 4; do
					./openblas "$$row" "$$size" 1 . out "$$threads"
					./check "$$row" "$$size" "$$ref" out
				done
			fi
			for driver in hirsel baseline; do
				./$$driver "$$row" "$$size" 1 out
				./check "$$row" "$$size" "$$ref" out
			done
		done
		for row in reduce_{last,first,all}_{contig,transposed,strided,broadcast}_{fwd,bwd}; do
			ref="$$row-$$size.ref"
			./reduce "$$row" "$$size" 1 . "$$ref"
			for driver in hirsel baseline; do
				./$$driver "$$row" "$$size" 1 out
				./check "$$row" "$$size" "$$ref" out
			done
		done
	done

wheel := torch-2.16.0%2Bcpu-cp314-cp314-manylinux_2_28_x86_64.whl
torchdir := $(cache)/torch-2.16.0/torch
.PHONY: torch torch-check
torch:
	mkdir -p "$(cache)"
	cd "$(cache)"
	if [[ ! -f $(wheel) ]]; then
		curl -fLsS --retry 3 "https://download-r2.pytorch.org/whl/cpu/$(wheel)" -o wheel.tmp
		mv wheel.tmp "$(wheel)"
	fi
	echo '829879eec072385f61e5bd371a2e55fd8e6e23068e58eb6562ea5c933a3fd47e  $(wheel)' | sha256sum -c -
	python3 -m zipfile -e "$(wheel)" torch-2.16.0
	g++ -std=c++20 $(flags) -isystem $(torchdir)/include -isystem $(torchdir)/include/torch/csrc/api/include \
		$(src)drivers/torch.cc -L$(torchdir)/lib -Wl,-rpath,$(torchdir)/lib -ltorch -ltorch_cpu -lc10 -o torch
	cp torch "$(CURDIR)/torch"

torch-check: torch
	for ref in {strided_view_bwd,broadcast_bwd,bmm_*,train_step,reduce_*}-{cand,large}.ref; do
		key=$${ref%.ref}; row=$${key%-*}; size=$${key##*-}
		for threads in 1 4; do
			./torch "$$row" "$$size" 1 . out "$$threads"
			./check "$$row" "$$size" "$$ref" out fast
		done
	done

.PHONY: probe memory
probe:
	gcc -shared -fPIC -O2 $(src)drivers/alloc_probe.c -ldl -o probe.so
	$(nim)/bin/nim $(nimflags) -d:useMalloc --passC:-ffp-contract=off --nimcache:probe-strict -o:alloc-strict $(src)drivers/peer_torchnim.nim
	$(nim)/bin/nim $(nimflags) -d:useMalloc --passC:-ffast-math --passC:-mfma --nimcache:probe-fast -o:alloc-fast $(src)drivers/peer_torchnim.nim

# Run after setup. These probes are intentionally separate from perf stat.
HIRSEL ?= hirsel
memory:
	$(MAKE) -s -C "$(cache)" -f "$(src)Makefile" probe
	mkdir -p memory
	for ref in {strided_view_bwd,broadcast_bwd,bmm_*,train_step,reduce_*}-{cand,large}.ref; do
		key=$${ref%.ref}; row=$${key%-*}; size=$${key##*-}
		./hirsel "$$row" "$$size" 1 - > "memory/$$key.plan"
		drivers=(alloc-strict alloc-fast)
		if [[ $$row == reduce_* ]]; then drivers=(reduce); fi
		if [[ $$row == bmm_* ]]; then drivers+=(openblas); fi
		if [[ -x ./torch ]]; then drivers+=(torch); fi
		for n in 1 2; do
			capture=$$(mktemp -d)
			"$(HIRSEL)" prof exec "$$PWD/hirsel" --mem=exact --no-cpu --out "$$capture/m.hprof" --json -- "$$row" "$$size" "$$n" - > "$$capture/log" 2>&1 || { cat "$$capture/log"; exit 1; }
			"$(HIRSEL)" prof summary "$$capture/m.hprof" --json > "memory/$$key.hirsel.$$n.json"
			rm "$$capture/m.hprof" "$$capture/log"
			rmdir "$$capture"
			for driver in "$${drivers[@]}"; do
				app="$(cache)/$$driver"
				if [[ $$driver == torch ]]; then app=./torch; fi
				for t in 1 4; do
					if [[ $$t == 4 && $$driver != openblas && $$driver != torch ]]; then continue; fi
					LD_PRELOAD="$(cache)/probe.so" "$$app" "$$row" "$$size" "$$n" . /dev/null "$$t" \
						> /dev/null 2> "memory/$$key.$$driver.$$t.$$n.log"
				done
			done
		done
	done
