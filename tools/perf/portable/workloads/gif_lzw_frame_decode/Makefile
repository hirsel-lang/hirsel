SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := a0127e2acbef333398414bb61d097c19c1b09d8a
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
lib := rustc $(opt) --cap-lints allow --crate-type rlib -L dependency=. --cfg 'feature="std"'
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check measure
peer:
	@( cd "$(root)"; sha256sum Makefile sources.sha256 peer.rs corpus.rs; rustc -Vv ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	while read -r hash file; do
	    case $$file in
	        image-gif*) url=https://codeload.github.com/image-rs/image-gif/tar.gz/$(rev) ;;
	        *) url=https://static.crates.io/crates/weezl/$$file ;;
	    esac
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2> /dev/null; then
	        curl -fsSL --retry 3 "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	$(lib) --edition 2018 --crate-name weezl --cfg 'feature="alloc"' weezl-0.1.12/src/lib.rs
	$(lib) --edition 2021 --crate-name gif --extern weezl=libweezl.rlib image-gif-$(rev)/src/lib.rs
	rustc --edition 2021 $(opt) -L dependency=. --extern gif=libgif.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./peer . generate > corpus.txt
	./peer . verify 2> refusals.txt
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel verify
	cmp peer.verdicts hirsel.verdicts

# Each pair runs Hirsel then image-gif. Pair 0 warms up.
measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tpixels\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tcrc\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in still interlaced animated; do
	    for pair in {0..5}; do
	        for exe in hirsel image-gif; do
	            cmd=( ./hirsel )
	            if [[ $$exe == image-gif ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(cat /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            values=()
	            for event in $$events; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
	            done
	            IFS=':,}' read -r _ name _ pixels _ crc _ ns _ < "$$file.json"
	            [[ $$name == "\"$$op\"" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            grep -Eq "\"/pixels\": $$pixels,$$" "$(root)workload.json"
	            grep -Eq "\"/crc\": $$crc$$" "$(root)workload.json"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$pixels" "$${values[@]}" "$$ns" "$$crc" >> results/measurements.tsv
	        done
	    done
	done
