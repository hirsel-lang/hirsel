# The package argument is relative to the workload's own frozen workspace.
# The checker runs beside the executable and writes only to the setup area.
export HIRSEL_CACHE_DIR ?= $(HOME)/.cache/hirsel
store := $(if $(wildcard vendor),--package-store vendor)

.PHONY: check
check:
	"$(HIRSEL)" build hirsel --release --frozen $(store) --target-cpu x86-64-v3 \
	  --grant Args --grant Clock --grant Stdout --dir "$(SETUP)" -o "$(SETUP)/hirsel"
	$(MAKE) -C "$(SETUP)" -f "$(CURDIR)/Makefile" check
