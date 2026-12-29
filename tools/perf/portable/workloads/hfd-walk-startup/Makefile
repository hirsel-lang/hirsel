root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
fd_url := https://github.com/sharkdp/fd/archive/b2a287b3993768e0ec52f0852916917f23fb2a38.tar.gz

.PHONY: all peer corpus check
all: peer
peer: driver fd

corpus: driver
	rm -rf .hfd-fixtures && mkdir .hfd-fixtures
	cd .hfd-fixtures && ../driver generate
	cd .hfd-fixtures && for tree in small walk; do \
		find $$tree -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > $$tree.manifest || exit 1; \
	done

check: peer hfd corpus
	cd .hfd-fixtures && sha256sum --quiet -c $(root)corpus.sha256
	./driver oracle > actual.txt
	cmp actual.txt $(root)answers.txt

driver: $(root)driver.c
	cc -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -Wall -Wextra -Werror $< -o $@ -lcrypto

fd: fd.tar.gz
	sha256sum --quiet -c $(root)fd.sha256
	rm -rf fd-src && mkdir fd-src
	tar -xzf $< -C fd-src --strip-components=1
	cd fd-src && CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked --bin fd -j 8
	cp fd-src/target/release/fd $@
	rm -rf fd-src

fd.tar.gz: $(root)fd.sha256
	sha256sum --quiet -c $< 2>/dev/null || { curl -fsSL --retry 3 --retry-all-errors -o $@ $(fd_url) && sha256sum --quiet -c $<; }

CPU ?= 2
CASES ?= startup full visible extension glob depth substring regex
pin := taskset -c $(CPU) setarch x86_64 -R
events := instructions:u,cycles:u,branches:u,branch-misses:u

.PHONY: measure
measure: check
	@set -eu; export LC_ALL=C; \
	mkdir -p results; \
	for q in $(CASES); do \
		$(pin) ./driver bench . ab "$$q" > "results/$$q.jsonl"; \
		cat "results/$$q.jsonl"; \
		for exe in hfd fd; do \
			out="results/$$q-$$exe.csv"; \
			rm -f results/ctl results/ack; mkfifo results/ctl results/ack; \
			$(pin) perf stat -D -1 --control=fifo:results/ctl,results/ack \
				--no-big-num -x, -o "$$out" -e $(events) -- \
				./driver bench . "$$exe" "$$q" --perf-fifo results/ctl results/ack >/dev/null; \
			rm results/ctl results/ack; \
			for event in instructions cycles branches branch-misses; do \
				grep -q "^<not counted>,,cpu_atom/$$event/u," "$$out" && \
				grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u," "$$out" || \
					{ echo "Invalid $$event PMU counts in $$out" >&2; exit 1; }; \
			done; \
		done; \
	done
