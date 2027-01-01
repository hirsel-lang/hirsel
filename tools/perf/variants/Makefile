# Run from the repository root. RUN is a new evidence directory on the
# chosen Linux x86-64 measurement host, CPU is one available logical CPU.
PACKAGE := tools/perf/variants
PLACE := $(abspath tools/perf/portable/workloads/place-call)
PROBES := $(abspath $(PACKAGE)/probes)
GUEST := $(addprefix $(PROBES)/,consumers.hirsel reservation.hirsel transfer.hirsel place.hirsel)
export HIRSEL_CACHE_DIR := $(HOME)/.cache/hirsel
export HIRSEL_MAX_JOBS ?= 4
HIRSEL := $(shell kit="$(HIRSEL_CACHE_DIR)/self-host/hirsel"; \
    if test "$(HIRSEL_CACHE_DIR)/compiler-kit/hirsel" -nt "$$kit"; then kit="$(HIRSEL_CACHE_DIR)/compiler-kit/hirsel"; fi; echo "$$kit")

.PHONY: mine prepare
prepare:
	test -n "$(RUN)"
	mkdir "$(RUN)"
	mkdir "$(RUN)/limits"
	cp -R $(PROBES) tools/perf/mine/veins/vein.hdata tools/perf/mine/veins/enum-field-widens-record "$(RUN)/"
	cp "$(dir $(HIRSEL))revision" "$(RUN)/kit-revision"
	"$(HIRSEL)" build $(PACKAGE) --release --locked --grant Exec=host -o "$(RUN)/variants"
	$(MAKE) -C "$(RUN)/limits" -f "$(PLACE)/Makefile" WORKLOAD="$(PLACE)" HIRSEL="$(HIRSEL)" PROBE="$(GUEST)"

mine: prepare
	test -n "$(CPU)"
	cd "$(RUN)" && taskset -c "$(CPU)" ./variants --mine "$(HIRSEL)"
	cmp "$(RUN)/kit-revision" "$(dir $(HIRSEL))revision"

