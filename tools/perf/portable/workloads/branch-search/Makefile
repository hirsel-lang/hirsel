SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
HIRSEL ?= hirsel
CPU ?= 25
PIN = taskset -c $(CPU)
FLAGS = -O3 -march=native
MINI = 37dc6c67e2af26379d88ce349eb9c4c6160e8543
CASES = $(shell cut -d" " -f1 verdicts.txt)
.DEFAULT_GOAL := measure
.PHONY: measure check test

target/mini: mini.cc Makefile
	[ -d target/minisat/.git ] || git clone -q --no-checkout https://github.com/niklasso/minisat.git target/minisat
	git -C target/minisat checkout -q --detach $(MINI)
	test -z "$$(git -C target/minisat status --porcelain)"
	$(CXX) $(CPPFLAGS) $(FLAGS) -std=c++11 -DNDEBUG -fpermissive -Itarget/minisat mini.cc target/minisat/minisat/{core/Solver,utils/Options,utils/System}.cc -o $@

target/%: %.c Makefile
	mkdir -p target
	$(CC) $(FLAGS) -Wall -Wextra $< -o $@

target/hirsel: main.hirsel sat.hirsel chess.hirsel hirsel.hdata hirsel.lock Makefile
	mkdir -p target
	$(HIRSEL) build . --locked --release --dir target --grant Args --grant Clock --grant Stdout -o $@

measure: target/hirsel target/chess target/mini target/corpus
	@$(PIN) target/hirsel > target/hirsel.ns
	$(PIN) target/chess > target/chess.ns
	for f in hirsel chess; do cut -d' ' -f1,2 target/$$f.ns | cmp - perft.txt; done
	paste target/{hirsel,chess}.ns | awk 'BEGIN{print "case nodes Hirsel-ms Mnps C-ms Mnps"} {printf "%s %s %.3f %.2f %.3f %.2f\n",$$1,$$2,$$3/1e6,$$2*1000/$$3,$$6/1e6,$$2*1000/$$6}'
	for f in $(CASES); do target/corpus $$f >target/$$f.cnf; done
	(cd target && sha256sum -c ../expected.sha256)
	echo 'case result Hirsel-ms MiniSat-ms Hirsel-conflicts MiniSat-conflicts'
	: > target/verdicts
	for f in $(CASES); do
		$(PIN) target/hirsel $$f.cnf >target/$$f.h
		$(PIN) target/mini <target/$$f.cnf >target/$$f.mini
		for side in h mini; do target/corpus verify target/$$f.cnf <target/$$f.$$side; done
		read -r h _ <target/$$f.h
		read -r m _ <target/$$f.mini
		test "$$h" = "$$m"
		echo "$$f $$h" >>target/verdicts
		paste target/$$f.{h,mini} | awk -v f=$$f 'NR==1{printf "%s %s %.3f %.3f %d %d\n",f,$$1,$$2/1e6,$$6/1e6,$$3,$$7}'
	done
	cmp verdicts.txt target/verdicts

test:
	$(HIRSEL) test . --all --locked

check: measure test
