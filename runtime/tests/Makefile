# The seed kit can compile the driver before it has an Exec shell.
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
OUT = target/runtime-tools
RT_BUILD = $(OUT)/rt-build

ifeq ($(shell uname -s),Darwin)
OS = darwin
TARGET = darwin-arm64
SDK = $(shell xcrun --sdk macosx --show-sdk-path)/usr/lib/libSystem.tbd
else
OS = linux
TARGET = linux-$(subst aarch64,arm64,$(shell uname -m))
endif

.PHONY: all
all:
	mkdir -p "$(OUT)"
ifeq ($(RT_BUILD),$(OUT)/rt-build)
	"$(HIRSEL)" build compiler/hirsel-runtime-build --frozen --package-store core/vendor -o "$(OUT)/rt-build"
	chmod 500 "$(OUT)/rt-build"
endif
	"$(RT_BUILD)" --runtime-build --target=$(TARGET) --emit=obj runtime/tests/native/host.hirsel runtime/tests/native/posix.hirsel runtime/tests/native/$(OS).hirsel >"$(OUT)/host.o"
ifeq ($(OS),darwin)
	cp "$(SDK)" "$(OUT)/libSystem.tbd"
	"$(RT_BUILD)" --runtime-link --target=$(TARGET) --emit=program _hirsel_core_test_main "$(OUT)/libSystem.tbd" "$(OUT)/host.o" >"$(OUT)/host"
else
	cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_test_main "$(OUT)/host.o" -o "$(OUT)/host"
endif
	chmod 500 "$(OUT)/host"
	"$(HIRSEL)" build compiler/hirsel-address-rows --frozen --package-store core/vendor -o "$(OUT)/address-rows"
	chmod 500 "$(OUT)/address-rows"
	"$(HIRSEL)" build runtime/tests/driver --frozen -o "$(OUT)/driver" --grant Stdin --grant Stdout --grant Stderr --grant Env=CLANG,HIRSEL,HOME,LIBSYSTEM_TBD,LLVM_OBJCOPY,QEMU_AARCH64,QEMU_LD_PREFIX,WASM_LD
