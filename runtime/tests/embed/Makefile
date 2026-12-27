# Use the full archive from the runtime parity build, including the Frame Pipe gates.
OUT ?= target/runtime-parity
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
SRC := runtime/tests/embed
LIB := $(OUT)/libhirsel_rt_linux_x86_64.a
DIR := $(OUT)/embed
FLAGS := -std=c11 -pedantic -Wall -Wextra -Werror -pthread -no-pie -Wl,-z,noexecstack -I$(DIR) -Iruntime/include
SAN := -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer
HOST_MEMORY := -Wl,--wrap=calloc,--wrap=free
FIXTURE := $(SRC)/fixture.c $(SRC)/fixture.h $(DIR)/hirsel_embed.h $(LIB)
ABI_OK := embed v4 ABI, retained frames and cooperative stop passed
OOM_OK := embed allocation refusal, retry and directory isolation passed

define check_output
	$(1) "$<" >"$<.out" 2>"$<.err" || { cat "$<.err" >&2; exit 1; }
	diff -u /dev/null "$<.err"
	printf '%s\n' '$(2)' | diff -u - "$<.out"
	cat "$<.out"
endef

.PHONY: all abi asan oom bookkeeping place
all: abi asan oom bookkeeping place

$(DIR):
	mkdir -p "$@"

$(DIR)/hirsel_embed.h: tools/self-hosting/prepared_sdk_apple.hirsel | $(DIR)
	awk '/^fn embed_header\(/ { getline; sub(/^ +b"/, ""); sub(/"$$/, ""); gsub(/\\n/, "\n"); gsub(/\\"/, "\""); print }' "$<" >"$@"
	grep -qx '#define HIRSEL_EMBED_ABI 4' "$@"

abi: $(DIR)/abi
	grep -oE 'HIRSEL_[A-Z0-9_]+' "$(DIR)/hirsel_embed.h" | grep -v '^HIRSEL_EMBED_H$$' | LC_ALL=C sort -u >"$(DIR)/header.codes"
	sed -n '/^_Static_assert/,/^typedef struct/p' $(SRC)/abi.c | grep -oE 'HIRSEL_[A-Z0-9_]+' | LC_ALL=C sort -u >"$(DIR)/checked.codes"
	diff -u "$(DIR)/header.codes" "$(DIR)/checked.codes"
	grep -oE 'hirsel_embed_v4_[a-z_]+' "$(DIR)/hirsel_embed.h" | LC_ALL=C sort >"$(DIR)/header.names"
	nm -g --defined-only "$(LIB)" | awk '$$NF ~ /^hirsel_embed_v4_/ {print $$NF}' | LC_ALL=C sort >"$(DIR)/runtime.names"
	test "$$(wc -l <"$(DIR)/header.names")" -eq 8
	diff -u "$(DIR)/header.names" "$(DIR)/runtime.names"
	$(call check_output,,$(ABI_OK))

asan: $(DIR)/asan
	$(call check_output,ASAN_OPTIONS=abort_on_error=1:halt_on_error=1 UBSAN_OPTIONS=halt_on_error=1,$(ABI_OK))

oom: $(DIR)/oom
	$(call check_output,,$(OOM_OK))

bookkeeping: $(DIR)/bookkeeping
	status=0; "$<" >"$<.out" 2>"$<.err" || status=$$?; test "$$status" -eq 102
	printf "entered\n" | diff -u - "$<.out"
	printf "run stop: HostMemory\n" | diff -u - "$<.err"

$(DIR)/abi: $(SRC)/abi.c $(FIXTURE)
	$(CC) $(FLAGS) -O2 $< $(SRC)/fixture.c $(LIB) $(HOST_MEMORY) -o "$@"

$(DIR)/asan: $(SRC)/abi.c $(FIXTURE)
	$(CC) $(FLAGS) $(SAN) $< $(SRC)/fixture.c $(LIB) $(HOST_MEMORY) -o "$@"

$(DIR)/oom: $(SRC)/oom.c $(FIXTURE)
	$(CC) $(FLAGS) -O2 $< $(SRC)/fixture.c $(LIB) $(HOST_MEMORY) -o "$@"

$(DIR)/bookkeeping: $(SRC)/bookkeeping.c $(LIB) | $(DIR)
	$(CC) $(FLAGS) -O2 $< $(LIB) -o "$@"

place:
	"$(HIRSEL)" test $(SRC)/place --package-store core/vendor --frozen --all \
		--grant Clock --grant Random --grant Tasks --grant Telemetry --grant Dir --grant Net \
		--exact local/embed_place@1/place/frame_outcomes_survive_reopen -j 2 --test-timeout 300
