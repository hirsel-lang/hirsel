ROOT ?= $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
OUT ?= target
HIRSEL ?= $(shell if [ -x "$$HOME/.cache/hirsel/compiler-kit/hirsel" ]; then echo "$$HOME/.cache/hirsel/compiler-kit/hirsel"; else echo hirsel; fi)
TARGET_CPU ?= x86-64-v3
CC ?= clang
CXX ?= g++
RUSTC ?= rustc
THREADS ?= $(shell nproc 2>/dev/null || echo 4)

ifeq ($(origin CC),default)
CC := clang
endif

.PHONY: test build build-peers verify race clean

test:
	"$(HIRSEL)" test . --all --locked --local

build:
	mkdir -p "$(OUT)"
	"$(HIRSEL)" build "$(ROOT)/hirsel" --release --target-cpu "$(TARGET_CPU)" --locked --offline --local -o "$(OUT)/hirsel"

build-peers:
	mkdir -p "$(OUT)"
	$(CC) -O3 -DNDEBUG -march=$(TARGET_CPU) -std=c17 -pthread -Wall -Wextra -Werror "$(ROOT)/primes.c" -o "$(OUT)/c"
	$(CXX) -O3 -DNDEBUG -march=$(TARGET_CPU) -std=c++20 -pthread -Wall -Wextra -Werror "$(ROOT)/primes.cpp" -o "$(OUT)/cpp"
	$(RUSTC) -C opt-level=3 -C target-cpu=$(TARGET_CPU) "$(ROOT)/primes.rs" -o "$(OUT)/rust"

verify: build build-peers
	"$(OUT)/hirsel" check > "$(OUT)/check.hirsel"
	"$(OUT)/c" check > "$(OUT)/check.c"
	"$(OUT)/cpp" check > "$(OUT)/check.cpp"
	"$(OUT)/rust" check > "$(OUT)/check.rust"
	diff -u "$(OUT)/check.c" "$(OUT)/check.hirsel"
	diff -u "$(OUT)/check.c" "$(OUT)/check.cpp"
	diff -u "$(OUT)/check.c" "$(OUT)/check.rust"
	cat "$(OUT)/check.hirsel"

race: build build-peers
	"$(OUT)/hirsel" --all --threads "$(THREADS)"
	"$(OUT)/c" --all --threads "$(THREADS)"
	"$(OUT)/cpp" --all --threads "$(THREADS)"
	"$(OUT)/rust" --all --threads "$(THREADS)"

clean:
	rm -rf target
