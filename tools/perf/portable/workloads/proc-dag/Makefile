HIRSEL ?= hirsel
CPU ?= $(shell awk '/Cpus_allowed_list/ {split($$2,a,/[-,]/); print a[1]}' /proc/self/status)
ROUNDS ?= 3
SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.PHONY: measure test check
export LC_ALL := C

define timer
run() {
    local label=$$1 start=$$EPOCHREALTIME end
    shift
    "$$@"
    end=$$EPOCHREALTIME
    printf '%s\t%d us\n' "$$label" "$$(( $${end/./} - $${start/./} ))" >&2
}
endef

CPUS ?= $(shell awk '/Cpus_allowed_list/ {print $$2}' /proc/self/status)
POLICY = target/node.policy node

measure: target/dag target/posix target/rust
	$(timer)
	test $(ROUNDS) -gt 0
	for width in 1 8; do
	    cpus=$(CPU)
	    if [[ $$width = 8 ]]; then cpus=$(CPUS); fi
	    for ((r=0;r<$(ROUNDS);r++)); do
	        run "posix/$$width" taskset -c "$$cpus" target/posix "$$width" >target/c.out
	        run "rust/$$width" taskset -c "$$cpus" target/rust "$$width" >target/rust.out
	        run "hirsel/$$width" taskset -c "$$cpus" target/dag '--hirsel-exec=$(POLICY)' "$$width" >target/h.out
	        cmp target/c.out target/h.out
	        cmp target/rust.out target/h.out
	        sha256sum -c transcript.sha256
	    done
	done

target/dag: main.hirsel hirsel.hdata hirsel.lock target/node
	printf 'exec_v1.Policy(profiles: [("node", Profile(image: "%s/target/node", argv0: "node", args: [[]], env: [], dirs: [("root", "%s")]))])\n' "$$PWD" "$$PWD" >target/node.policy
	$(HIRSEL) build . --locked --release --grant Tasks --grant Cores=8 --grant Clock --grant Args --grant Stdout --grant 'Exec=$(POLICY)' -o $@

target/node: node.c
	mkdir -p target
	gcc -O3 -Wall -Wextra -o $@ $<
	chmod 555 $@

target/test_worker: test_worker.c
	mkdir -p target
	gcc -O3 -Wall -Wextra -o $@ $<
	chmod 555 $@

target/test.policy: target/node target/test_worker
	printf 'exec_v1.Policy(profiles: [("node", Profile(image: "%s/target/node", argv0: "node", args: [[]], env: [], dirs: [("root", "%s")])), ("worker", Profile(image: "%s/target/test_worker", argv0: "worker", args: [[Rest]], env: [], dirs: [("root", "%s")]))])\n' "$$PWD" "$$PWD" "$$PWD" "$$PWD" >$@

test: target/test.policy
	$(HIRSEL) test . --all --locked --grant Tasks --grant Cores=8 --grant Clock --grant 'Exec=target/test.policy node,worker'

check: test

target/posix: posix.c | target/node
	gcc -O3 -pthread -Wall -Wextra -o $@ $<

target/rust: rust.rs | target/node
	rustc --edition 2021 -O -o $@ $<
