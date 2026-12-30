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
	cp -R $(PACK)/check/. $(PACK)/mod compiler/{hirsel-body-edits,hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-source} $(CHECK)/
	cp compiler/hirsel-packed-place/admit_serving.hirsel $(CHECK)/program/
	cp compiler/hirsel-packed-place/{hirsel_mod,hirsel_mod_binding,rows}.hirsel $(CHECK)/mod/
	$(HIRSEL) build $(CHECK)/program --frozen --target $(TRIPLE) --runtime $(SHELL_IMAGE) \
	    --dir . --grant Stdout --grant Stderr -o $(OUT)/pack-check
	awk -f $(PACK)/worker/rows.awk $(PACK)/check/program/pool_rows.hirsel compiler/hirsel-packed-place/rows.hirsel > $(OUT)/rows.hirsel
	$(BUILD) $(OUT)/rows.hirsel > $(OUT)/rows.o
	$(BUILD) $(DIRECT)/kernel.hirsel $(PACK)/worker/{interrupt,memory}.hirsel > $(OUT)/kernel.o
	$(BUILD) $(DIRECT)/capabilities.hirsel $(PACK)/worker/{platform/linux,slot,prepare,orders,bindings,output,leaves}.hirsel > $(OUT)/capabilities.o
	$(RT_BUILD) --runtime-link --target=$(TARGET) --emit=program hirsel_core_pack_main \
	    $(OUT)/kernel.o $(DIRECT)/platform.o $(OUT)/capabilities.o $(DIRECT)/core.o $(OUT)/rows.o > $(OUT)/pack-worker
	chmod 500 $(OUT)/pack-worker $(OUT)/pack-check

ASSEMBLY := $(OUT)/assembly
KIT_HIRSEL ?= $(HIRSEL)
.PHONY: assembly assembly-sources
helpers: assembly
assembly-sources:
	mkdir -p $(ASSEMBLY)
	cp -R $(PACK)/assembly/. compiler/{hirsel-compiler,hirsel-guest-eval,hirsel-unicode-text,hirsel-packed-place,hirsel-body-edits,hirsel-macho-input,hirsel-wasm-code,hirsel-wasm-guest,hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-source} $(ASSEMBLY)/
	cp $(PACK)/host/{admission_wire,admission,commands,session,publication,durable}.hirsel $(ASSEMBLY)/program/
	cp $(PACK)/host/tests/admission.hirsel $(ASSEMBLY)/program/admission_laws.hirsel
assembly: assembly-sources
	$(KIT_HIRSEL) build $(ASSEMBLY)/program --frozen --target $(TRIPLE) --grant Exec=host -o $(OUT)/assembly-worker
	$(KIT_HIRSEL) build $(ASSEMBLY)/hirsel-packed-place --frozen --target $(TRIPLE) -o $(OUT)/packed-place
	chmod 500 $(OUT)/assembly-worker $(OUT)/packed-place

# Run in the state directory published by the serving fixture.
.PHONY: launch-laws
launch-laws:
	@set -eu -o pipefail; \
	read -r _ _ key _ < keys; \
	record=$$(od -An -v -tx1 "objects/assemblies/$$key" | tr -d ' \n'); \
	recipe=$${record:0:64}; image=$${record:128:64}; bounds=$${record:256:32}; \
	read -r missing mismatch wrong unprepared unrelocated v3 program body program_bounds < cases; \
	refuse_status() { \
	    local want=$$1 why=$$2; shift 2; \
	    if ../pack-check "$$@" >plan 2>refusal; then return 1; else test $$? = "$$want"; fi; \
	    grep -Fq "pack-check: $$why" refusal; grep -Fq "$$why" plan; test "$$(wc -c <plan)" -le 240; \
	}; \
	refuse() { \
	    local why=$$1; shift; \
	    refuse_status 1 "$$why" "$$@"; \
	}; \
	corrupt() { \
	    cp "$$1" original; printf '\0' | dd of="$$1" bs=1 conv=notrunc status=none; \
	    refuse "$$2" "$$recipe" "$$bounds" "$$image"; \
	    mv original "$$1"; \
	}; \
	TIMEFORMAT='pack-check accepted serving Place in %3Rs'; \
	time timeout 1 ../pack-check "$$recipe" "$$bounds" "$$image" >plan; \
	test "$$(wc -c <plan)" -gt 16; \
	refuse 'PACK-7: import hirsel_core_test_inline_admission is outside host.places.import_mask' "$$recipe" "$$bounds" "$$image" 15; \
	refuse 'the pool worker does not serve hirsel_core_admit_module' "$$recipe" "$$bounds" "$$missing" 127; \
	refuse 'assembly factory does not match recipe' "$$recipe" "$$bounds" "$$mismatch"; \
	refuse 'assembly factory does not match recipe' "$$recipe" "$$bounds" "$$wrong"; \
	refuse 'assembly Prepare does not match recipe' "$$recipe" "$$bounds" "$$unprepared"; \
	refuse_status 2 'module identity or layout' "$$recipe" "$$bounds" "$$unrelocated"; \
	refuse_status 2 'packed image uses retired format v3; deploy the App again' "$$recipe" "$$bounds" "$$v3"; \
	cp "objects/images/$$image" original; printf '\0' | dd of="objects/images/$$image" bs=1 conv=notrunc status=none; \
	refuse_status 2 'not a module' "$$recipe" "$$bounds" "$$image"; \
	mv original "objects/images/$$image"; \
	chmod 0000 "objects/images/$$image"; \
	refuse_status 1 "cannot read $$image of images" "$$recipe" "$$bounds" "$$image"; \
	test -f "objects/images/$$image"; \
	chmod 0600 "objects/images/$$image"; \
	refuse 'not a serving Place' "$$program" "$$program_bounds" "$$image"; \
	corrupt "objects/bodies/$$body" 'object hash'; \
	corrupt "objects/recipes/$$recipe" 'Hash('
