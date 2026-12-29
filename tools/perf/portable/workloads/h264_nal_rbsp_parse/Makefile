SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
.PHONY: corpus peer check clean
corpus:
	cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -Wall -Wextra -Werror "$(root)corpus.c" -o corpus
	./corpus .
peer:
	cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -Wall -Wextra -Werror "$(root)peer.c" -o peer
check: corpus peer hirsel
	( cd "$(root)"; sha256sum --quiet -c sources.sha256 )
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer verify . > peer-verify.json
	./hirsel verify > hirsel-verify.json
	cmp peer.fields hirsel.fields
	sha256sum --quiet -c "$(root)answers.sha256"
	for row in sps pps slice rtp refuse; do
	    ./peer "$$row" . | sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' >"peer-$$row.json"
	    ./hirsel "$$row" | sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' >"hirsel-$$row.json"
	    cmp "peer-$$row.json" "hirsel-$$row.json" || { echo "$$row output mismatch"; exit 1; }
	done
clean:
	rm -f corpus peer corpus.bin peer.fields hirsel.fields *-verify.json peer-*.json hirsel-*.json
