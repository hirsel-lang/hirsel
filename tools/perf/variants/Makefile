# Run from the repository root. RUN is a new evidence directory on the
# chosen Linux x86-64 measurement host, CPU is one available logical CPU.
PACKAGE := tools/perf/variants
PLACE := $(abspath tools/perf/portable/workloads/place-call)
PROBES := $(abspath $(PACKAGE)/probes)
GUEST := $(addprefix $(PROBES)/,consumers.hirsel reservation.hirsel transfer.hirsel place.hirsel)
export HIRSEL_CACHE_DIR := $(HOME)/.cache/hirsel
export HIRSEL_MAX_JOBS := 8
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
