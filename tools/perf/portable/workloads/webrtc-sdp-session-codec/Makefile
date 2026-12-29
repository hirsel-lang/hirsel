SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:

root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/webrtc-sdp-session-codec
crate := webrtc-sdp-0.3.18.crate
rev := b971e44fe326107549bf522f8797c893d0f9e1b1
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check audit

peer: $(root)Cargo.toml $(root)Cargo.lock $(root)peer.rs $(root)crates.sha256 $(root)Makefile
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	cp "$(root)Cargo.toml" "$(root)Cargo.lock" "$(root)peer.rs" .
	if [[ ! -f $(crate) ]] || ! sha256sum --status -c "$(root)crates.sha256"; then
	    cp "$$HOME"/.cargo/registry/cache/index.*/$(crate) . 2>/dev/null || \
	        curl -fsSL --retry 3 --retry-all-errors -o $(crate) \
	            "https://static.crates.io/crates/webrtc-sdp/$(crate)"
	    sha256sum --quiet -c "$(root)crates.sha256"
	fi
	tar xOf $(crate) webrtc-sdp-0.3.18/.cargo_vcs_info.json | grep -q "$(rev)"
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)Cargo.toml"; sha256sum < "$(root)Cargo.lock"; sha256sum < "$(root)peer.rs"; sha256sum $(crate); rustc -Vv; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build -j4 --release --locked --bin webrtc_sdp_session_codec_peer
	cp target/release/webrtc_sdp_session_codec_peer peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

check: peer
	@set -e
	rm -f $(addsuffix .hirsel,$(addprefix $(setup)/,compact simulcast8 simulcast16 answer)) $(addsuffix .peer,$(addprefix $(setup)/,compact simulcast8 simulcast16 answer))
	@for row in compact simulcast8 simulcast16 answer malformed-port malformed-mid malformed-ext malformed-version; do test -s $(setup)/$$row.sdp; done
	@for row in compact simulcast8 simulcast16 answer; do \
		./hirsel-bin oracle $$row.sdp $$row.hirsel; \
		./peer oracle $$row.sdp $$row.peer; \
		h=$$(./peer normalize $$row.hirsel); \
		p=$$(./peer normalize $$row.peer); \
		test "$$h" = "$$p" || { echo "projection mismatch $$row $$h $$p"; exit 1; }; \
	done
	@for row in malformed-port malformed-mid malformed-ext malformed-version; do \
		h=$$(./hirsel-bin refuse $$row.sdp | sed -n 's/.*"rejected":\([0-9]*\).*/\1/p'); \
		p=$$(./peer refuse $$row.sdp $$row.sdp | sed -n 's/.*"rejected":\([0-9]*\).*/\1/p'); \
		pe=10000; test "$$row" = malformed-mid && pe=0; \
		test "$$h" = 10000 -a "$$p" = "$$pe" || { echo "refusal mismatch $$row $$h $$p expected-peer=$$pe"; exit 1; }; \
	done

audit: peer
	@h=$$(./hirsel-bin audit-malformed malformed-all.bin); p=$$(./peer audit malformed-all.bin); \
	test "$$h" = 'cases=256 rejected=256 classes=[32, 32, 32, 32, 32, 32, 32, 32]' || { echo "hirsel audit $$h"; exit 1; }; \
	test "$$p" = 'cases=256 rejected=192 classes=[32, 32, 32, 32, 32, 32, 0, 0]' || { echo "peer audit $$p"; exit 1; }; \
	echo "malformed-audit cases=256 hirsel-rejected=256 peer-rejected=192 classes6-7-peer-accepted=64"
