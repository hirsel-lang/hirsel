root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
lib := $(root)third_party/tree-sitter/lib
flags := -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -D_DEFAULT_SOURCE -I$(root)grammar -I$(lib)/src -I$(lib)/include

peer: $(root)peer.c $(root)grammar/parser.c $(lib)/src/lib.c
	gcc $(flags) $^ -o $@
