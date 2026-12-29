SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/mustache-template-render
rev := c66fdd87f01f0b2d1ba704192f27355b77746a5b
flags := -O3 -DNDEBUG -march=x86-64-v3 -std=c++17
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
work := $(if $(filter $(root),$(CURDIR)/),$(root).hirsel/benchmark,$(CURDIR))

.PHONY: peer subject check measure
peer:
	@mkdir -p "$(cache)" "$(work)"
	@cd "$(cache)"; \
	if [[ ! -s mustache.tar.gz || ! -s json.hpp ]] || ! sha256sum --status -c "$(root)mustache.sha256" 2>/dev/null; then \
	    curl -fsSL --retry 3 https://codeload.github.com/kainjow/Mustache/tar.gz/$(rev) -o mustache.tar.gz; \
	    curl -fsSL --retry 3 https://raw.githubusercontent.com/nlohmann/json/v3.12.0/single_include/nlohmann/json.hpp -o json.hpp; \
	    sha256sum --quiet -c "$(root)mustache.sha256"; \
	fi; \
	if ! cmp -s "$(root)peer.cpp" peer.cpp || ! cmp -s "$(root)Makefile" Makefile || \
	   ! cmp -s "$(root)mustache.sha256" mustache.sha256 || ! sha256sum --status -c binary.sha256 2>/dev/null; then \
	    tar -xzf mustache.tar.gz --strip-components=1 Mustache-$(rev)/mustache.hpp; \
	    c++ $(flags) -I. "$(root)peer.cpp" -o peer.tmp -lcrypto; \
	    mv peer.tmp peer; \
	    cp "$(root)"{peer.cpp,Makefile,mustache.sha256} .; \
	    sha256sum peer > binary.sha256; \
	fi; \
	if [[ "$(work)" != "$(cache)" ]]; then cp peer "$(work)/"; fi

subject:
	@mkdir -p "$(work)/driver/hirsel"
	@printf '%s\n' 'pkg_v1.Workspace(members: ["hirsel"])' > "$(work)/driver/hirsel.hdata"
	@cp "$(root)hirsel/"{hirsel.hdata,*.hirsel} "$(work)/driver/hirsel/"
	cd "$(work)" && "$(HIRSEL)" lock driver --offline
	cd "$(work)" && "$(HIRSEL)" build driver/hirsel --release --frozen --target-cpu x86-64-v3 \
		--grant Args --grant Stdout --grant Clock --dir "$(work)" -o "$(work)/hirsel"

check: subject peer
	@cd "$(work)"; \
	mkdir -p inputs subject oracle; \
	rm -f inputs/* subject/* oracle/*; \
	./hirsel generate; \
	export LC_ALL=C; \
	sha256sum inputs/* | cmp - "$(root)corpus.sha256"; \
	./hirsel check; ./peer check .; \
	diff -qr subject oracle; \
	cd oracle; sha256sum * | cmp - "$(root)answers.txt"

CPU ?= 2
pairs ?= 5
measure: check
	@cd "$(work)"; export LC_ALL=C; mkdir -p results; \
	for mode in compile render_html render_text; do \
	    rounds=4; if [[ $$mode == compile ]]; then rounds=256; fi; \
	    for ((i=1; i<=$(pairs); ++i)); do \
	        for exe in hirsel peer; do \
	            out="results/$$mode-$$i-$$exe"; \
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack; \
	            set -- "$$mode"; if [[ $$exe == peer ]]; then set -- "$$mode" .; fi; \
	            taskset -c $(CPU) setarch x86_64 -R perf stat -D -1 --no-big-num -x, -o "$$out.csv" \
	                --control=fifo:results/perf.ctl,results/perf.ack -e instructions:u,cycles:u -- \
	                "./$$exe" "$$@" "$$rounds" results > "$$out.json"; \
	            rm results/perf.ctl results/perf.ack; \
	            for event in instructions cycles; do \
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$out.csv" && \
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u," "$$out.csv" || \
	                    { head "$$out.csv" >&2; exit 1; }; \
	            done; \
	            printf '%s ' "$$out"; head -1 "$$out.json"; \
	            sed -E 's/,"kernel_ns":[0-9]+}/}/' "$$out.json" > "$$out.answer"; \
	        done; \
	        cmp "results/$$mode-$$i-hirsel.answer" "results/$$mode-$$i-peer.answer"; \
	    done; \
	done
