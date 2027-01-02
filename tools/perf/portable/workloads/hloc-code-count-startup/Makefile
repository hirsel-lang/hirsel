SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export HIRSEL_RESIDENT_MAX := 0
export LC_ALL := C
rev := c14f744716272fadeb27a74443cdffa0af35f82f
target := x86_64-unknown-linux-gnu
export CARGO_PROFILE_RELEASE_LTO := fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS := 1
export RUSTFLAGS := -C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1
build := cargo build --release --locked --target $(target) -j 8
flags := -std=c++17 -O3 -march=x86-64-v3 -Wall -Wextra -Werror
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel

.PHONY: peer subject fixtures check measure
peer: tokei warm driver corpus
	sha256sum --quiet -c "$(root)tokei.sha256"

tokei.tar.gz: $(root)tokei.sha256
	test -f $@ && grep '  $@$$' $< | sha256sum --status -c - 2>/dev/null || \
		curl -fsSL --retry 3 https://codeload.github.com/XAMPPRocky/tokei/tar.gz/$(rev) -o $@
	grep '  $@$$' $< | sha256sum --quiet -c -

json.hpp: $(root)tokei.sha256
	test -f $@ && grep '  $@$$' $< | sha256sum --status -c - 2>/dev/null || \
		curl -fsSL --retry 3 https://raw.githubusercontent.com/nlohmann/json/v3.12.0/single_include/nlohmann/json.hpp -o $@
	grep '  $@$$' $< | sha256sum --quiet -c -

tokei warm &: tokei.tar.gz $(root)warm.rs $(root)Makefile
	grep '  tokei.tar.gz$$' "$(root)tokei.sha256" | sha256sum --quiet -c -
	mkdir -p tokei-src
	tar -xzf $< --strip-components=1 -C tokei-src
	cd tokei-src && $(build) --bin tokei
	cp tokei-src/target/$(target)/release/tokei tokei
	sed -i 's/walker.build_parallel()/walker.threads(1).build_parallel()/' tokei-src/src/utils/fs.rs
	grep -Fq 'walker.threads(1).build_parallel()' tokei-src/src/utils/fs.rs
	mkdir -p tokei-src/examples
	cp "$(root)warm.rs" tokei-src/examples/warm.rs
	cd tokei-src && $(build) --example warm
	cp tokei-src/target/$(target)/release/examples/warm warm
	rm -rf tokei-src

driver: $(root)driver.cpp json.hpp
	$(CXX) $(flags) -I. $< -o $@ -lcrypto

corpus: $(root)corpus.cpp
	$(CXX) $(flags) $< -o $@

VENDOR ?= $(firstword $(wildcard $(root)../../../vendor $(root)../../../../../core/vendor))

subject:
	cd "$(root)" && "$(HIRSEL)" build hirsel --frozen --target-cpu x86-64-v3 \
		--package-store "$(VENDOR)" --rebind-dir root="$(CURDIR)" -o "$(CURDIR)/hloc"

fixtures: corpus
	mkdir -p inputs
	cd inputs && ../corpus && find full small mixed other -type f -print0 | sort -z | xargs -0 sha256sum | cmp - "$(root)corpus.sha256"

check: hloc fixtures
	./driver oracle > actual.txt
	cmp actual.txt "$(root)answers.txt"

CPU ?= 2
pairs ?= 5
pin := taskset -c $(CPU) setarch x86_64 -R
measure: check
	@mkdir -p results; \
	for row in startup scan; do \
	    for ((i=1; i<=$(pairs); ++i)); do \
	        for arm in ab hirsel tokei; do \
	            out=results/$$row-$$i-$$arm; \
	            rm -f results/ctl results/ack; mkfifo results/ctl results/ack; \
	            $(pin) perf stat -D -1 --control=fifo:results/ctl,results/ack --no-big-num -x, \
	                -o "$$out.csv" -e instructions:u,cycles:u -- \
	                ./driver bench . "$$arm" "$$row" --perf-fifo results/ctl results/ack > "$$out.json"; \
	            rm results/ctl results/ack; \
	            for event in instructions cycles; do \
	                grep -q "^<not counted>,,cpu_atom/$$event/u,0," "$$out.csv" && \
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[1-9][0-9]*,100[.]00," "$$out.csv" || \
	                    { head "$$out.csv" >&2; exit 1; }; \
	            done; \
	            head -2 "$$out.json"; \
	        done; \
	    done; \
	done
