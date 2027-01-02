SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export LC_ALL := C
export HIRSEL_RESIDENT_MAX := 0
export RUSTFLAGS := -C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1
export CARGO_PROFILE_RELEASE_LTO := fat
target := x86_64-unknown-linux-gnu
rev := a1a7917e6bdceb8ba0563254b339935df914c9db
checksum := 756277d3c7a0f39bc1264010ecab500974e9d4a830377c19ddfbdf4aca0af84d
build := cargo build --release --locked --target $(target) -j 6
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
VENDOR ?= $(firstword $(wildcard $(root)../../../vendor $(root)../../../../../core/vendor))
flags := --frozen --package-store "$(VENDOR)" --target-cpu x86-64-v3

.PHONY: check subject fixtures
check: subject fixtures
	./driver oracle | cmp - "$(root)answers.txt"

subject:
	cd "$(root)" && "$(HIRSEL)" build hirsel/tools/hbat $(flags) -o "$(CURDIR)/hbat"
	cd "$(root)" && "$(HIRSEL)" build hirsel/bench $(flags) -o "$(CURDIR)/bench"

bat.tar.gz:
	curl -fsSL --retry 3 "https://codeload.github.com/sharkdp/bat/tar.gz/$(rev)" -o $@

bat peer &: bat.tar.gz $(root)peer.rs $(root)Makefile
	echo "$(checksum)  bat.tar.gz" | sha256sum --quiet -c -
	tar -xzf bat.tar.gz
	cd bat-$(rev) && $(build) --bin bat
	cp "$(root)peer.rs" bat-$(rev)/src/bin/peer.rs
	cd bat-$(rev) && $(build) --bin peer
	cp bat-$(rev)/target/$(target)/release/{bat,peer} .

driver: $(root)driver.rs $(root)corpus.rs $(root)oracle.rs
	rustc --edition=2024 -O -C target-cpu=x86-64-v3 $< -o $@

fixtures: bat peer driver
	./driver generate
	sha256sum --quiet -c "$(root)corpus.sha256"

stat := perf stat -D -1 --no-big-num -x ';' -e cycles:u,instructions:u
count = $(stat) --control=fifo:$(1).ctl,$(1).ack -o $(1).counts --
window = --perf-fifo $(1).ctl $(1).ack
validated := 'select(.engine == $$arm) | . as $$r | $$spec[0].rows[] | select(.id == $$row) | \
	select($$r.case == .id and $$r.units == .checks.expect["/units"] and $$r.kernel_ns > 0) | \
	.engines[] | select(.engine == $$arm and $$r.digest == .checks.expect["/digest"]) | \
	[$$r.units, $$r.kernel_ns] | @tsv'
.PHONY: measure
measure:
	@[[ "$(CPU)" =~ ^[0-9]+$$ ]] && taskset -c "$(CPU)" true
	@mkdir samples
	@printf 'row\tpair\tengine\tunits\tns\tinstructions_u\tcycles_u\tcpu_atom_instructions\tcpu_atom_cycles\n' > samples/measurements.tsv
	@for row in startup render print; do for pair in 0 1 2; do \
		base=samples/$$row-$$pair; a=$$base-hirsel; b=$$base-bat; \
		mkfifo "$$a".{ctl,ack} "$$b".{ctl,ack}; \
		if [[ $$row == startup ]]; then \
			taskset -c "$(CPU)" $(call count,$$a) $(call count,$$b) ./driver pair \
				$(call window,$$a) $(call window,$$b) > "$$base.jsonl" 2> "$$base.log"; \
		else \
			for arm in hirsel bat; do \
				s=$$base-$$arm; \
				taskset -c "$(CPU)" $(call count,$$s) ./driver bench . "$$arm" "$$row" \
					$(call window,$$s) >> "$$base.jsonl" 2>> "$$base.log"; \
			done; \
		fi; \
		for arm in hirsel bat; do \
			jq -er --arg arm "$$arm" --arg row "$$row" --slurpfile spec "$(root)workload.json" \
				$(validated) "$$base.jsonl" > "$$base-$$arm.time"; \
			awk -F';' -v OFS='\t' -v row="$$row" -v pair="$$pair" -v arm="$$arm" -v time="$$(<"$$base-$$arm.time")" \
				'$$3 ~ /^cpu_core\// && $$5 == "100.00" && $$1+0 > 0 {core[$$3]=$$1} \
				$$3 ~ /^cpu_atom\// && $$1 == "<not counted>" {atom[$$3]=$$1} \
				END {i="instructions/u"; c="cycles/u"; if (!core["cpu_core/" i] || !core["cpu_core/" c] || \
				!atom["cpu_atom/" i] || !atom["cpu_atom/" c]) exit 1; \
				print row,pair,arm,time,core["cpu_core/" i],core["cpu_core/" c],atom["cpu_atom/" i],atom["cpu_atom/" c]}' \
				"$$base-$$arm.counts" >> samples/measurements.tsv; \
		done; \
	done; done
