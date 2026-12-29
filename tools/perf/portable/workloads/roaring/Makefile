root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
peer := $(root)third_party/croaring
sources := $(wildcard $(peer)/src/*.c $(peer)/src/containers/*.c)
croaring: $(root)peer.c $(sources)
	gcc -O3 -DNDEBUG -I$(peer)/include -I$(peer)/src $^ -o $@

# Two sets over sixteen chunks: a value joins both, the first or the second set with chance 1/rate each.
draw = awk -v rate=$(1) 'BEGIN { x = 1; for (v = 0; v < 1048576; ++v) { x = x * 16807 % 2147483647; k = x % rate; \
	if (k < 2) print v > "$(2).1"; if (k == 0 || k == 2) print v > "$(2).2" } }'

.PHONY: samples
samples: croaring
	./croaring prepare census-income $(root)samples/census-income.csv1.txt $(root)samples/census-income.csv2.txt
	./croaring prepare census-income_srt $(root)samples/census-income_srt.csv39.txt $(root)samples/census-income_srt.csv40.txt
	./croaring prepare weather_sept_85 $(root)samples/weather_sept_85.csv64.txt $(root)samples/weather_sept_85.csv65.txt
	./croaring prepare weather_sept_85_srt $(root)samples/weather_sept_85_srt.csv90.txt $(root)samples/weather_sept_85_srt.csv91.txt
	: > empty
	seq 50000 2 80000 > dense
	seq 65000 67000 > runs
	printf '%s\n' 1 65535 65536 65537 4294967295 > sparse
	./croaring prepare shapes empty dense runs sparse empty
	$(call draw,64,arrays)
	./croaring prepare arrays arrays.1 arrays.2
	$(call draw,16,bitmaps)
	./croaring prepare bitmaps bitmaps.1 bitmaps.2
	for i in 1 2; do awk '{ c = int($$1 / 65536) } c % 5 != 1 && c % 7 != 3' bitmaps.$$i > gaps.$$i; done
	./croaring prepare gaps gaps.1 gaps.2
	awk 'BEGIN { x = 1; for (v = 0; v < 1048576; ++v) { x = x * 16807 % 2147483647; on = x % 128 ? on : !on; \
		if (on) { print v > "spans.1"; print v + 64 > "spans.2" } } }'
	./croaring prepare spans spans.1 spans.2
