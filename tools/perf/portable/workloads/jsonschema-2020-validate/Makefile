SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
cache := $(HOME)/.cache/hirsel-bench-peers/jsonschema-2020-validate
rev := 32e898ffe0aaede9665fcc51f64b24627fc09f12
archive := jsonschema-0.68.0.tar.gz
suite := e2a68a15cd490750fd6b95e604e4054d7d978d1f

.PHONY: peer check generate
peer:
	@mkdir -p "$(cache)"
	@cd "$(cache)"; \
	{ (cd "$(root)" && sha256sum peer.rs corpus.rs suite.rs Makefile peer.Cargo.toml peer.Cargo.lock source.sha256); rustc -Vv; } > peer.inputs; \
	if cmp -s peer.inputs peer.done && sha256sum --status -c peer.sha256; then exit 0; fi; \
	test -f $(archive) && grep "  $(archive)$$" "$(root)source.sha256" | sha256sum --status -c - || \
		curl -fsSL --retry 3 -o $(archive) https://codeload.github.com/Stranger6667/jsonschema/tar.gz/$(rev); \
	test -f suite.tar.gz && grep '  suite.tar.gz$$' "$(root)source.sha256" | sha256sum --status -c - || \
		curl -fsSL --retry 3 -o suite.tar.gz https://codeload.github.com/json-schema-org/JSON-Schema-Test-Suite/tar.gz/$(suite); \
	sha256sum --quiet -c "$(root)source.sha256"; \
	mkdir -p source build/src; tar -xzf $(archive) -C source --strip-components=1; \
	cp "$(root)peer.rs" build/src/main.rs; cp "$(root)"{suite,corpus}.rs build/src; \
	cp "$(root)peer.Cargo.toml" build/Cargo.toml; cp "$(root)peer.Cargo.lock" build/Cargo.lock; \
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --manifest-path build/Cargo.toml -j 6 --target-dir target --release --locked; \
	cp target/release/jsonschema-peer peer; sha256sum peer > peer.sha256; mv peer.inputs peer.done
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

generate: peer
	cp "$(root)invalid_schemas.jsonl" .
	cd "$(cache)" && sha256sum --quiet -c "$(root)source.sha256"
	mkdir -p official
	tar -xzf "$(cache)/suite.tar.gz" -C official --strip-components=1
	./peer generate official/validation/tests
	cmp limits.json "$(root)hirsel/suite/limits.json"
	cmp suite.json "$(root)hirsel/suite/suite.json"
	sha256sum --quiet -c "$(root)corpus.sha256"

check: generate hirsel
	for engine in hirsel peer; do \
		./$$engine verify > $$engine.verify; \
		for mode in compile check deep-ref drop; do \
			./$$engine $$mode | cut -d '"' -f 6 > $$engine.$$mode; \
		done; \
		{ cat "$(root)corpus.sha256"; cat $$engine.verify; for mode in compile check deep-ref drop; do echo "$$mode $$(cat $$engine.$$mode)"; done; } > $$engine.answers; \
		cmp "$(root)answers.txt" $$engine.answers; \
	done
