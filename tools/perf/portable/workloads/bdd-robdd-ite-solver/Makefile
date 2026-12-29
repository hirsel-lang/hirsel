SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := 1edfce7d7e78282500f6ea2cce885672135d2297
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" liboxidd.rlib -B
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc --edition 2024 $(opt) -L dependency=. --extern oxidd=liboxidd.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

liboxidd.rlib:
	@while read -r hash file; do
	    if [[ $$file == oxidd.tar.gz ]]; then
	        url=https://codeload.github.com/OxiDD/oxidd/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if [[ ! -f $$file ]] || ! echo "$$hash  $$file" | sha256sum --status -c -; then
	        curl -fsSL --retry 3 "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	lib() {
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]* ) kind=rlib ext=rlib
	    local opts=( $(opt) )
	    if [[ -d oxidd-$(rev)/crates/$$1 ]]; then src=( oxidd-$(rev)/crates/$$1 ); fi
	    if [[ $$5 == macro ]]; then kind=proc-macro; ext=so; opts=( --extern proc_macro ); fi
	    if [[ $$5 == host ]]; then opts=(); fi
	    for feature in $$3; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$4; do
	        if [[ -f lib$$dep.so ]]; then opts+=( --extern "$$dep=lib$$dep.so" )
	        else opts+=( --extern "$$dep=lib$$dep.rlib" ); fi
	    done
	    local edition=$$2 path=src/lib.rs
	    if [[ $$name == document_features ]]; then path=lib.rs; fi
	    shift 5
	    CARGO_MANIFEST_DIR="$$PWD/$${src[0]}" rustc --edition "$$edition" --cap-lints allow \
	        -L dependency=. --crate-name "$$name" --crate-type "$$kind" "$${opts[@]}" "$$@" \
	        "$${src[0]}/$$path" -o "lib$$name.$$ext"
	}
	lib unicode-ident 2021 '' '' host
	lib proc-macro2 2021 proc-macro unicode_ident host --cfg wrap_proc_macro
	lib quote 2021 proc-macro proc_macro2 host
	lib syn 2021 'clone-impls derive extra-traits full parsing printing proc-macro' 'proc_macro2 quote unicode_ident' host
	lib derive-where 2021 '' 'syn quote proc_macro2' macro
	lib proc-macro-error-attr 2018 '' 'quote proc_macro2' macro
	lib proc-macro-error 2018 '' 'proc_macro_error_attr quote proc_macro2' host --extern proc_macro --cfg use_fallback
	lib oxidd-derive 2024 '' 'syn quote proc_macro2 proc_macro_error' macro
	lib litrs 2021 '' '' host
	lib document-features 2018 default litrs macro
	lib allocator-api2 2018 alloc '' target
	lib cfg-if 2018 '' '' target
	lib libc 2021 std '' target
	lib sptr 2018 '' '' target
	lib hugealloc 2021 '' 'allocator_api2 libc sptr' target
	lib linear-hashtbl 2021 allocator-api2 allocator_api2 target
	lib scopeguard 2015 '' '' target
	lib lock_api 2021 atomic_usize scopeguard target
	lib smallvec 2018 '' '' target
	lib parking_lot_core 2021 '' 'cfg_if libc smallvec' target
	lib parking_lot 2021 '' 'lock_api parking_lot_core' target
	lib crossbeam-utils 2021 std '' target
	lib crossbeam-epoch 2021 'std alloc' crossbeam_utils target
	lib crossbeam-deque 2021 std 'crossbeam_epoch crossbeam_utils' target
	lib rayon-core 2021 '' 'crossbeam_deque crossbeam_utils' target
	lib either 2021 '' '' target
	lib rayon 2021 '' 'either rayon_core' target
	lib fixedbitset 2021 std '' target
	lib rustc-hash 2015 std '' target
	lib nanorand 2021 wyrand '' target
	lib static_assertions 2015 '' '' target
	lib num-modular 2018 '' '' target
	lib dashu-base 2021 '' num_modular target
	lib dashu-int 2021 '' 'cfg_if dashu_base num_modular static_assertions' target
	lib oxidd-core 2024 '' 'dashu_int nanorand' target
	lib oxidd-dump 2024 '' 'document_features oxidd_core oxidd_derive' target
	lib oxidd-cache 2024 'direct hugealloc' 'allocator_api2 document_features hugealloc oxidd_core parking_lot' target
	lib oxidd-manager-index 2024 hugealloc 'allocator_api2 crossbeam_utils derive_where fixedbitset hugealloc linear_hashtbl oxidd_core parking_lot rayon rustc_hash scopeguard' target
	lib oxidd-rules-bdd 2024 simple 'document_features fixedbitset oxidd_core oxidd_derive oxidd_dump' target
	lib oxidd 2024 'bdd manager-index apply-cache-direct-mapped' 'cfg_if derive_where document_features oxidd_cache oxidd_core oxidd_derive oxidd_dump oxidd_manager_index oxidd_rules_bdd rustc_hash' target

check: peer hirsel
	./peer . generate
	./peer . verify
	./hirsel verify
	cmp peer.bin hirsel.bin
	sha256sum --quiet -c "$(root)corpus.sha256"

.PHONY: measure
measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in ite prove example; do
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
