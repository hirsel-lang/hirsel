# Invoke from the checkout root. Keep the optional tool out of compiler/hirsel.hdata.
HIRSEL ?= hirsel
GPU := tools/hirsel-gpu
STORE := $(abspath core/vendor)
OUT ?= target/hirsel-gpu
COMPILER_MEMBERS := hirsel-body-edits hirsel-code-admission hirsel-compiler hirsel-guest-eval hirsel-native-archive hirsel-source hirsel-unicode-text
.PHONY: build stage test

build: stage
	$(HIRSEL) build $(OUT)/program --frozen --release --package-store $(STORE) $(FLAGS) -o $(OUT)/hirsel-gpu

stage:
	mkdir -p $(OUT)
	cp -R $(GPU)/hirsel.hdata $(wildcard $(GPU)/hirsel*.lock) $(GPU)/program $(addprefix compiler/,$(COMPILER_MEMBERS)) $(OUT)/
	cp tools/self-hosting/prepared_gpu_plan.hirsel $(OUT)/program/

test: stage
	$(HIRSEL) test $(OUT)/program --frozen --package-store $(STORE) $(FLAGS)
