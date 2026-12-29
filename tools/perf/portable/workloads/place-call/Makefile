HOST := $(dir $(HIRSEL))toolchain/libexec/hirsel
all: load plan

load: $(WORKLOAD)/load.c $(WORKLOAD)/../../netload/net.h
	gcc -std=gnu11 -O3 -Wall -Wextra -Werror -I$(WORKLOAD)/../../netload $< -o $@

plan: $(WORKLOAD)/guest/* $(WORKLOAD)/prepare/* $(PROBE)
	mkdir -p objects/images
	cp -R $(WORKLOAD)/guest $(WORKLOAD)/prepare .
ifneq ($(strip $(PROBE)),)
	cat $(PROBE) > guest/call.hirsel
endif
	$(HIRSEL) lock prepare --offline
	$(HIRSEL) build prepare --release --frozen -o encoder
	$(HIRSEL) lock guest --offline
	$(HIRSEL) build guest --release --frozen --emit recipe --code-store objects > root
	./encoder "$$(head -1 root)"
	$(HOST)/packed-place assemble-packed < request > reply 2> assembly.log || { tail assembly.log >&2; exit 1; }
	./encoder > digest
	$(HOST)/pack-check "$$(head -1 root)" "$$(head -1 bounds)" "$$(head -1 digest)" > plan.tmp
	mv plan.tmp plan
