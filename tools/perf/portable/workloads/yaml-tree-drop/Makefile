SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := f8ac8dd50f4f7916579d55a05ebf9c6488e52670
cache := $(HOME)/.cache/hirsel-bench-peers/yaml-tree-drop
tiers := d4 d16 d48

.PHONY: all binaries inputs verify
all: binaries verify

binaries: peer corpus

peer: $(root)peer.cc
	@set -e; if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.cc" peer-source.cc && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; \
	    cd upstream; \
	    if ! git cat-file -e $(rev) 2>/dev/null; then \
	        git fetch -q --depth=1 https://github.com/biojppm/rapidyaml.git $(rev); \
	    fi; \
	    git checkout -q --detach $(rev); \
	    test "$$(git rev-parse HEAD)" = "$(rev)"; \
	    git submodule update --init --recursive; \
	    mkdir -p ../ryml_obj; \
	    objs=(); \
	    for f in ext/c4core.src/c4/*.cpp src/c4/yml/*.cpp; do \
	        [[ -f "$$f" ]] || continue; \
	        base=$$(basename "$$f" .cpp); \
	        parent=$$(basename "$$(dirname "$$f")"); \
	        obj="../ryml_obj/$${parent}_$${base}.o"; \
	        g++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -Isrc -Iext/c4core.src -c "$$f" -o "$$obj"; \
	        objs+=("$$obj"); \
	    done; \
	    ar rcs ../libryml.a "$${objs[@]}"; \
	    cd ..; \
	    g++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -Wall -Wextra \
	        -Iupstream/src -Iupstream/ext/c4core.src \
	        "$(root)peer.cc" libryml.a -o peer; \
	    cp "$(root)peer.cc" peer-source.cc; \
	    sha256sum peer > binaries.sha256; \
	fi

corpus: $(root)corpus.cc
	g++ -std=c++17 -O3 -Wall -Wextra -Werror $< -o $@

inputs: binaries
	@set -euo pipefail; \
	./corpus .; \
	cmp corpus.sha256 "$(root)corpus.sha256"; \
	grep '\.pack$$' "$(root)corpus.sha256" | sha256sum --quiet -c -

verify: inputs
	@set -euo pipefail; \
	./hirsel check-refuse refuse.pack > refuse.hirsel.json; \
	./peer check-refuse refuse.pack > refuse.peer.json; \
	cmp refuse.hirsel.json refuse.peer.json; \
	for t in $(tiers); do \
	    ./hirsel dump $$t.pack > $$t.hirsel.dump; \
	    ./peer dump rapidyaml $$t.pack > $$t.ryml.dump; \
	    ./peer dump owned $$t.pack > $$t.owned.dump; \
	    cmp $$t.hirsel.dump $$t.ryml.dump; \
	    cmp $$t.hirsel.dump $$t.owned.dump; \
	    ./hirsel emit-pack $$t.pack $$t.emitted.pack > $$t.emit.hirsel; \
	    ./peer check-emit $$t.emitted.pack > $$t.emit.ryml; \
	    cmp $$t.emit.hirsel $$t.emit.ryml; \
	done
