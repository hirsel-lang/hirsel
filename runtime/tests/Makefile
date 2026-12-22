# The seed kit can compile the driver before it has an Exec shell.
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
OUT = target/runtime-tools
RT_BUILD = $(OUT)/rt-build

ifeq ($(shell uname -s),Darwin)
OS = darwin
TARGET = darwin-arm64
ENTRY = -Wl,-e,_hirsel_core_test_main
else
OS = linux
TARGET = linux-x86_64
ENTRY = -Wl,-z,noexecstack,--defsym,main=hirsel_core_test_main
endif

.PHONY: all
all:
	mkdir -p "$(OUT)"
ifeq ($(RT_BUILD),$(OUT)/rt-build)
	"$(HIRSEL)" build compiler/hirsel-runtime-build --frozen -o "$(OUT)/rt-build"
	chmod 500 "$(OUT)/rt-build"
endif
	cat runtime/tests/native/host.hirsel runtime/tests/native/posix.inc runtime/tests/native/posix.hirsel runtime/tests/native/$(OS).hirsel >"$(OUT)/host.hirsel"
	"$(RT_BUILD)" --runtime-build --target=$(TARGET) --emit=obj <"$(OUT)/host.hirsel" >"$(OUT)/host.o"
	cc $(ENTRY) "$(OUT)/host.o" -o "$(OUT)/host"
	chmod 500 "$(OUT)/host"
	"$(HIRSEL)" build runtime/tests/driver --frozen -o "$(OUT)/driver" --grant Stdin --grant Stdout --grant Stderr --grant Env=HIRSEL,HIRSEL_LIBRARIES,HOME,LD64_LLD,LIBSYSTEM_TBD,QEMU_LD_PREFIX
