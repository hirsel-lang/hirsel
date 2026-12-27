src := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
peer := $(src)third_party/meshoptimizer/src
units := allocator indexgenerator vcacheoptimizer vfetchoptimizer
cxx := g++ -O3 -DNDEBUG -march=x86-64-v3 -I$(peer)

.PHONY: all
all: peer check seams.dedup

%.o: $(peer)/%.cpp $(peer)/meshoptimizer.h
	$(cxx) -c $< -o $@
peer: $(src)peer.cpp $(src)mesh.h $(units:=.o)
	$(cxx) $< $(units:=.o) -o $@
corpus: $(src)corpus.cpp $(src)mesh.h $(units:=.o)
	$(cxx) -ffp-contract=off $< $(units:=.o) -o $@
check: $(src)check.cpp $(src)mesh.h
	g++ -O2 $< -o $@
seams.dedup: corpus
	./corpus
	sha256sum -c $(src)corpus.sha256
