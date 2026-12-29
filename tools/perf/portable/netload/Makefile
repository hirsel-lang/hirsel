# Builds a network workload in the current directory. WORKLOAD is its directory, HIRSEL the
# toolchain's program, STORE the package store and NET the addresses its server may use.
CFLAGS = -O3 -march=x86-64-v3 -Wall -Wextra -Werror
NET = Listen 127.0.0.1/32 0-65535
PACKAGE = src/portable/workloads/$(notdir $(WORKLOAD))/hirsel

all: hirsel c

load: $(WORKLOAD)/load.c
	gcc $(CFLAGS) $< -o $@
	chmod 555 $@

c: $(WORKLOAD)/peer.c
	gcc $(CFLAGS) $< -o $@

exec.hdata: load
	printf 'exec_v1.Policy(install: Some(Install(target: "x86_64-unknown-linux-gnu", files: [("load", "%s")])), profiles: [("load", Profile(image: "load", argv0: "load", args: [[Rest]], env: [], dirs: [(".", ".")], installed: true))])\n' \
		"$$(sha256sum load | cut -d ' ' -f 1)" > $@

hirsel: exec.hdata
	mkdir -p $(dir $(PACKAGE))
	cp -R $(WORKLOAD)/../../netload src/portable/netload
	cp -R $(WORKLOAD)/hirsel $(PACKAGE)
	printf 'pkg_v1.Workspace(members: ["portable/netload", "%s"])\n' $(PACKAGE:src/%=%) > src/hirsel.hdata
	$(HIRSEL) lock src --offline --package-store $(STORE)
	$(HIRSEL) build $(PACKAGE) --release --frozen --package-store $(STORE) \
		--target-cpu x86-64-v3 --grant Args --grant Clock --grant Tasks --grant Stdout \
		--grant Stderr --grant 'Net=$(NET)' --grant 'InstalledExec=exec.hdata load' -o $@
