root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
llmc := $(root)third_party/llm.c
strict := -O3 -fno-fast-math -ffp-contract=off -march=x86-64 -fno-tree-vectorize
omp := -O3 -fno-fast-math -ffp-contract=off -march=x86-64-v3 -DOMP -fopenmp

.PHONY: all
all: peer-strict peer-omp
	./peer-strict gen 2 8 2 4 32 257 384 small.ckpt small.tok
	./peer-strict gen 1 7 2 4 32 257 384 tail.ckpt tail.tok
	./peer-strict gen 4 64 8 8 512 4093 4096 large.ckpt large.tok
	sha256sum -c "$(root)fixtures.sha256"
	@set -e; for c in "small 2 8" "tail 1 7"; do set -- $$c; \
		./peer-strict check $$1.ckpt $$1.tok $$2 $$3 10 > $$1.strict; \
		OMP_NUM_THREADS=1 ./peer-omp check $$1.ckpt $$1.tok $$2 $$3 10 | cmp - $$1.strict; \
		OMP_NUM_THREADS=4 ./peer-omp check $$1.ckpt $$1.tok $$2 $$3 10 | cmp - $$1.strict; \
	done

peer-strict:
	gcc $(strict) -I"$(llmc)" -static "$(root)peer.c" -o $@ -lm

peer-omp:
	gcc $(omp) -I"$(llmc)" -static "$(root)peer.c" -o $@ -lm