LIVE := $(HIRSEL_CACHE_DIR)/live/hirsel
PEERS := $(HOME)/.cache/hirsel-bench-peers
WORKLOADS := $(abspath tools/perf/portable/workloads)
VENDOR := $(abspath core/vendor)
RECIPE := $(abspath $(lastword $(MAKEFILE_LIST)))
SHARDS ?= $(dir $(wildcard tools/perf/corpus/*/ledger.tsv))
ROUNDS_DIVISOR ?= 1
POOL := dense-linalg-f64 dns-message-codec h264_nal_rbsp_parse http-router-match http1-head-parse \
 length_prefixed_scan mustache-template-render proto3-wire-codec radix-trie-prefix-scan \
 scale-compact-wire-codec semver-req-resolve speedtest sse-event-stream std_hex_simd_codec \
 std_http_date_codec std_int_decimal_codec std_list_closure_pipeline std_pem_rfc7468_codec wide_arith ws-frame-codec

.PHONY: score-kit score-inputs variants passes coverage
variants:
	test -n "$(RUN)" && test -n "$(CPU)"
	mkdir -p "$(RUN)"
	taskset -c "$(CPU)" "$(LIVE)" build $(PACKAGE) --release --locked --package-store core/vendor --grant Exec=host -o "$(RUN)/variants"

score-inputs:
	@test -n "$(RUN)" && test -x "$(PREV)" && test -x "$(CURR)" && test -n "$(CPU)"
	@test -n "$(strip $(SHARDS))"
	@mkdir -p "$(RUN)"
	@head -1 "$(dir $(PREV))revision" > "$(RUN)/prev-revision"
	@head -1 "$(dir $(CURR))revision" > "$(RUN)/curr-revision"
	@set -e; for id in $(POOL); do \
	  f="tools/perf/mine/portfolio/$$id.hdata"; \
	  name=$$(awk -F'"' '/^    entry:/ {print $$2}' "$$f" | cut -d/ -f5); \
	  family=$$(awk -F'"' '/^    family:/ {print $$2}' "$$f"); test -n "$$family"; \
	  axis=$$(awk '/^    axis:/ {print $$2}' "$$f"); \
	  echo "$$axis $$(printf '20270101/%s' "$$name" | sha256sum) $$family $$name"; \
	done | LC_ALL=C sort | awk '!families[$$(NF-1)]++ && ++n[$$1] <= 2 {print $$NF}' > "$(RUN)/portfolio"
	@set -e; test "$$(wc -l < "$(RUN)/portfolio")" -eq 16; \
	for name in $$(cat "$(RUN)/portfolio"); do ( \
	  w="$(WORKLOADS)/$$name"; d="$(abspath $(RUN))/$$name"; mkdir -p "$$d"; cd "$$d"; \
	  cp "$$w/workload.json" .; store="$(VENDOR)"; if test -d "$$w/vendor"; then store="$$w/vendor"; fi; \
	  set -- --dir "$$d"; if test "$$name" = speedtest; then set --; fi; \
	  for arm in prev curr; do \
	    kit="$(PREV)"; if test "$$arm" = curr; then kit="$(CURR)"; fi; \
	    (cd "$$w"; taskset -c "$(CPU)" "$$kit" build hirsel --release --offline --package-store "$$store" --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout "$$@" -o "$$d/$$arm") >build.log; \
	  done; \
	  case "$$name" in \
	    speedtest) gcc -O3 -march=x86-64-v3 "$$w/peer.c" -o c -lm; rustc --edition 2024 -O -C target-cpu=x86-64-v3 "$$w/peer.rs" -o rust;; \
	    wide-arith|length-prefixed-scan) $(MAKE) -s -f "$$w/Makefile" peer;; \
	    *) cp "$(PEERS)/$$name/peer" peer;; \
	  esac; \
	  case "$$name" in \
	    dns-message-codec) ./peer generate && ./peer check > cases;; \
	    semver-req-resolve) cp "$$w/invalid-reqs.txt" .; ./prev generate;; \
	    mustache-template-render) mkdir -p inputs subject oracle; ./prev generate;; \
	    std_*|ws-frame-codec|scale-compact-wire-codec|proto3-wire-codec) ./peer . generate;; \
	    dense-linalg-f64) ./peer generate > cases; ./prev mul-32 0 > reference; ./peer . mul-32 0 >> reference;; \
	    http*|radix-trie-prefix-scan|h264_nal_rbsp_parse) ./peer generate >cases;; \
	  esac; \
	  if test -f "$$w/corpus.sha256"; then sha256sum --quiet -c "$$w/corpus.sha256"; fi; \
	); done
	@set -e; : > "$(RUN)/shards"; for src in $(abspath $(SHARDS)); do \
	  name=$$(basename "$$src"); d="$(abspath $(RUN))/corpus/$$name"; mkdir -p "$$d"; \
	  if grep -Fqx "$$name" "$(RUN)/shards"; then echo "duplicate shard $$name" >&2; exit 1; fi; \
	  cp "$$src/ledger.tsv" "$$d/"; echo "$$name" >> "$(RUN)/shards"; \
	  cp "$$src/"*.hirsel "$$src/hirsel.hdata" "$$d/"; \
	  (cd "$$d"; for arm in prev curr; do kit="$(PREV)"; if test "$$arm" = curr; then kit="$(CURR)"; fi; \
	    taskset -c "$(CPU)" "$$kit" build . --release --target-cpu x86-64-v3 -o "$$d/$$arm" > "$$d/build.log"; done; \
	    { rustc -Vv; sha256sum "$(RECIPE)" "$$src/"*.rs; } > peer.key; \
	    if ! cmp -s peer.key peer.done || ! test -x peer; then \
	      cd "$$src"; taskset -c "$(CPU)" rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3 peer.rs -o "$$d/peer"; mv "$$d/peer.key" "$$d/peer.done"; fi); \
	done

score-kit: variants score-inputs
	cd "$(RUN)" && taskset -c "$(CPU)" ./variants --score-kit "$(PREV)" "$(CURR)" "$(ROUNDS_DIVISOR)" && cat score.txt

VEINS ?= short-loop-early-exit,branch-step-charge,x64-v3-mul-add-row,guarded-lane-offsets,loop-end-guard,x64-ascii-lower-branch,x64-u32-reduction-copy,x64-avx2-long-loop,x64-u64-const-divisible-quotient
passes: variants
	cp -R tools/perf/mine/veins tools/perf/discovery/passes.tsv "$(RUN)/"
	cd "$(RUN)" && taskset -c "$(CPU)" ./variants --passes "$(VEINS)"

coverage:
	@test -n "$(RUN)"
	mkdir -p "$(RUN)"
	mkdir "$(RUN)/corpus"
	cp -R tools/perf/discovery/families tools/perf/discovery/cases tools/perf/discovery/passes.tsv tools/perf/mine/veins "$(RUN)/"
	@if test -n "$(SNAPSHOT)"; then cp "$(SNAPSHOT)/summary.json" "$(SNAPSHOT)/inventory.tsv" "$(RUN)/"; fi
	@if test -n "$(TRIALS)"; then cp "$(TRIALS)" "$(RUN)/pass-trials.json"; fi
	@set -e; for src in $(abspath $(SHARDS)); do \
	  name=$$(basename "$$src"); d="$(RUN)/corpus/$$name"; mkdir "$$d"; \
	  cp "$$src/ledger.tsv" "$$d/"; \
	  if test -n "$(RANKED)" && test -f "$(RANKED)/$$name/ranked.tsv"; then cp "$(RANKED)/$$name/ranked.tsv" "$$d/"; fi; \
	done
	"$(LIVE)" build tools/perf/discovery --release --locked --package-store core/vendor -o "$(RUN)/discover"
	cd "$(RUN)" && ./discover
