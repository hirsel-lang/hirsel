root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
mawk_url := https://github.com/ThomasDickey/mawk-snapshots/archive/58adc6c13ebb37ca9cc7e3f934b705b2ae12acbb.tar.gz

.PHONY: all check
all: peer mawk

check: peer mawk hirsel
	rm -rf programs && cp -R $(root)programs programs
	sha256sum --quiet -c $(root)programs.sha256
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check | cmp - $(root)answers.txt
	./peer check . | cmp - $(root)answers.txt
	@set -e; for stem in log_agg regex_gsub expr_eval tsv_join window_stats str_build; do \
		cmp "$$stem.hirsel.out" "$$stem.mawk.out"; \
	done
	rm -f *.hirsel.out *.mawk.out

peer: $(root)peer.c
	cc -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -Wall -Wextra $< -o $@

mawk: mawk.tar.gz
	rm -rf mawk-src && mkdir -p mawk-src
	tar -xzf mawk.tar.gz -C mawk-src --strip-components=1
	cd mawk-src && ./configure CC=cc CPPFLAGS="-DNDEBUG" CFLAGS="-O3 -march=x86-64-v3" >/dev/null && $(MAKE) mawk >/dev/null
	cp mawk-src/mawk ./mawk
	rm -rf mawk-src

mawk.tar.gz: $(root)mawk.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(mawk_url)
	sha256sum --quiet -c $<
