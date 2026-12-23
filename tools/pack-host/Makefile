# The kit builder supplies the Direct runtime for this target under OUT/direct.
# Invoke from the repository root.
SHELL := /bin/bash
TARGET ?= linux-x86_64
TRIPLE ?= x86_64-unknown-linux-gnu
PACK := tools/pack-host
DIRECT := $(OUT)/direct
BUILD := $(RT_BUILD) --runtime-build --target=$(TARGET) --emit=obj
CHECK := $(OUT)/check
.PHONY: helpers
helpers:
	mkdir -p $(CHECK)
	cp -R $(PACK)/check/. $(PACK)/mod compiler/{hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-source} $(CHECK)/
	cp compiler/hirsel-packed-place/admit_serving.hirsel $(CHECK)/program/
	$(HIRSEL) build $(CHECK)/program --frozen --target $(TRIPLE) --runtime $(SHELL_IMAGE) \
	    --dir . --grant Stdout --grant Stderr -o $(OUT)/pack-check
	# Keep ABI row numbers even for imports the serving worker refuses.
	nm -g --defined-only $(DIRECT)/runtime.o | awk '{print $$NF}' > $(OUT)/available
	awk -F'"' 'NR==FNR {symbols[$$1]=1;next} /Row\(symbol:/ { \
	    name=$$2; if ((name in symbols) && !/class: (Foreign|Exec)/) { \
	        if (name ~ /^hirsel_core_(host_io|host_op|telemetry_emit|telemetry_open|telemetry_close|telemetry_add)$$/) sub(/^hirsel_core_/, "hirsel_core_pack_", name); \
	        print "extern fn "name"() noalloc"; a[n++]=name \
	    } else a[n++]="0" \
	} END { print "const pack_rows: Inline[u64, "n"] = ["; for(i=0;i<n;i++)print a[i]","; \
	    print "]\n@private_kernel\npub fn hirsel_core_pack_rows() -> u64 noalloc { rt.global(pack_rows) }" \
	}' $(OUT)/available $(PACK)/mod/rows.hirsel > $(OUT)/rows.hirsel
	$(BUILD) $(OUT)/rows.hirsel > $(OUT)/rows.o
	$(BUILD) $(DIRECT)/kernel.hirsel $(PACK)/worker/interrupt.hirsel > $(OUT)/kernel.o
	$(BUILD) $(DIRECT)/capabilities.hirsel $(PACK)/worker/{slot,orders,bindings,output}.hirsel > $(OUT)/capabilities.o
	$(RT_BUILD) --runtime-link --target=$(TARGET) --emit=program hirsel_core_pack_main \
	    $(OUT)/kernel.o $(DIRECT)/platform.o $(OUT)/capabilities.o $(DIRECT)/core.o $(OUT)/rows.o > $(OUT)/pack-worker
	chmod 500 $(OUT)/pack-worker $(OUT)/pack-check
