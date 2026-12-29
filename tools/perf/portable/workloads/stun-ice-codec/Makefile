SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/stun-ice-codec
inputs := Cargo.toml Cargo.lock peer.rs corpus.rs
crate := is-0.10.0
rev := 8e7104267b8c8c85706cb4af2db6a7086840db54

.PHONY: peer build check
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    cp "$(cache)/peer" "$(cache)/peer-crc-const" "$(cache)/corpus" .; \
	fi

build:
	cp -p $(addprefix $(root),$(inputs)) .
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	cache_dir="$$(dirname "$$(ls "$$HOME"/.cargo/registry/cache/index.*/$(crate).crate | head -n 1)")" && \
	    (cd "$$cache_dir" && sha256sum --quiet -c "$(root)crates.sha256" --ignore-missing && \
	     tar xOf $(crate).crate $(crate)/.cargo_vcs_info.json | grep -q $(rev)) && \
	    rm -rf is_const_crc && \
	    tar xzf "$$cache_dir/$(crate).crate" && \
	    mv $(crate) is_const_crc
	python3 -c 'p="is_const_crc/src/stun.rs"; s=open(p).read(); o="let crc = Crc::<u32>::new(&CRC_32_ISO_HDLC)"; n="const STUN_CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC); let crc = STUN_CRC"; assert s.count(o)==1; open(p,"w").write(s.replace(o,n,1))'
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bins
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --offline --config 'patch.crates-io.is.path="is_const_crc"' --bin peer --target-dir target_const_crc
	cp -p $(root)Cargo.lock .
	cp target/release/peer peer
	cp target/release/corpus corpus
	cp target_const_crc/release/peer peer-crc-const

check: peer
	./corpus .
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer check .
	./hirsel check
	./peer cross .
	python3 -c 'import json, subprocess; \
	shared=["decode-request","decode-success-v4","decode-success-v6","decode-error","decode-unknown","verify-request","verify-success","write-success","refusals"]; \
	[None for op in shared if (lambda h,p: (h["units"]==p["units"] and h["bytes"]==p["bytes"] and h["digest"]==p["digest"]) or (_ for _ in ()).throw(AssertionError((op,h,p))))(json.loads(subprocess.check_output(["./hirsel",op,"1"])), json.loads(subprocess.check_output(["./peer","str0m-crc",".",op,"1"])))]; \
	hr=json.loads(subprocess.check_output(["./hirsel","write-request","1"])); \
	pr=json.loads(subprocess.check_output(["./peer","str0m",".","write-request","1"])); \
	pc=json.loads(subprocess.check_output(["./peer-crc-const","str0m-crc-const",".","write-request","1"])); \
	assert hr["units"]==pr["units"]==pc["units"] and hr["length_sum"]==pr["length_sum"]==pc["length_sum"] and pr["digest"]==pc["digest"], (hr,pr,pc); \
	ps=json.loads(subprocess.check_output(["./peer","str0m",".","write-success","1"])); \
	psc=json.loads(subprocess.check_output(["./peer-crc-const","str0m-crc-const",".","write-success","1"])); \
	assert ps["digest"]==psc["digest"] and ps["length_sum"]==psc["length_sum"], (ps,psc); \
	print("all cross-engine digests match")'
	rm -f peer.write-ok.bin peer.write-req.bin hirsel.write-req.bin
