SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := 1c77e8b456828535ed7e71284cd43a14c5d9c237
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check measure
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libyrs.rlib -B
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc --edition 2021 $(opt) -L dependency=. --extern yrs=libyrs.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libyrs.rlib:
	@while read -r hash file; do
	    if [[ $$file == y-crdt.tar.gz ]]; then
	        url=https://codeload.github.com/y-crdt/y-crdt/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if [[ ! -f $$file ]] || ! echo "$$hash  $$file" | sha256sum --status -c -; then
	        curl -fsSL --retry 3 "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	mkdir -p out_dirs
	gen_out() {
	    local name=$$1 script=$$2 ver=$$3 src=( "$$1"-[0-9]* )
	    local dir="$$PWD/out_dirs/$$name"
	    mkdir -p "$$dir"
	    local major=$${ver%%.*} rest=$${ver#*.}
	    local minor=$${rest%%.*} patch=$${rest#*.}
	    rustc --edition 2021 --cap-lints allow "$${src[0]}/$$script" -o "$$dir/build_script"
	    OUT_DIR="$$dir" RUSTC=rustc TARGET=x86_64-unknown-linux-gnu HOST=x86_64-unknown-linux-gnu \
	        CARGO_CFG_TARGET_ARCH=x86_64 CARGO_CFG_TARGET_POINTER_WIDTH=64 \
	        CARGO_MANIFEST_DIR="$$PWD/$${src[0]}" CARGO_PKG_VERSION="$$ver" \
	        CARGO_PKG_VERSION_MAJOR="$$major" CARGO_PKG_VERSION_MINOR="$$minor" \
	        CARGO_PKG_VERSION_PATCH="$$patch" "$$dir/build_script" > "$$dir/build.out"
	}
	lib() {
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]* ) kind=rlib ext=rlib
	    local opts=( $(opt) )
	    if [[ $$1 == yrs ]]; then src=( y-crdt-$(rev)/yrs ); fi
	    if [[ $$5 == macro ]]; then kind=proc-macro; ext=so; opts=( --extern proc_macro ); fi
	    if [[ $$5 == host ]]; then opts=(); fi
	    for feature in $$3; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$4; do
	        if [[ -f lib$$dep.so ]]; then opts+=( --extern "$$dep=lib$$dep.so" )
	        else opts+=( --extern "$$dep=lib$$dep.rlib" ); fi
	    done
	    local edition=$$2 path=src/lib.rs
	    local out_dir="$$PWD/out_dirs/$$1"
	    local ver=$${src[0]##*-}
	    if [[ $$1 == yrs ]]; then ver=0.28.2; fi
	    local major=$${ver%%.*} rest=$${ver#*.}
	    local minor=$${rest%%.*} patch=$${rest#*.}
	    shift 5
	    OUT_DIR="$$out_dir" CARGO_MANIFEST_DIR="$$PWD/$${src[0]}" \
	        CARGO_PKG_VERSION="$$ver" CARGO_PKG_VERSION_MAJOR="$$major" \
	        CARGO_PKG_VERSION_MINOR="$$minor" CARGO_PKG_VERSION_PATCH="$$patch" \
	        rustc --edition "$$edition" \
	        --cap-lints allow -L dependency=. --crate-name "$$name" --crate-type "$$kind" \
	        "$${opts[@]}" "$$@" "$${src[0]}/$$path" -o "lib$$name.$$ext"
	}
	gen_out rustversion build/build.rs 1.0.23
	gen_out serde_core build.rs 1.0.230
	gen_out serde build.rs 1.0.230
	gen_out serde_json build.rs 1.0.157
	gen_out thiserror build.rs 2.0.27
	lib rustversion 2018 '' '' macro
	lib arc-swap 2018 '' rustversion target
	lib parking 2018 '' '' target
	lib pin-project-lite 2018 '' '' target
	lib event-listener 2021 'parking std' 'parking pin_project_lite' target
	lib event-listener-strategy 2021 std 'event_listener pin_project_lite' target
	lib async-lock 2021 'default std' 'event_listener event_listener_strategy pin_project_lite' target
	lib unicode-ident 2021 '' '' host
	lib proc-macro2 2021 'default proc-macro' unicode_ident host --cfg wrap_proc_macro --cfg proc_macro_span_location --cfg proc_macro_span_file
	lib quote 2021 'default proc-macro' proc_macro2 host
	lib syn 2021 'clone-impls default derive extra-traits full parsing printing proc-macro visit visit-mut' 'proc_macro2 quote unicode_ident' host
	lib async-trait 2021 '' 'proc_macro2 quote syn' macro
	lib cfg-if 2018 '' '' target
	lib crossbeam-utils 2021 'default std' '' target
	lib hashbrown 2021 raw '' target
	lib scopeguard 2015 '' '' target
	lib lock_api 2021 'atomic_usize default' scopeguard target
	lib once_cell 2021 'alloc default race std' '' target
	lib libc 2021 'default std' '' target --cfg linux_time_bits64
	lib smallvec 2018 'const_generics const_new union' '' target
	lib parking_lot_core 2021 '' 'cfg_if libc smallvec' target
	lib dashmap 2018 '' 'cfg_if crossbeam_utils hashbrown lock_api once_cell parking_lot_core' target
	lib fastrand 2018 'alloc default std' '' target
	lib serde_core 2021 'rc result std' '' target
	lib serde_derive 2021 default 'proc_macro2 quote syn' macro
	lib serde 2021 'default derive rc serde_derive std' 'serde_core serde_derive' target --cfg if_docsrs_then_no_serde_core
	lib itoa 2021 '' '' target
	lib memchr 2021 'alloc std' '' target
	lib zmij 2021 '' '' target
	lib serde_json 2021 'default std' 'itoa memchr serde_core zmij' target --cfg 'fast_arithmetic="64"'
	lib smallstr 2018 union smallvec target
	lib thiserror-impl 2021 '' 'proc_macro2 quote syn unicode_ident' macro
	lib thiserror 2021 'default std' thiserror_impl target
	lib yrs 2018 default 'arc_swap async_lock async_trait dashmap fastrand serde serde_json smallstr smallvec thiserror' target

check: peer hirsel
	./peer . generate
	./peer . verify
	./hirsel verify
	cmp peer.bin hirsel.bin
	sha256sum --quiet -c "$(root)corpus.sha256"

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in sequential remote-apply materialize snapshot-save snapshot-load; do
	    for pair in {0..5}; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            values=()
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3==e {print $$1}' "$$file.csv")" )
	            done
	            IFS='"' read -r _ _ _ name _ _ units _ _ digest _ _ ns < "$$file.json"
	            units=$${units//[^0-9]/}
	            ns=$${ns//[^0-9]/}
	            [[ $$name == "$$op" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -Fq "\"/digest\": \"$$digest\"" "$(root)workload.json"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
