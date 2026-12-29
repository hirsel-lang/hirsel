SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
rev := 89f67682bb9ad1eb91868506b9aab32a26922329
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check
peer:
	@{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libbvh.rlib -B
	    sha256sum *.rlib > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc --edition 2021 $(opt) -L dependency=. --extern bvh=libbvh.rlib --extern nalgebra=libnalgebra.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libbvh.rlib:
	@while read -r hash file; do
	    if [[ $$file == package/* ]]; then
	        (cd "$(root)" && echo "$$hash  $$file" | sha256sum --quiet -c -)
	        continue
	    fi
	    if [[ $$file == bvh.tar.gz ]]; then
	        url=https://codeload.github.com/svenstaro/bvh/tar.gz/$(rev)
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
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]* )
	    local opts=( $(opt) )
	    if [[ $$1 == bvh ]]; then src=( bvh-$(rev) ); fi
	    for feature in $$2; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$3; do opts+=( --extern "$$dep=lib$$dep.rlib" ); done
	    local edition
	    edition=$$(awk -F'"' '/^edition = /{print $$2; exit}' "$${src[0]}/Cargo.toml")
	    shift 3
	    rustc --edition "$${edition:-2015}" --cap-lints allow -L dependency=. --crate-name "$$name" \
	        --crate-type rlib "$${opts[@]}" "$$@" "$${src[0]}/src/lib.rs" -o "lib$$name.rlib"
	}
	lib num-traits std '' --cfg has_total_cmp
	lib num-integer std num_traits
	lib num-rational std 'num_integer num_traits'
	lib num-complex std num_traits
	lib approx std num_traits
	lib bytemuck '' ''
	lib safe_arch bytemuck bytemuck
	lib wide std 'safe_arch bytemuck'
	lib simba 'std wide' 'approx num_traits num_complex wide'
	lib typenum '' ''
	lib rawpointer '' ''
	lib matrixmultiply std rawpointer
	lib nalgebra 'std alloc matrixmultiply' 'approx matrixmultiply num_complex num_rational num_traits simba typenum'
	lib bvh 'std simd' 'num_traits nalgebra wide'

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
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tcache_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in build coherent incoherent all range; do
	    for pair in {0..5}; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u,cache-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            values=()
	            for event in instructions cycles branches branch-misses cache-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3==e {print $$1}' "$$file.csv")" )
	            done
	            IFS='"' read -r _ _ _ name _ _ units _ _ digest _ _ ns < "$$file.json"
	            units=$${units//[^0-9]/}
	            ns=$${ns//[^0-9]/}
	            [[ $$name == "$$op" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -F -A2 "\"/op\": \"$$op\"" "$(root)workload.json" > "$$file.expect"
	            grep -Fq "\"/units\": $$units," "$$file.expect"
	            grep -Fq "\"/digest\": \"$$digest\"" "$$file.expect"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
