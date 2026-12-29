SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto

LIBARCHIVE_SRCS := \
	libarchive/archive_read.c \
	libarchive/archive_read_open_memory.c \
	libarchive/archive_read_support_format_ar.c \
	libarchive/archive_read_support_filter_none.c \
	libarchive/archive_write.c \
	libarchive/archive_write_open_memory.c \
	libarchive/archive_write_set_format_ar.c \
	libarchive/archive_write_add_filter_none.c \
	libarchive/archive_entry.c \
	libarchive/archive_string.c \
	libarchive/archive_string_sprintf.c \
	libarchive/archive_util.c \
	libarchive/archive_virtual.c \
	libarchive/archive_check_magic.c \
	libarchive/archive_options.c \
	libarchive/archive_acl.c \
	libarchive/archive_entry_xattr.c \
	libarchive/archive_entry_sparse.c

.PHONY: corpus check measure
peer: $(root)peer.c $(root)Makefile $(root)sources/SHA256SUMS $(root)sources/libarchive-3.8.12-ar.tar.gz
	@(cd "$(root)sources" && sha256sum --quiet -c SHA256SUMS)
	rm -rf build
	mkdir -p build
	tar -xzf "$(root)sources/libarchive-3.8.12-ar.tar.gz" -C build
	cat > build/config.h <<'EOF'
	#ifndef LIBARCHIVE_CONFIG_H
	#define LIBARCHIVE_CONFIG_H
	#define __LIBARCHIVE_BUILD 1
	#define _GNU_SOURCE 1
	#define HAVE_CTYPE_H 1
	#define HAVE_ERRNO_H 1
	#define HAVE_FCNTL_H 1
	#define HAVE_INTTYPES_H 1
	#define HAVE_LIMITS_H 1
	#define HAVE_LOCALE_H 1
	#define HAVE_STDARG_H 1
	#define HAVE_STDINT_H 1
	#define HAVE_STDLIB_H 1
	#define HAVE_STRING_H 1
	#define HAVE_STRINGS_H 1
	#define HAVE_SYS_STAT_H 1
	#define HAVE_SYS_TIME_H 1
	#define HAVE_SYS_TYPES_H 1
	#define HAVE_TIME_H 1
	#define HAVE_UNISTD_H 1
	#define HAVE_WCHAR_H 1
	#define HAVE_WCTYPE_H 1
	#define HAVE_MEMMOVE 1
	#define HAVE_MEMSET 1
	#define HAVE_STRCHR 1
	#define HAVE_STRDUP 1
	#define HAVE_STRERROR 1
	#define HAVE_STRERROR_R 1
	#define HAVE_STRRCHR 1
	#define HAVE_STRLEN 1
	#define HAVE_STRNLEN 1
	#define HAVE_WCSLEN 1
	#define HAVE_WCSNLEN 1
	#define HAVE_NL_LANGINFO 1
	#define HAVE_LANGINFO_H 1
	#define HAVE_MBRTOWC 1
	#define HAVE_WCRTOMB 1
	#define HAVE_WCSTOMBS 1
	#define HAVE_MBSTOWCS 1
	#define HAVE_VSNPRINTF 1
	#define HAVE_SNPRINTF 1
	#define HAVE_LOCALTIME_R 1
	#define HAVE_GMTIME_R 1
	#define HAVE_EILSEQ 1
	#define HAVE_INTMAX_T 1
	#define HAVE_UINTMAX_T 1
	#define HAVE_LONG_LONG_INT 1
	#define HAVE_UNSIGNED_LONG_LONG_INT 1
	#define HAVE_DECL_SIZE_MAX 1
	#define HAVE_DECL_SSIZE_MAX 1
	#define HAVE_DECL_UINT32_MAX 1
	#define HAVE_DECL_INT32_MAX 1
	#define HAVE_DECL_INT32_MIN 1
	#define HAVE_DECL_UINT64_MAX 1
	#define HAVE_DECL_INT64_MAX 1
	#define HAVE_DECL_INT64_MIN 1
	#define HAVE_DECL_UINTMAX_MAX 1
	#define HAVE_DECL_INTMAX_MAX 1
	#define HAVE_DECL_INTMAX_MIN 1
	#define SIZEOF_WCHAR_T 4
	#define SIZEOF_INT 4
	#define SIZEOF_LONG 8
	#endif
	EOF
	clang $(flags) -DHAVE_CONFIG_H -Ibuild -Ibuild/libarchive \
	    "$(root)peer.c" $(addprefix build/,$(LIBARCHIVE_SRCS)) -o $@

corpus: peer
	@./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	@./peer . check
	./hirsel check
	./peer . read-back
	cmp peer.manifest hirsel.dir.manifest
	cmp peer.manifest hirsel.read.manifest
	cmp peer.manifest cross_peer.manifest
	cmp peer.manifest cross_hirsel.manifest
	diff -u <(cut -f1,2 "$(root)verdicts.tsv") peer.verdicts
	diff -u <(cut -f1,3 "$(root)verdicts.tsv") hirsel.verdicts
	sha256sum --quiet -c "$(root)answers.sha256"
	ar t gnu0_hirsel.a > ar_gnu0.names
	cmp gnu0.names ar_gnu0.names
	ar p gnu0_hirsel.a "$$(cat gnu0.target)" > ar_gnu0.target.bin
	cmp gnu0.target.bin ar_gnu0.target.bin

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	for f in results/perf.ctl results/perf.ack; do test -p "$$f" || mkfifo "$$f"; done
	printf 'op\tpair\torder\tengine\tns\tinstructions\tcycles\tbranch_misses\n' > results/samples.tsv
	for op in index lookup-one extract write-gnu write-bsd; do
	    for pair in 1 2 3 4 5 6; do
	        engines=(hirsel libarchive)
	        if (( pair % 2 == 0 )); then engines=(libarchive hirsel); fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}
	            cmd=(./hirsel)
	            if [[ $$exe == libarchive ]]; then cmd=(./peer .); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branch-misses:u -- taskset -c "$(CPU)" \
	                "$${cmd[@]}" "$$op" results > "$$file.json"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then cmp results/hirsel.check results/libarchive.check; fi
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=()
	            for event in instructions cycles branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[0-9]+,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$$op" "$$pair" "$$i" "$$exe" "$$ns" "$${counts[@]}" >> results/samples.tsv
	        done
	    done
	done
	for pair in 1 2 3 4 5 6; do
	    file=results/lookup-all-$$pair-hirsel
	    taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	        --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	        -o "$$file.csv" -e instructions:u,cycles:u,branch-misses:u -- taskset -c "$(CPU)" \
	        ./hirsel lookup-all results > "$$file.json"
	    ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	    counts=()
	    for event in instructions cycles branch-misses; do
	        grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	        grep -Eq "^[0-9]+,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	        counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	    done
	    printf 'lookup-all\t%s\t0\thirsel\t%s\t%s\t%s\t%s\n' "$$pair" "$$ns" "$${counts[@]}" >> results/samples.tsv
	done
