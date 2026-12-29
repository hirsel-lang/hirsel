SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/xlsx-streaming-sheet-read
rev := 9022e357094bf006bb6f66ea040ba362c52c95ce
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer libraries check
peer:
	@cd "$(root)" && grep "  package/" sources.sha256 | sha256sum --quiet -c -
	cd "$(CURDIR)"
	if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libraries
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc $(flags) -L dependency=. --extern calamine=libcalamine.rlib --extern zip=libzip.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == package/* ]]; then continue; fi
	    if [[ $$file == calamine.tar.gz ]]; then
	        url=https://codeload.github.com/tafia/calamine/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2>/dev/null; then
	        curl -fsSL --retry 3 --retry-all-errors "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	export RUSTC=rustc HOST=x86_64-unknown-linux-gnu
	lib() {
	    local entry=src/lib.rs src=$$1 edition=$$2 name=$${1%-*} feature dep
	    if [[ $$name == fnv ]]; then entry=lib.rs; fi
	    name=$${name//-/_}
	    local opts=() kind=rlib ext=rlib build=build.rs
	    local codegen=(-C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 -C embed-bitcode=yes)
	    export CARGO_PKG_VERSION=$${src##*-}
	    export CARGO_PKG_VERSION_PATCH=$${CARGO_PKG_VERSION##*.}
	    case $$name in
	        rustversion|zeroize_derive|multiversion_no_op)
	            kind=proc-macro
	            ext=so
	            opts+=(--extern proc_macro)
	            codegen=()
	            ;;
	        proc_macro2|quote|syn|unicode_ident) codegen=() ;;
	    esac
	    case $$name in
	        rustversion|serde|serde_core)
	            export OUT_DIR="$$PWD/$$name-out"
	            mkdir -p "$$OUT_DIR"
	            if [[ $$name == rustversion ]]; then build=build/build.rs; fi
	            rustc --edition "$$edition" "$$src/$$build" -o "$$OUT_DIR/build"
	            "$$OUT_DIR/build" > "$$OUT_DIR/log"
	            ;;
	    esac
	    for feature in $$3; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$4; do
	        if [[ -f lib$$dep.so ]]; then opts+=( --extern "$$dep=lib$$dep.so" );
	        else opts+=( --extern "$$dep=lib$$dep.rlib" ); fi
	    done
	    shift 4
	    rustc --edition "$$edition" --cap-lints allow -L dependency=. --crate-name "$$name" --crate-type "$$kind" "$${codegen[@]}" "$${opts[@]}" "$$@" "$$src/$$entry" -o "lib$$name.$$ext"
	}
	lib fast-float2-0.2.4 2018 'default std' ''
	lib core_detect-1.0.0 2018 'default' ''
	lib simdutf8-0.1.5 2018 'aarch64_neon public_imp' ''
	lib multiversion_no_op-1.0.0 2021 '' ''
	lib scopeguard-1.2.0 2015 '' ''
	lib cfg-if-1.0.5 2018 '' ''
	lib encoding_rs-0.8.44 2024 'alloc default' 'core_detect simdutf8 multiversion_no_op scopeguard cfg_if'
	lib codepage-0.1.3 2015 '' 'encoding_rs'
	lib debug_unsafe-0.1.4 2021 '' ''
	lib rustversion-1.0.23 2018 '' ''
	lib atoi_simd-0.18.1 2021 'default std' 'debug_unsafe rustversion'
	lib zlib-rs-0.6.10 2021 'rust-allocator' ''
	lib flate2-1.2.0 2018 'any_impl any_zlib zlib-rs' 'zlib_rs'
	lib memchr-2.8.4 2021 'alloc default std' ''
	lib constant_time_eq-0.6.2 2021 'default std' '' --cfg inline_asm_is_stable
	lib crc32fast-1.5.6 2021 'default std' 'cfg_if' --cfg stable_arm_crc32_intrinsics --cfg stable_vpclmulqdq
	lib typed-path-0.13.0 2021 '' ''
	lib libc-0.2.192 2021 'default std' '' --cfg linux_time_bits64
	lib unicode-ident-1.0.27 2021 '' ''
	lib proc-macro2-1.0.113 2021 'default proc-macro' 'unicode_ident' --cfg wrap_proc_macro --cfg proc_macro_span_location --cfg proc_macro_span_file
	lib quote-1.0.47 2021 'default proc-macro' 'proc_macro2'
	lib syn-2.0.119 2021 'clone-impls default derive extra-traits full parsing printing proc-macro visit' 'quote proc_macro2 unicode_ident'
	lib zeroize_derive-1.5.0 2024 '' 'quote syn proc_macro2'
	lib zeroize-1.9.2 2024 'alloc default derive zeroize_derive' 'zeroize_derive'
	lib getrandom-0.4.4 2024 '' 'libc cfg_if'
	lib equivalent-1.0.3 2015 '' ''
	lib hashbrown-0.17.2 2024 '' ''
	lib indexmap-2.15.0 2024 'default std' 'equivalent hashbrown'
	lib bumpalo-3.20.4 2021 'default' ''
	lib simd-adler32-0.3.10 2018 'std' ''
	lib log-0.4.35 2021 '' ''
	lib zopfli-0.8.4 2021 'default gzip std zlib' 'bumpalo crc32fast simd_adler32 log'
	lib zip-9.10.1 2024 '_deflate-any deflate deflate-flate2 deflate-flate2-zlib-rs deflate-zopfli' 'flate2 memchr constant_time_eq crc32fast typed_path libc zeroize getrandom indexmap zopfli'
	lib quick-xml-0.42.0 2024 'default encoding encoding_rs' 'memchr encoding_rs'
	lib fnv-1.0.7 2015 'default std' ''
	lib web-time-1.1.0 2021 '' ''
	lib uuid-1.30.0 2021 'default std' ''
	lib cfb-0.17.0 2018 '' 'fnv web_time uuid'
	lib serde_core-1.0.230 2021 'result std' ''
	lib serde-1.0.230 2021 'default std' 'serde_core' --cfg if_docsrs_then_no_serde_core
	lib byteorder-1.5.1 2021 'default std' ''
	lib calamine-$(rev) 2021 'default' 'fast_float2 codepage atoi_simd zip log quick_xml cfb serde encoding_rs byteorder'

check: peer hirsel
	./peer . generate
	./peer . verify
	sha256sum --quiet -c "$(root)answers.txt"
	./hirsel verify
	for id in {0..15}; do cmp "grid-$$id.bin" "hirsel-grid-$$id.bin"; done
	cmp rejected.bin hirsel-rejected.bin

CPU ?= 6
events := instructions:u,cycles:u,branches:u,branch-misses:u
.PHONY: measure
measure: check
	@export LC_ALL=C
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for op in open numeric strings; do
	    for pair in 0 1 2 3 4 5; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e $(events) -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
