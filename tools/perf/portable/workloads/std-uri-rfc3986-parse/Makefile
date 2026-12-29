SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std-uri-rfc3986-parse
rev := fe754ef0d62c882747222c4455cb028b03dca33b
.PHONY: all peer check measure
all: peer check
peer:
	@set -euo pipefail; mkdir -p "$(cache)"; cd "$(cache)"; if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; cd upstream; if ! git cat-file -e $(rev) 2>/dev/null; then git fetch -q --depth=1 https://github.com/uriparser/uriparser.git $(rev); fi; git checkout -q --detach $(rev); cd ..; printf '#define PACKAGE_VERSION "1.0.3"\n#define HAVE_REALLOCARRAY 1\n' > upstream/src/UriConfig.h; if [[ ! -f peer || ! -f peer.sha256 || "$(sha256sum $(root)peer.cpp | cut -d" " -f1)" != "$(cat peer.sha256)" ]]; then cc -O3 -DNDEBUG -march=x86-64-v3 -Iupstream/include -Iupstream/src $(root)peer.cpp upstream/src/*.c -lstdc++ -o peer; sha256sum $(root)peer.cpp | cut -d" " -f1 > peer.sha256; fi; cp peer "$(CURDIR)/peer"
check: peer hirsel
	@set -euo pipefail; ./hirsel generate; sha256sum --quiet -c "$(root)corpus.sha256"; ./hirsel oracle; ./peer oracle; for f in parse resolve decode encode query; do cmp "$$f.hirsel" "$$f.peer"; done
measure: check
	@set -euo pipefail; for op in parse resolve decode encode query; do for exe in hirsel peer; do $(if $(filter hirsel,$(exe)),./hirsel,./peer) $$op 1 > results-$$op-$$exe.json; done; diff -u <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-hirsel.json) <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$op-peer.json); done
