SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3

.PHONY: inputs check asan sources
sources:
	cd "$(root)" && sha256sum --quiet -c sources.sha256

corpus: $(root)corpus.c
	cc -std=c11 -O2 -Wall -Wextra -Werror $< -o $@

peer: $(root)peer.c $(root)cgltf/cgltf.h $(root)Makefile | sources
	cc $(flags) -I"$(root)cgltf" $< -lcrypto -o $@

inputs: corpus sources
	./corpus
	sha256sum --quiet -c "$(root)corpus.sha256"

asan: inputs
	cc -std=c11 -O1 -g -fsanitize=address -fno-omit-frame-pointer -I"$(root)cgltf" "$(root)peer.c" -lcrypto -o peer-asan
	./peer-asan reject
	./peer-asan check

check: inputs peer hirsel
	./peer check
	./peer reject
	sha256sum --quiet -c "$(root)answers.sha256"
	./hirsel check
	cmp peer.bin hirsel.bin
	rm peer.bin hirsel.bin
