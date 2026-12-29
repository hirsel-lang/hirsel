SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
flags := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
lib := rustc $(flags) --crate-type rlib -C embed-bitcode=yes -L dependency=.
modern := $(lib) --edition 2024
rows := single chunk256 chunk512 hmac stream256 stream512

.PHONY: corpus check measure
peer peer-soft: $(root)peer.rs $(root)Makefile $(root)crates/SHA256SUMS $(wildcard $(root)crates/*.crate)
	@(cd "$(root)crates" && sha256sum --quiet -c SHA256SUMS)
	mkdir -p build
	cd build
	for crate in "$(root)"crates/*.crate; do tar -xf "$$crate"; done
	$(lib) --edition 2018 --crate-name cfg_if cfg-if-1.0.5/src/lib.rs
	$(lib) --edition 2018 --crate-name typenum typenum-1.20.1/src/lib.rs --cfg 'feature="const-generics"'
	$(modern) --crate-name hybrid_array hybrid-array-0.4.16/src/lib.rs --extern typenum=libtypenum.rlib
	$(modern) --crate-name crypto_common crypto-common-0.2.2/src/lib.rs --extern hybrid_array=libhybrid_array.rlib
	$(modern) --crate-name block_buffer block-buffer-0.12.3/src/lib.rs --extern hybrid_array=libhybrid_array.rlib
	$(modern) --crate-name cmov cmov-0.5.4/src/lib.rs
	$(modern) --crate-name ctutils ctutils-0.4.9/src/lib.rs --extern cmov=libcmov.rlib
	rustc --edition 2024 cpufeatures-0.3.2/build.rs -o feature-cfg
	export OUT_DIR="$$PWD"
	CARGO_CFG_TARGET_ARCH=x86_64 RUSTC=rustc ./feature-cfg > /dev/null
	$(modern) --crate-name cpufeatures cpufeatures-0.3.2/src/lib.rs
	$(modern) --crate-name const_oid const-oid-0.10.3/src/lib.rs
	$(modern) --crate-name digest digest-0.11.3/src/lib.rs --extern common=libcrypto_common.rlib \
	    --extern const_oid=libconst_oid.rlib --extern block_buffer=libblock_buffer.rlib --extern ctutils=libctutils.rlib \
	    --cfg 'feature="block-api"' --cfg 'feature="mac"' --cfg 'feature="alloc"' --cfg 'feature="oid"'
	$(modern) --crate-name hmac hmac-0.13.0/src/lib.rs --extern digest=libdigest.rlib
	build_peer() {
	    local bin=$$1
	    shift
	    $(modern) --crate-name sha2 sha2-0.11.3/src/lib.rs --extern digest=libdigest.rlib \
	        --extern cfg_if=libcfg_if.rlib --extern cpufeatures=libcpufeatures.rlib \
	        --cfg 'feature="alloc"' --cfg 'feature="oid"' "$$@"
	    rustc --edition 2021 $(flags) -C lto=fat -L dependency=. --extern sha2=libsha2.rlib \
	        --extern hmac=libhmac.rlib "$(root)peer.rs" -o "../$$bin"
	}
	build_peer peer
	build_peer peer-soft --cfg 'sha2_backend="soft"'

corpus: peer peer-soft
	@./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	@./peer . check
	sha256sum --quiet -c "$(root)answers.sha256"
	for set in short medium long; do mv peer.$$set shipped.$$set; done
	./peer-soft . check
	./hirsel check
	for set in short medium long; do
	    cmp peer.$$set shipped.$$set
	    cmp peer.$$set hirsel.$$set
	done

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	for f in results/perf.ctl results/perf.ack; do test -p "$$f" || mkfifo "$$f"; done
	printf 'op\tpair\torder\tengine\tns\tinstructions\tcycles\n' > results/samples.tsv
	for op in $(rows); do
	    engines=(hirsel peer peer-soft)
	    for pair in 1 2 3 4 5 6; do
	        for i in 0 1 2; do
	            exe=$${engines[$$(( (pair - 1 + i) % 3 ))]}
	            cmd=(./hirsel)
	            if [[ $$exe != hirsel ]]; then cmd=("./$$exe" .); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u -- taskset -c "$(CPU)" \
	                "$${cmd[@]}" "$$op" results > "$$file.json"
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 2 )); then
	                cmp results/hirsel.check results/peer.check
	                cmp results/hirsel.check results/peer-soft.check
	            fi
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=()
	            for event in instructions cycles; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$$op" "$$pair" "$$i" "$$exe" "$$ns" "$${counts[@]}" >> results/samples.tsv
	        done
	    done
	done
