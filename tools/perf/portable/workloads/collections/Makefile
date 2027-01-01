SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:

source := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
store := $(if $(wildcard vendor),--package-store vendor)
export HIRSEL_CACHE_DIR := $(HOME)/.cache/hirsel

.PHONY: check
check:
	"$(HIRSEL)" build portable/workloads/collections/hirsel --release --frozen \
	    $(store) --target-cpu x86-64-v3 \
	    --grant Args --grant Clock --grant Stdout --dir "$(SETUP)" -o "$(SETUP)/collections"
	rustc --edition 2021 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 \
	    "$(source)peer.rs" -o "$(SETUP)/rust"
	cd "$(SETUP)"
	mkdir -p oracle
	check_full() {
	    local row=$$1 want=$$2
	    shift 2
	    local engine out got ext
	    for engine in collections rust; do
	        out=$$("./$$engine" dump "$$row" "oracle/$$engine.bin" "$$@")
	        got=$$(sed -n 's/.*"sha256":"\([0-9a-f]*\)".*/\1/p' <<<"$$out")
	        ext=$$(sha256sum "oracle/$$engine.bin" | awk '{print $$1}')
	        [[ -n $$got && $$got == "$$ext" && ( $$want == - || $$got == "$$want" ) ]] || {
	            printf 'oracle mismatch for %s/%s: want=%s got=%s ext=%s\n' "$$engine" "$$row" "$$want" "$$got" "$$ext" >&2
	            exit 1
	        }
	    done
	    cmp oracle/collections.bin oracle/rust.bin
	}
	check_full list-write-fixed c2637a2875cc281298e7b0e0205d19eba809047081d29c0ac9260b0f19c53955
	check_full list-write-dynamic d0c72e6744112f2a40083f92bebc1123991af09e3f48088ddb22bb6607352578 4099 4096 1
	check_full list-push-fixed 837ab243dd16210af372d50453c02cca6cd7fbdaf656d17ef378bb6f446ee0d8
	check_full list-push-dynamic 03cbb370d56c50fe17148dd29a7d27d1c46040541f8b3eba2a75cd2a035f3829 2051 1536
	check_full list-push-pop-fixed 6271bed3e9ae9c085645a449b4867be205db00294f2179e04504927cb5c8334a
	check_full list-push-pop-dynamic f4b2aab2e9286157a64835f451efa13daf5fa042f65d33b01a8f594562ed2d02 1031 1536
	check_full bytes-append-fixed e830f7350c98edcc307e2402cba2e975e758995b5f95271a3890d4f81bb6c191
	check_full bytes-append-dynamic 2bdee4ab190a8ba7117ad0de8818d76eb46f668a32d1e425324f5713b6a34489 257 1536
	check_full consumer-frame-log 56ceae9c02faf3570e0740691db5642403481ab549e2c880fc44275bdb41f438 512 256
	check_full list-write-dynamic - 1 11 3
	check_full list-write-dynamic - 67 17 5
	check_full list-push-dynamic - 63 29
	check_full list-push-pop-dynamic - 3 19
	check_full bytes-append-dynamic - 1 1
	check_full bytes-append-dynamic - 19 31
	check_full consumer-frame-log - 127 21
	rm -f oracle/collections.bin oracle/rust.bin
	rmdir oracle
