src := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
vendor := $(src)third_party
pcre := $(vendor)/pcre2/src
flags := -O3 -DNDEBUG -march=native -I. -I$(pcre) -DHAVE_CONFIG_H -DSUPPORT_PCRE2_8 -DSUPPORT_UNICODE -DSUPPORT_JIT -DPCRE2_CODE_UNIT_WIDTH=8
objects := auto_possess chkdint compile compile_cgroup compile_class context extuni find_bracket jit_compile match match_data newline ord2utf pattern_info script_run string_utils study tables ucd valid_utf xclass
rust := rustc --edition 2021 -C opt-level=3 -C target-cpu=native -L .
lib := $(rust) --crate-type rlib --emit=link,dep-info
features = $(foreach f,$1,--cfg 'feature="$(f)"')
unicode := unicode unicode-age unicode-bool unicode-case unicode-gencat unicode-perl unicode-script unicode-segment

.PHONY: all
all: peer corpus
	./corpus

corpus: $(src)corpus.c
	gcc -O3 $< -o $@

pcre2.h: $(pcre)/pcre2.h.generic
	cp $< $@
config.h: $(pcre)/config.h.generic
	cp $< $@
chartables.c: $(pcre)/pcre2_chartables.c.dist
	cp $< $@
%.o: $(pcre)/pcre2_%.c pcre2.h config.h
	gcc $(flags) -MMD -c $< -o $@
chartables.o: chartables.c pcre2.h config.h
	gcc $(flags) -MMD -c $< -o $@
pcre.o: $(src)pcre.c pcre2.h config.h
	gcc $(flags) -MMD -c $< -o $@
libpcre.a: pcre.o chartables.o $(addsuffix .o,$(objects))
	ar rcs $@ $^

libmemchr.rlib: $(vendor)/memchr/src/lib.rs
	$(lib) --crate-name memchr $(call features,alloc std) $<
libaho_corasick.rlib: $(vendor)/aho-corasick/src/lib.rs libmemchr.rlib
	$(lib) --crate-name aho_corasick $(call features,std perf-literal) --extern memchr=libmemchr.rlib $<
libregex_syntax.rlib: $(vendor)/regex-syntax/src/lib.rs
	$(lib) --crate-name regex_syntax $(call features,std $(unicode)) $<
libregex_automata.rlib: $(vendor)/regex-automata/src/lib.rs libregex_syntax.rlib libaho_corasick.rlib
	$(lib) --crate-name regex_automata $(call features,std alloc syntax perf perf-inline perf-literal perf-literal-substring perf-literal-multisubstring $(unicode) unicode-word-boundary meta nfa nfa-pikevm nfa-thompson nfa-backtrack dfa dfa-build dfa-search dfa-onepass hybrid) --extern memchr=libmemchr.rlib --extern aho_corasick=libaho_corasick.rlib --extern regex_syntax=libregex_syntax.rlib $<

peer: $(src)peer.rs libregex_automata.rlib libpcre.a
	$(rust) --extern regex_automata=libregex_automata.rlib -l static=pcre $< -o $@
