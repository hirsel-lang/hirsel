root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
peer := $(root)third_party/croaring
sources := $(wildcard $(peer)/src/*.c $(peer)/src/containers/*.c)
croaring: $(root)peer.c $(sources)
	gcc -O3 -DNDEBUG -I$(peer)/include -I$(peer)/src $^ -o $@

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
