root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
moc := $(root)third_party/moc
flags := -O3 -DNDEBUG -fno-strict-aliasing -I"$(moc)"

.PHONY: all
all: peer
	./peer boxes boxes.scene
	./peer grid boxes.scene boxes.corpus
	./peer grid "$(root)recorded.scene" recorded.corpus
	@set -e; for corpus in boxes recorded; do for mode in frame query; do \
		./peer gold avx2 $$mode $$corpus.corpus $$corpus-$$mode.gold; \
	done; ./peer safety $$corpus.corpus $$corpus-frame.gold 0.01; done

peer: avx2.o sse41.o
	g++ $(flags) "$(root)peer.cpp" $^ -o $@

avx2.o:
	g++ $(flags) -mavx2 -mfma -msse4.1 -c "$(moc)/MaskedOcclusionCullingAVX2.cpp" -o $@

sse41.o:
	g++ $(flags) -msse4.1 -c "$(moc)/MaskedOcclusionCulling.cpp" -o $@
