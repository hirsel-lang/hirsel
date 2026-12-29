SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -O3 -DNDEBUG -march=x86-64-v3 -DSQLITE_THREADSAFE=0 -DSQLITE_OMIT_LOAD_EXTENSION
url := https://www.sqlite.org/2026/sqlite-amalgamation-3540100.zip
sha := 0a9c8e34352dad46006aa82836d5383bff9dc6bc9ce5a60553c05aa30e6ad1f9

.PHONY: all check
all: peer fixture.db schedule.tsv

sqlite.zip:
	curl -fsSL --retry 3 $(url) -o $@.tmp
	echo '$(sha)  $@.tmp' | sha256sum --quiet -c -
	mv $@.tmp $@

sqlite3.o: sqlite.zip
	echo '$(sha)  $<' | sha256sum --quiet -c -
	cmake -E tar xf $<
	cp sqlite-amalgamation-3540100/sqlite3.[ch] .
	$(CC) $(flags) -c sqlite3.c -o $@

peer: $(root)peer.c sqlite3.o
	$(CC) $(flags) -I. $^ -lcrypto -o $@

fixture.db: $(root)fixture.c sqlite3.o
	$(CC) $(flags) -I. $^ -o generate
	rm -f fixture.tmp fixture.tmp-journal
	./generate
	chmod 444 fixture.tmp
	mv -f fixture.tmp $@

schedule.tsv: $(root)schedule.tsv
	cp $< $@

check: all hirsel
	sha256sum --quiet -c $(root)corpus.sha256
	./peer check . > peer.answers
	./hirsel check > hirsel.answers
	cmp peer.answers $(root)answers.txt
	cmp hirsel.answers peer.answers
