root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
jaq_url := https://github.com/01mf02/jaq/archive/0ee33bbcf44aed00c91748071e5031e8a5410339.tar.gz

.PHONY: all check
all: driver jaq

check: driver jaq hjq gen-corpus
	rm -rf filters && cp -R $(root)filters filters
	./gen-corpus >/dev/null
	sha256sum --quiet -c $(root)corpus.sha256
	@jq_bin="$$(command -v jq 2>/dev/null || true)"; \
	./driver check ./hjq ./jaq . "$$jq_bin" | cmp - $(root)answers.txt

driver: $(root)driver.c
	cc -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -Wall -Wextra -Werror $< -o $@

jaq: jaq.tar.gz
	rm -rf jaq-src && mkdir -p jaq-src
	tar -xzf jaq.tar.gz -C jaq-src --strip-components=1
	cd jaq-src && RUSTFLAGS="-C target-cpu=x86-64-v3" CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo build --release --locked --bin jaq >/dev/null
	cp jaq-src/target/release/jaq ./jaq
	rm -rf jaq-src

jaq.tar.gz: $(root)jaq.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(jaq_url)
	sha256sum --quiet -c $<
