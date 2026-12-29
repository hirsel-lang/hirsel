# Linux x86-64. From the repository root with HIRSEL pointing at a prepared kit:
# make -f runtime/hirsel-serving-linux/tests/Makefile packed
# The other suites also start host-run, packed-place, code_publish and more from that kit. Stage it
# with `tools/compiler-cycle kit OUT dev`.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -eu -o pipefail -c
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
HERE := runtime/hirsel-serving-linux/tests
ifneq ($(MAKECMDGOALS),serving-layout-guard)
ifneq ($(origin OUT),command line)
OUT := $(shell mkdir -p target && mktemp -d target/custody-XXXXXXXX)
endif
endif
R := $(OUT)/rt/rt-build
KIT := $(dir $(HIRSEL))
COMMON := runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-serving-linux/platform/linux.hirsel runtime/hirsel-linux-custody/*.hirsel \
    runtime/hirsel-rt-host/native/linux_amd64.hirsel \
    runtime/hirsel-rt-tls/bare/sha256.hirsel runtime/hirsel-launcher-shell/linux/resolver{,_abi,_image}.hirsel \
    runtime/hirsel-launcher-shell/native/{resolve_names,seat_rights}.hirsel

.PHONY: packed-tree
packed-tree:
	@test -n "$(OUT)"
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	python3 -B tools/compiler-cycle programs "$(KIT)" linux-x86_64 "$(OUT)/programs" host-run pack-worker pack-check >/dev/null
	cp $(OUT)/programs/* $(OUT)/
	mkdir -m700 $(OUT)/state
	$(OUT)/rt/host $(OUT)/rt/driver direct runtime "$(abspath $(R))" "$(abspath $(OUT))/direct" "$(HIRSEL)" x86_64
	cp $(OUT)/direct/sim.shell $(OUT)/state/tasks-shell
	cp $(OUT)/direct/exec.shell $(OUT)/state/exec-shell
	cp $(KIT)/toolchain/runtime/linux-x86_64/*/hirsel-exec-helper $(OUT)/state/
	printf 'exec_v1.Policy(profiles: [("tool", Profile(image: "%s", argv0: "true", args: [[]], env: [], dirs: [("work", "/tmp")]))])\n' "$$(readlink -f "$$(type -P true)")" > $(OUT)/state/host.hdata
	mkdir -m700 $(OUT)/state/objects
	mkdir -p $(OUT)/state/objects/{bodies,annexes,groups,recipes,archives,values,images,assemblies} $(OUT)/project
	cp -R tools/pack-host/{check/.,mod} $(HERE)/fixture $(HERE)/journal_hold \
	    compiler/{hirsel-compiler,hirsel-guest-eval,hirsel-unicode-text,hirsel-body-edits,hirsel-macho-input,hirsel-code-admission,hirsel-contained-code,hirsel-contained-guest,hirsel-read-source,hirsel-native-archive,hirsel-source,hirsel-packed-place} $(OUT)/project/
	cp tools/pack-host/check/program/pool_rows.hirsel compiler/hirsel-packed-place/tests/provider_programs.hirsel $(OUT)/project/fixture/
	cp compiler/hirsel-packed-place/admit_serving.hirsel $(OUT)/project/program/
	cp compiler/hirsel-packed-place/{hirsel_mod,hirsel_mod_binding,rows}.hirsel $(OUT)/project/mod/
	sed -i 's/"program"/"fixture", "journal_hold", "hirsel-compiler", "hirsel-guest-eval", "hirsel-unicode-text", "hirsel-contained-code", "hirsel-contained-guest", "hirsel-packed-place", "hirsel-macho-input"/' $(OUT)/project/hirsel.hdata
	$(HIRSEL) lock $(OUT)/project --offline
	$(HIRSEL) build $(OUT)/project/fixture --frozen --dir . --dir "$(abspath core/std)" --grant Stdout --grant Stderr -o $(OUT)/make-fixture
	$(HIRSEL) build $(OUT)/project/journal_hold --frozen -o $(OUT)/fleet_janitor
	chmod 500 $(OUT)/fleet_janitor
	cat $(HERE)/serve.inc $(HERE)/serve.hirsel > $(OUT)/serve.hirsel
	$(R) --runtime-build --target=linux-x86_64 --emit=obj $(OUT)/serve.hirsel > $(OUT)/state/serve.o
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $(HERE)/packed.hirsel > $(OUT)/packed.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_test_platform $(OUT)/packed.o > $(OUT)/packed
	chmod 500 $(OUT)/packed
	cd $(OUT)
	pin=$$(sha256sum packed | cut -d' ' -f1)
	cp packed state/dedicated
	cp packed directory_fork
	cp packed read_fork_point
	cp packed found_fork_bucket
	mkdir -m 700 state/groups state/places
	mkdir -p state/groups/{A,B/data,I} state/places/41/3
	touch state/groups/{A/a,B/data/b,B/a,I/a} state/places/41/3/a
	(
	    cd state
	    ../make-fixture > keys
	    chmod 500 child-place env-place view-place
	    # The start check must accept every Places and Ref row that the linker writes.
	    vars=$$(PLACE_LAW_ENV_A=first python3 -c 'import os, socket; a, b = socket.socketpair(); a.set_inheritable(True); os.environ["HIRSEL_PLACES"] = f"{a.fileno()}:7"; os.execv("./env-place", ["./env-place"])')
	    child=$$(./child-place '--hirsel-exec=host.hdata tool')
	    test "$$vars" = environment
	    test "$$child" = 'exec replies'
	    mkdir -p view/box
	    printf leaf > view/box/leaf
	    printf beyond > beyond
	    ln -s ../beyond view/out
	    test "$$(printf 'Jefe\n' | ./view-place)" = piped
	    coproc VIEW { exec script -qec ./view-place /dev/null; }
	    viewer=$$VIEW_PID
	    exec {answers}<&"$${VIEW[0]}" {secret}>&"$${VIEW[1]}"
	    read -r -t 25 -u "$$answers" line
	    test "$$line" = $$'cancelled\r'
	    # The read drops what was typed before it, so offer the line until one is taken.
	    for _ in {1..40}; do
	        printf 'Jefe\n' >&"$$secret"
	        read -r -t 1 -u "$$answers" line || test $$? -gt 128
	        test "$$line" != $$'opened\r' || break
	    done
	    test "$$line" = $$'opened\r'
	    wait "$$viewer"
	    exec {answers}<&- {secret}>&-
	    test "$$(readlink view/way) $$(stat -c %a view/made)" = 'box/leaf 640'
	    test "$$(cd view && echo *)" = 'box made out way'
	    $(MAKE) -sf "$(abspath tools/pack-host/Makefile)" launch-laws
	    mv dedicated "objects/images/$$pin"
	)

.PHONY: serving-layout-guard
serving-layout-guard:
	@if grep -Pzl 'rt\.(?:load|store|atomic_|zero|copy|wipe)\w*\(\s*[\w.]+(?:\([^()]*\))?(?:\s*\+\s*rt\.offset_of\([^)]+\))?\s*[+-]\s*[0-9]' runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-serving-linux/platform/*.hirsel; then
	    echo "Raw serving field offset. Use the typed layout." >&2
	    exit 1
	else
	    test $$? = 1
	fi
	@if grep -nE '\bjournal_op\b|CustodyNode[^;]*\.(op|assembly|pool)\b|offset_of\(CustodyNode,[[:space:]]*(op|assembly|pool)\)' runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-serving-linux/platform/*.hirsel; then
	    echo "Duplicate CustodyNode op/role fields or journal_op sentinel. Use NodeRole and session_has_op." >&2
	    exit 1
	else
	    test $$? = 1
	fi
	@if grep -Pzl 'type\s+WorkerJob\s*\{[^}]*\b(?:seat|leader|held|ready|exited)\s*:|WorkerJob[^;\n]*\.(?:seat|leader|held|ready|exited)\b|offset_of\(\s*WorkerJob\s*,\s*(?:seat|leader|held|ready|exited)\s*\)' runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-serving-linux/platform/*.hirsel; then
	    echo "Duplicate WorkerJob seat/leader/held or poll-turn ready/exited fields. Use WorkerBinding and WorkerService.events." >&2
	    exit 1
	else
	    test $$? = 1
	fi
	@files=$$(ls runtime/hirsel-{serving-linux,job-broker,job-launcher,prof-native,confine}/*.hirsel runtime/hirsel-serving-linux/platform/*.hirsel runtime/hirsel-job-{broker,launcher}/tests/*.hirsel tools/pack-host/native/supervise_linux.hirsel)
	if grep -Pzl 'rt\.syscall\(\s*(?:436|157,\s*(?:1|4|36|38|39)|72,\s*[^,]+,\s*103[34])\s*,|os_fcntl\(\s*[^,]+,\s*103[34]\s*,' $$files \
	    || grep -Pzl 'rt\.syscall\(\s*319\s*,' $$(grep -vx runtime/hirsel-confine/verify.hirsel <<<"$$files"); then
	    echo "Raw close_range, memfd, seal or prctl call. Use runtime/hirsel-linux-custody." >&2
	    exit 1
	fi
	@if grep -nE '\b(slot\.)?(plan|head)\s*\+\s*[0-9]' tools/pack-host/worker/*.hirsel; then
	    echo "Raw plan head offset. Use the shared PlanHead definition in pool_rows.hirsel." >&2
	    exit 1
	else
	    test $$? = 1
	fi

.PHONY: packed-startup-run
packed-startup-run:
	@test -n "$(OUT)"
	cc -std=c11 -O1 -Wall -Wextra -Werror $(HERE)/packed_startup.c -o $(OUT)/packed-startup
	(
	    cd $(OUT)/state
	    read -r _ _ key _ < keys
	    record=$$(od -An -v -tx1 "objects/assemblies/$$key" | tr -d ' \n')
	    recipe=$${record:0:64}; image=$${record:128:64}; bounds=$${record:256:32}
	    ../pack-check "$$recipe" "$$bounds" "$$image" > startup.plan
	    ../packed-startup ../pack-worker startup.plan "$$image"
	)

.PHONY: packed-startup
packed-startup: serving-layout-guard
	@trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile packed-tree OUT=$(OUT) HIRSEL=$(HIRSEL)
	$(MAKE) -sf $(HERE)/Makefile packed-startup-run OUT=$(OUT) HIRSEL=$(HIRSEL)

.PHONY: packed
packed: serving-layout-guard
	@trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile packed-tree OUT=$(OUT) HIRSEL=$(HIRSEL)
	$(MAKE) -sf $(HERE)/Makefile packed-startup-run OUT=$(OUT) HIRSEL=$(HIRSEL)
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) runtime/hirsel-rt-host/tests/filter.hirsel $(HERE)/laws.hirsel > $(OUT)/laws.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_serving_tests $(OUT)/laws.o > $(OUT)/laws
	chmod 500 $(OUT)/laws
	cc -std=c11 -O1 -Wall -Wextra -Werror $(HERE)/seat_rights.c $(OUT)/direct/runtime.o -pthread -Wl,-z,noexecstack -o $(OUT)/seat-rights
	cat runtime/hirsel-direct-shells/context_prefix.inc $(HERE)/keys.hirsel > $(OUT)/keys.hirsel
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(OUT)/keys.hirsel > $(OUT)/keys.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_map_keys $(OUT)/keys.o > $(OUT)/map-keys
	chmod 500 $(OUT)/map-keys
	awk -f tools/pack-host/worker/rows.awk -v c_header=1 tools/pack-host/check/program/pool_rows.hirsel compiler/hirsel-packed-place/rows.hirsel > $(OUT)/plan_head.h
	cc -O1 -Wall -Wextra -Werror -I$(OUT) tools/pack-host/worker/tests/plan.c -o $(OUT)/plan
	(
	    cd $(OUT)
	    ./laws
	    (
	        cd state
	        image=$$(printf '%064d' 0)
	        touch "quarantine-other"
	        ../laws 3
	        ../pack-check unquarantine "$$image"
	        test -f quarantine-other
	        ../laws 3
	        test -f "quarantine-$$image"
	        ../pack-check unquarantine "$$image"
	        rm quarantine-other
	    )
	    ./laws 2 | ./seat-rights
	    race=$$(mktemp -d race-XXXXXXXX)
	    mkdir -p "$$race/state/objects/images"
	    cp laws "$$race/laws"
	    cc -std=c11 -O1 -Wall -Wextra -Werror -x c - -o "$$race/pack-check" <<'RACE_C'
	    #include <stdint.h>
	    #include <stdio.h>
	    static int put(const char *path, const char *text) {
	        FILE *f = fopen(path, "wb");
	        if (!f) return -1;
	        int ok = fputs(text, f) >= 0 && fclose(f) == 0;
	        return ok ? 0 : -1;
	    }
	    static void replace(const char *img, const char *text) {
	        if (put("objects/images/.tmp", text) == 0) rename("objects/images/.tmp", img);
	    }
	    static void emit_plan(void) {
	        uint64_t hdr[2] = {1, 208};
	        uint8_t body[208] = {0};
	        if (fwrite(hdr, sizeof hdr, 1, stdout) != 1 || fwrite(body, sizeof body, 1, stdout) != 1) return;
	        fflush(stdout);
	    }
	    int main(int argc, char **argv) {
	        if (argc < 4) return 1;
	        FILE *f = fopen("mode", "rb");
	        if (!f) return 1;
	        int mode = fgetc(f);
	        fclose(f);
	        char img[256];
	        snprintf(img, sizeof img, "objects/images/%s", argv[3]);
	        if (mode == '1') return 2;
	        if (mode == '2') return 1;
	        if (mode == '3') { replace(img, "fresh-good"); return 2; }
	        if (mode == '4') { replace(img, "fresh-accept"); emit_plan(); return 0; }
	        if (mode == '5') { put("mode", "1"); replace(img, "replaced-once"); emit_plan(); return 0; }
	        return 1;
	    }
	RACE_C
	    chmod 500 "$$race/laws" "$$race/pack-check"
	    (cd "$$race/state" && ../laws 4)
	    rm -rf "$$race"
	    ./plan ./pack-worker
	    # Only an ancestor of the worker may open its memory, so this shell opens it.
	    place_keys() {
	        exec {memory}<"/proc/$$1/mem"
	        ./map-keys < "/proc/$$1/maps" 3<&"$$memory" | od -An -v -tx8 -w32 | sort > "$$2.keys"
	        exec {memory}<&-
	    }
	    read -r _ _ plain_key _ < state/keys
	    plain_rec=$$(od -An -v -tx1 "state/objects/assemblies/$$plain_key" | tr -d ' \n')
	    plain_img=$${plain_rec:128:64}
	    pin=$$(sha256sum packed | cut -d' ' -f1)
	    hold=$$(sha256sum fleet_janitor | cut -d' ' -f1)
	    none=$$(printf '%064d' 0)
	    pins=$$pin$$pin$$pin$$pin$$pin$$pin$$pin$$hold$$none$$none$$none$$pin$$pin
	    # The bucket value that a fork's helper must not get.
	    coproc TEST { exec env HIRSEL_SERVING_PINS="$$pins" ./host-run "$$PWD/state" dev-launcher "$$PWD/packed" test 21782 2>&1 7< <(printf '\1\0\0\0\0\10\0\0\0\14\0fleet_bucket\125\0\0\0{"AccessKeyId":"AKIDFORKLAW","SecretAccessKey":"law","Token":"","Expiration":"never"}'); }
	    parent=$$TEST_PID
	    channel=$${TEST[0]}
	    passed=0
	    while read -r -t 25 -u "$$channel" line; do
	        printf '%s\n' "$$line" >> messages
	        case "$$line" in
	        W[0-9]*)
	            pid=$${line:1}
	            test "$$(ps -o comm= -p "$$pid")" = pack-worker
	            test "$$(readlink /proc/$$pid/exe)" = "$$PWD/pack-worker"
	            test "$$(ps -o ppid= -p "$$pid" | tr -d ' ')" = "$$parent"
	            place_keys "$$pid" after
	            kill -KILL "$$pid" ;;
	        K[0-9]*)
	            place_keys "$${line:1}" before
	            # Two Places of distinct images run now. Each maps its own objects/images file.
	            test "$$(awk '$$2 == "r-xs" { all++; if ($$6 ~ /\/objects\/images\/[0-9a-f]{64}$$/) { n++; seen[$$5] = 1 } } END { print all + 0, n + 0, length(seen) }' "/proc/$${line:1}/maps")" = '2 2 2'
	            touch state/keys-read ;;
	        S[0-9]*)
	            # Both Places execute the same read-only mapping of the checked inode.
	            test "$$(awk '$$2 == "r-xs" { all++; if ($$6 ~ /\/objects\/images\/[0-9a-f]{64}$$/) { n++; seen[$$5] = 1 } } END { print all + 0, n + 0, length(seen) }' "/proc/$${line:1}/maps")" = '1 1 1'
	            img=$$(awk '$$2 == "r-xs" { print $$6; exit }' "/proc/$${line:1}/maps")
	            rm -f "$$img"
	            printf 'replaced-garbage' > "$$img"
	            touch state/shared-read ;;
	        C1)
	            chmod 0000 "state/objects/images/$$plain_img"
	            touch state/step-1 ;;
	        C2)
	            test -f "state/objects/images/$$plain_img"
	            chmod 0600 "state/objects/images/$$plain_img"
	            cp "state/objects/images/$$plain_img" state/plain.bak
	            printf '\0' | dd of="state/objects/images/$$plain_img" bs=1 conv=notrunc status=none
	            touch state/step-2 ;;
	        C3)
	            test ! -e "state/objects/images/$$plain_img"
	            cp state/plain.bak state/objects/images/.repub
	            mv state/objects/images/.repub "state/objects/images/$$plain_img"
	            touch state/step-3 ;;
	        P5)
	            passed=1
	            test "$$(ps -o comm= -p "$$parent")" = host-run
	            kill -TERM "$$parent"
	            break ;;
	        *xxxxxxxx*) ;;
	        *) echo "$$line" >&2 ;;
	        esac
	    done
	    wait "$$parent"
	    test "$$passed" = 1
	    # Two Places ran at each point. One ran at both, and the other's slot had other tenants between.
	    test "$$(cat before.keys after.keys | wc -l) $$(sort -u before.keys after.keys | wc -l) $$(comm -12 before.keys after.keys | wc -l)" = '4 3 1'
	    grep -Fxq 'pack-check: Exec requires a dedicated process (ExecSpawn, ExecWait, ExecRelease, ExecSignal)' messages
	    for grant in Stdin DirView Env Resolve UdpBind UnixRoot; do
	        grep -Fxq "pack-check: $$grant requires a dedicated process" messages
	    done
	    for message in 'tcp options' 'shared sockets' 'network 16' 'provider replies' 'staged packets' 'one sealed key' 'secret fn 64 123 true true' '100 100 100 250 250 250' 'finished samples'; do
	        test "$$(grep -Fxc "place[000000000000004b] stdout: $$message" messages)" = 2
	    done
	    for id in 4c 4e; do
	        sed -n "s/^place\[00000000000000$$id\] stdout: //p" messages | diff state/http.want -
	    done
	    test "$$(grep -F 'place[000000000000004d] stdout: ' messages)" = 'place[000000000000004d] stdout: abandoned 200 7'
	    for id in 41 42; do
	        letter=a
	        if [[ $$id == 42 ]]; then letter=b; fi
	        prefix="place[00000000000000$$id]"
	        grep -Fxq "$$prefix stdout: $$letter" messages
	        grep -Fxq "$$prefix stderr: $$letter" messages
	    done
	    ! grep -Fq ' trace:' messages
	)
	echo 'Dedicated and packed custody laws passed'

# One worker over ROUNDS starts and stops. Its memory points, written at 1, 2, 4 and on
# up to ROUNDS, go to REPORTS/CASE.points, and as JSON lines to REPORTS/CASE.jsonl. The
# case `leak` must show growth.
CASES ?= same turn leak
ROUNDS ?= 4096
.PHONY: packed-memory
packed-memory:
	@test -n "$(REPORTS)"
	mkdir -p "$(REPORTS)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile packed-tree OUT=$(OUT) HIRSEL=$(HIRSEL)
	$(MAKE) -sf $(HERE)/Makefile packed-rounds OUT=$(OUT) REPORTS="$(REPORTS)" CASES="$(CASES)" ROUNDS=$(ROUNDS)

.PHONY: packed-rounds
packed-rounds:
	@reports=$$(realpath "$(REPORTS)")
	cd $(OUT)
	pin=$$(sha256sum packed | cut -d' ' -f1)
	rounds=$$(mktemp -d rounds-XXXXXXXX)
	cp host-run pack-check "$$rounds/"
	cp packed "$$rounds/pack-worker"
	for case in $(CASES); do
	    state=$$PWD/$$rounds/$$case
	    cp -R state "$$state"
	    printf '%s%s' "$${case:0:1}" $(ROUNDS) > "$$state/rounds"
	    coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$pin$$pin$$pin$$pin$$pin$$pin" "$$rounds/host-run" "$$state" dev-launcher "$$PWD/packed" test 21782 2>&1; }
	    parent=$$TEST_PID
	    channel=$${TEST[0]}
	    passed=0
	    while read -r -t 3600 -u "$$channel" line; do
	        case "$$line" in
	        P5) passed=1; break ;;
	        place\[*|'Cancelled at 0') ;;
	        *) echo "$$line" >&2 ;;
	        esac
	    done
	    if test "$$(ps -o comm= -p "$$parent")" = host-run; then kill -TERM "$$parent"; fi
	    wait "$$parent" || test "$$passed" = 1
	    cp "$$state/memory" "$$reports/$$case.points"
	    test "$$passed" = 1
	    $(HIRSEL) prof memory "$$reports/$$case.points" > "$$reports/$$case.jsonl"
	    tail -1 "$$reports/$$case.jsonl" | grep -q '"point":"exit"'
	    echo "$$case: $(ROUNDS) rounds"
	done

.PHONY: assembly
assembly:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $(HERE)/packed.hirsel > $(OUT)/test.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_test_platform $(OUT)/test.o >$(OUT)/platform
	chmod 500 $(OUT)/platform
	cp -R $(HERE)/assembly $(OUT)/probe
	$(HIRSEL) build $(OUT)/probe --frozen -o $(OUT)/requests
	mkdir -m700 $(OUT)/state
	$(OUT)/requests >$(OUT)/state/request
	$(MAKE) -sf $(HERE)/Makefile assembly-run OUT=$(OUT) HIRSEL=$(HIRSEL)

.PHONY: assembly-run
assembly-run:
	@kit=$$(dirname "$$(realpath "$(HIRSEL)")")
	helpers=$$kit/toolchain/libexec/hirsel
	compiler=$$("$$kit/hirsel" --version | awk '$$1=="compiler"{print $$2}')
	cd $(OUT)
	pin=$$(sha256sum platform | cut -d' ' -f1)
	worker=$$(sha256sum "$$helpers/assembly-worker" | cut -d' ' -f1)
	packed=$$(sha256sum "$$helpers/packed-place" | cut -d' ' -f1)
	publisher=$$(sha256sum "$$helpers/code_publish" | cut -d' ' -f1)
	control=$$(sha256sum "$$helpers/store_control" | cut -d' ' -f1)
	fork=$$(sha256sum "$$helpers/directory_fork" | cut -d' ' -f1)
	test ! -e state/objects
	mkdir -m700 scratch
	touch store secret
	./platform "$$kit" scratch store secret
	coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$compiler$$worker$$packed$$publisher$$control$$fork" "$$helpers/host-run" "$$PWD/state" dev-launcher "$$PWD/platform" test 21783 2>&1; }
	parent=$$TEST_PID
	channel=$${TEST[0]}
	passed=0
	while read -r -t 120 -u "$$channel" line; do
	    echo "$$line" >> receipt
	    case "$$line" in
	        P10) passed=1; break ;;
	        *) echo "$$line" >&2 ;;
	    esac
	done
	if test "$$(ps -o comm= -p "$$parent")" = host-run; then kill -TERM "$$parent"; fi
	wait "$$parent"
	test "$$passed" = 1
	grep -q 'admission deadline passed' receipt
	grep -q 'expected u8, found core@1/core/String' receipt
	cd state/objects
	records=(assemblies/*)
	images=(images/*)
	test "$${#records[@]}" = 1
	test "$${#images[@]}" = 1
	test "$$(sha256sum images/* | cut -d' ' -f1)" = "$${images[0]#images/}"
	test "$$({ printf '\031\0\0\0\0\0\0\0hirsel.assembly-record.v7\231\0\0\0\0\0\0\0'; cat assemblies/*; } | sha256sum | cut -d' ' -f1)" = "$${records[0]#assemblies/}"
	echo 'Assembly custody laws passed'

.PHONY: catalog-observer
catalog-observer:
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $(HERE)/packed.hirsel > $(OUT)/test.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_test_platform $(OUT)/test.o >$(OUT)/observer
	chmod 500 $(OUT)/observer

.PHONY: catalog
catalog:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile catalog-observer OUT=$(OUT) HIRSEL=$(HIRSEL)
	cp -R $(HERE)/catalog $(OUT)/client-src
	cp -R compiler/hirsel-source $(OUT)/client-src/
	cp compiler/hirsel-cli-args/release_input.hirsel $(OUT)/client-src/program/
	$(HIRSEL) build $(OUT)/client-src/program --frozen --dir source --grant Clock --grant Stdout \
	    --grant 'Net=UnixRoot test /proc/self/cwd;UnixConnect test operator.sock' -o $(OUT)/client
	mkdir -m700 $(OUT)/state
	mkdir $(OUT)/state/source
	cp tools/tests/fixtures/operator-lifecycle/place.hirsel $(OUT)/state/source/main.hirsel
	cp tools/tests/fixtures/operator-lifecycle/place.hdata $(OUT)/state/source/hirsel.hdata
	$(HIRSEL) lock $(OUT)/state/source --offline
	$(MAKE) -sf $(HERE)/Makefile catalog-run OUT=$(OUT) HIRSEL=$(HIRSEL)

.PHONY: catalog-run
catalog-run:
	@kit=$$(dirname "$$(realpath "$(HIRSEL)")")
	helpers=$$kit/toolchain/libexec/hirsel
	compiler=$$("$$kit/hirsel" --version | awk '$$1=="compiler"{print $$2}')
	cd $(OUT)/state
	pin=$$(sha256sum "$$helpers/platform_main" | cut -d' ' -f1)
	worker=$$(sha256sum "$$helpers/assembly-worker" | cut -d' ' -f1)
	packed=$$(sha256sum "$$helpers/packed-place" | cut -d' ' -f1)
	publisher=$$(sha256sum "$$helpers/code_publish" | cut -d' ' -f1)
	control=$$(sha256sum "$$helpers/store_control" | cut -d' ' -f1)
	fork=$$(sha256sum "$$helpers/directory_fork" | cut -d' ' -f1)
	test ! -e objects
	mkdir -p positional/{assets,catalog,groups,places}
	status=0
	(cd positional && exec "$$helpers/platform_main" ctl launcher.sock 1073741824 60000 operator.sock \
	    30000 30000 1048576 1048576 65536 1048576 1 60 60 60 60 100 1000 100 1024 65536 1 60 1073741824 60000 - 1 \
	    1073741824 "$$compiler" "$$(id -u)" - 8388608 1024 8388608 8388608 64 64 "$$PWD" linux-x86_64 1000 4 0 dedicated) || status=$$?
	test "$$status" = 64
	test "$$(find positional | sort | xargs)" = "positional positional/assets positional/catalog positional/groups positional/places"
	HIRSEL_SERVING_PINS="$$pin$$compiler$$worker$$packed$$publisher$$control$$fork" "$$helpers/host-run" "$$PWD" dev-launcher "$$helpers/platform_main" "" 21784 >host.log 2>&1 &
	parent=$$!
	stop_test_host() {
	    if test "$$(ps -o comm= -p "$$parent")" = host-run; then kill -TERM "$$parent"; fi
	    wait "$$parent" || tail -10 host.log >&2
	}
	trap stop_test_host EXIT
	../observer . operator.sock wait
	plan_release() {
	    ../client "$$@" >release
	    revision=$$("$$helpers/fleet_ask" publish - approve <release)
	    test "$${#revision}" = 64
	}
	publish_release() {
	    "$$helpers/fleet_ask" publish "$$revision" approve <release
	}
	refusal="hirsel.ai/s3@2 sha256:f82f4ccb2e12a20fdb84fcf08f3cce97eb1c8fcceface05496e4bd7f940c9e1c is not one of the group's package roots, and --frozen does not fetch (source via:runner@1)"
	plan_release missing missing
	if publish_release >missing.log; then exit 1; fi
	grep -Fq "$$refusal" missing.log
	mv source/main.hirsel valid.hirsel
	printf '%s\n' 'pub fn main() -> u8 { "bad result" }' >source/main.hirsel
	plan_release broken complete
	if publish_release >broken.log; then exit 1; fi
	grep -Fq 'expected `u8`, found `core@1/core/String`' broken.log
	mv valid.hirsel source/main.hirsel
	test ! -e objects/recipes
	plan_release interrupted complete
	test ! -e objects/assemblies
	coproc OPEN { exec ../observer "$$kit/hirsel" - open 2>&1; }
	channel=$${OPEN[0]}
	read -r -u "$$channel" marker
	test "$$marker" = R1
	publish_release >interrupted.log &
	request=$$!
	read -r -u "$$channel" marker
	test "$$marker" = R2
	pid=$$(ps -o pid=,comm= --ppid "$$parent" | awk '$$2=="assembly-worker" {print $$1}')
	test "$$(ps -o ppid= -p "$$pid" | tr -d ' ')" = "$$parent"
	grep -Eq '^CapEff:[[:space:]]+0+$$' /proc/$$pid/status
	grep -Eq '^NoNewPrivs:[[:space:]]+1$$' /proc/$$pid/status
	grep -Eq '^Seccomp:[[:space:]]+2$$' /proc/$$pid/status
	test "$$(ps -o comm= -p "$$pid")" = assembly-worker
	kill -KILL "$$pid"
	if wait "$$request"; then exit 1; fi
	receipt='"request":"([0-9a-f]{32})","operation":"host/[0-9a-f]{32}/\1","revision":"'
	grep -Exq '[{]"member":"interrupted","state":"failed",'"$$receipt$$revision"'","message":"assembly worker exited"[}]' interrupted.log
	test ! -e objects/assemblies
	plan_release ledger complete
	status=0
	publish_release >held.log || status=$$?
	test "$$status" = 75
	grep -Exq '[{]"member":"ledger","state":"held",'"$$receipt$$revision"'","message":"[^"]+","stage":"admission","decision":"[0-9a-f]{64}","asks":\["Dir=\."\][}]' held.log
	decision=$$(grep -oP '"decision":"\K[0-9a-f]{64}' held.log)
	"$$helpers/fleet_ask" publish "$$revision" "$$decision" <release | tee installed.log
	grep -Exq '[{]"member":"ledger","state":"installed",'"$$receipt$$revision"'"[}]' installed.log
	../client ledger observe >before
	plan_release ledger missing "$$revision"
	if publish_release >refused.log; then exit 1; fi
	grep -Fq "$$refusal" refused.log
	../client ledger observe >after
	cmp before after
	test -f objects/assemblies/*
	test "$$(sha256sum objects/images/* | cut -d' ' -f1)" = "$$(basename objects/images/*)"
	test -z "$$(compgen -G 'objects/.work-*')"
	echo "Catalog installed $$(basename objects/assemblies/*) after a worker exit"

# Deploys to a host with a bucket. host-run, the launcher and code_publish are the shipped
# ones. The assembly worker is a stand-in that only lists a synthetic release.
.PHONY: publish
publish:
	@test -n "$(OUT)"
ifeq ($(origin OUT),file)
	scratch="$$PWD/$(OUT)"
	trap 'rm -rf -- "$${scratch:?}"' EXIT
endif
	cp -R $(HERE)/publish $(OUT)/probe
	entry=local/publish_probe@0
	"$(HIRSEL)" build $(OUT)/probe --frozen --entry $$entry/host/main --dir . --grant Clock --grant Random \
	    --grant Tasks --grant Stdin --grant Stdout --grant Stderr --grant Args \
	    --grant 'Net=UnixRoot ctl /proc/self/cwd;UnixConnect ctl launcher.sock;UnixConnect ctl custody.sock' \
	    -o $(OUT)/platform
	"$(HIRSEL)" build $(OUT)/probe --frozen --entry $$entry/worker/main --dir . --grant Stdin --grant Stdout \
	    -o $(OUT)/worker
	"$(HIRSEL)" build $(OUT)/probe --frozen --entry $$entry/bucket/main --dir . --grant Clock --grant Tasks \
	    --grant Stdout --grant 'Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 1-65535' -o $(OUT)/bucket
	$(MAKE) -sf $(HERE)/Makefile publish-run OUT=$(OUT) HIRSEL=$(HIRSEL)

.PHONY: publish-run
publish-run: HELPERS ?= $(KIT)toolchain/libexec/hirsel
publish-run:
	@bin=$(OUT)/kit/toolchain/libexec/hirsel
	mkdir -p "$$bin" $(OUT)/kit/core-packages
	cp "$(HIRSEL)" $(OUT)/kit/hirsel
	cp "$(HELPERS)"/{host-run,code_publish,packed-place,store_control,directory_fork} "$$bin/"
	install -m500 $(OUT)/worker "$$bin/assembly-worker"
	compiler=$$("$(HIRSEL)" --version | awk '$$1=="compiler"{print $$2}')
	cd $(OUT)
	chmod 500 platform
	top=$$PWD
	bin=$$top/kit/toolchain/libexec/hirsel
	pin() { sha256sum "$$1" | cut -d' ' -f1; }
	pins=$$(pin platform)$$compiler$$(pin "$$bin/assembly-worker")$$(pin "$$bin/packed-place")$$(pin "$$bin/code_publish")$$(pin "$$bin/store_control")$$(pin "$$bin/directory_fork")
	good='{"AccessKeyId":"AKIDPUBLISHTEST","SecretAccessKey":"synthetic-publish-key","Token":"","Expiration":"never"}'
	bad=unreadable-publish-key
	sealed() {
	    printf '\1\0\0\0\0\10\0\0\0\14\0fleet_bucket'
	    printf "$$(printf '\\x%02x' $${#1})\0\0\0"
	    printf %s "$$1"
	}
	publisher() { ps -o pid=,comm= --ppid "$$parent" | awk '$$2=="code_publish"{print $$1}'; }
	# Ends the running code_publish while the bucket holds its read.
	kill_publisher() {
	    local tries=0
	    until grep -q '^held objects/recipe/' bucket/log; do
	        tries=$$((tries + 1))
	        if [[ $$tries -ge 300 ]]; then return 1; fi
	        read -r -t 0.1 <> <(:) || true
	    done
	    kill -KILL "$$(publisher)"
	}
	# Runs one host until its test answers. `parent` is that host.
	host() {
	    local mode=$$1 key=$$2 line verdict=
	    printf %s "$$mode" > mode
	    if [[ -n $$key ]]; then
	        exec {said}< <(HIRSEL_SERVING_PINS=$$pins exec "$$bin/host-run" "$$PWD" dev-launcher "$$top/platform" test "$$port" 2>&1 7< <(sealed "$$key"))
	    else
	        exec {said}< <(HIRSEL_SERVING_PINS=$$pins exec "$$bin/host-run" "$$PWD" dev-launcher "$$top/platform" test "$$port" 2>&1 7<&-)
	    fi
	    parent=$$!
	    while read -r -t 120 -u "$$said" line; do
	        printf '%s\n' "$$line" >> messages
	        case "$$line" in
	        *"kill code_publish") kill_publisher || break ;;
	        *"passed $$mode") verdict=passed; break ;;
	        *"failed $$mode"*) break ;;
	        esac
	    done
	    if [[ -z $$verdict ]]; then
	        tail -20 messages >&2
	        end_host
	        return 1
	    fi
	}
	end_host() {
	    if test "$$(ps -o comm= -p "$$parent")" = host-run; then kill -TERM "$$parent"; fi
	    wait "$$parent" || true
	}
	case_run() (
	    port=$$2
	    mkdir -m700 "$$1"
	    cd "$$1"
	    umask 077
	    mkdir bucket
	    exec {store}< <(cd bucket; exec "$$top/bucket" 2> ../bucket.err)
	    server=$$!
	    trap 'if test "$$(ps -o comm= -p "$$server")" = bucket; then kill -TERM "$$server"; fi' EXIT
	    read -r -t 30 -u "$$store" ready
	    test "$$ready" = ready
	    host "$$1" "$$3"
	    if [[ $$1 == lost ]]; then
	        helper=$$(publisher)
	        if [[ -z $$helper ]]; then
	            ps -o pid,ppid,comm,args --ppid "$$parent" >&2
	            echo 'publish: no upload was running' >&2
	            exit 1
	        fi
	        end_host
	        if [[ -e /proc/$$helper ]]; then echo 'publish: the upload outlived its host' >&2; exit 1; fi
	        if grep '^PUT objects/recipe' bucket/log >&2; then exit 1; fi
	        : > bucket/rules
	        host resumed "$$3"
	    elif [[ $$1 == uploads ]]; then
	        # A new host reads what this one published. The bucket keeps running where it moves.
	        end_host
	        mkdir -m700 second
	        mv bucket root second/
	        cd second
	        : > bucket/log
	        host first "$$3"
	    elif [[ $$1 == failures ]]; then
	        end_host
	        host reopened "$$3"
	    fi
	    end_host
	)
	declare -A runs
	case_run uploads 21785 "$$good" & runs[uploads]=$$!
	case_run lost 21786 "$$good" & runs[lost]=$$!
	case_run local 21787 "$$bad" & runs[local]=$$!
	case_run keyless 21788 "" & runs[keyless]=$$!
	case_run badkey 21789 "$$bad" & runs[badkey]=$$!
	case_run unlisted 21790 "" & runs[unlisted]=$$!
	case_run failures 21791 "$$good" & runs[failures]=$$!
	red=0
	for name in "$${!runs[@]}"; do
	    wait "$${runs[$$name]}" || { echo "publish: $$name failed" >&2; red=1; }
	done
	test "$$red" = 0
	if grep -rFq -e synthetic-publish-key -e "$$bad" uploads lost local keyless badkey unlisted failures; then
	    echo 'publish: a key reached a file or an output' >&2
	    exit 1
	fi
	echo 'Fleet bucket publication laws passed'

.PHONY: upload
upload:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf tools/pack-host/Makefile assembly-sources OUT="$(OUT)"
	ws="$(OUT)/assembly"
	"$(HIRSEL)" build "$$ws/program" --frozen --grant Exec=host -o "$(OUT)/assembly-worker"
	mv "$$ws/program" "$(OUT)/worker"
	mkdir "$$ws/program"
	cp $(HERE)/assembly/upload.hdata.in "$$ws/program/hirsel.hdata"
	cp $(HERE)/assembly/upload.hirsel tools/pack-host/assembly/program/fixture.hirsel "$$ws/program/"
	"$(HIRSEL)" lock "$$ws" --offline
	"$(HIRSEL)" build "$$ws/program" --frozen -o "$(OUT)/probe"
	cd "$(OUT)"
	pin=$$(printf '%064d' 0)
	mkdir store
	for mode in disconnect crash retry; do
	    ln -s . store/.assembly-group
	    coproc WORKER { cd store; exec ../assembly-worker unused "$$pin" unused "$$pin" "$$pin"; }
	    pid=$$WORKER_PID
	    input=$${WORKER[0]}
	    output=$${WORKER[1]}
	    case "$$mode" in
	        retry) ./probe <&$$input >&$$output ;;
	        *) ./probe partial <&$$input >&$$output ;;
	    esac
	    if [[ $$mode == crash ]]; then
	        test "$$(ps -o comm= -p "$$pid")" = assembly-worker
	        kill -KILL "$$pid"
	    fi
	    exec {output}>&-
	    rc=0
	    wait "$$pid" || rc=$$?
	    if [[ $$mode == crash ]]; then
	        test "$$rc" = 137
	        test -n "$$(find store -type f -print -quit)"
	    else
	        test "$$rc" = 65
	        test -z "$$(find store -name '.work-*' -print -quit)"
	        if [[ $$mode == disconnect ]]; then test -z "$$(ls -A store)"; fi
	    fi
	done
	mkdir outside
	echo keep > "outside/$$pin"
	for mode in sweep refused-sweep; do
	    ln -s "../../outside/$$pin" "store/bodies/$$pin"
	    if [[ $$mode == refused-sweep ]]; then ln -s ../outside store/images; fi
	    before=$$(find store | sort)
	    ln -s . store/.assembly-group
	    coproc WORKER { cd store; exec ../assembly-worker unused "$$pin" unused "$$pin" "$$pin"; }
	    pid=$$WORKER_PID
	    input=$${WORKER[0]}
	    output=$${WORKER[1]}
	    ./probe "$$mode" <&$$input >&$$output
	    exec {output}>&-
	    rc=0
	    wait "$$pid" || rc=$$?
	    test "$$rc" = 65
	    test "$$(cat "outside/$$pin")" = keep
	    if [[ $$mode == refused-sweep ]]; then
	        test "$$(find store | sort)" = "$$before"
	    else
	        test -z "$$(find store ! -type d -print -quit)"
	    fi
	done

# The system manager delegates the memory controller for this actual host.
SEALED_PORT ?= 21792
.PHONY: sealed-start
sealed-start:
	@test -n "$(OUT)"
	umask 077
	out=$$(realpath "$(OUT)")
	cli=$$(realpath "$(HIRSEL)")
	root=$$(mktemp -d "$$HOME/.cache/hirsel-entries-XXXXXXXX")
	unit=hirsel-entries-$$$$.service
	cleanup_entries() {
	    if test -n "$${parent:-}"; then
	        sudo -n systemctl stop "$$unit" || :
	        wait "$$parent" || tail -5 "$$root/host.log" >&2
	    fi
	    rm -rf -- "$$root" "$$out"
	}
	trap cleanup_entries EXIT
	src=tools/tests/fixtures/operator-lifecycle
	mkdir "$$root/ledger"
	sed 's/_input: Stdin,/early: Secret[Bytes], late: Secret[Bytes], login: Cred, out: Stdout,/; /runner.serve_checked(/i\    check_entries(early, late, login, out)?' "$$src/place.hirsel" > "$$root/ledger/main.hirsel"
	cat $(HERE)/entries.hirsel >> "$$root/ledger/main.hirsel"
	cp -R $(HERE)/beat "$$root/beat"
	sed -e 's/536870912/1073741824/' \
	    -e 's/Stdin/Secret(parameter: "early", source: Sealed("before"), policy: "mac stdout_plain"), Secret(parameter: "late", source: Sealed("after"), policy: "mac"), Cred(parameter: "login", source: "sealed:account", policy: "kdf"), Stdout, Disclose("stdout_plain from vault")/' \
	    "$$src/place.hdata" > "$$root/ledger/hirsel.hdata"
	echo 'pkg_v1.Workspace(apps: [("app.hirsel", "entries")], members: ["ledger", "beat"])' > "$$root/hirsel.hdata"
	cd "$$root"
	mkdir state config operator
	export XDG_CONFIG_HOME=$$root/config XDG_STATE_HOME=$$root/operator
	echo 'pub fn compose() -> List[app.Decl] { let p = app.place("ledger", "ledger"); [app.host(p, app.Process), app.memory(p, 3221225472u64), app.host_program(app.program("beat", "beat"))] }' > app.hirsel
	"$$cli" lock . --offline
	seal() { "$$cli" secret "$$@" --state state; }
	seal init --recovery-recipient de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f
	printf Jefe | seal set before
	printf unrelated | seal set spare
	sudo -n systemd-run --quiet --collect --wait --pipe --same-dir --unit="$$unit" \
	    --uid="$$(id -u)" --gid="$$(id -g)" -p Delegate=yes -p DelegateSubgroup=hirsel-launcher \
	    -p KillMode=mixed -p RuntimeMaxSec=1200 --setenv=HOME="$$HOME" --setenv=XDG_CONFIG_HOME="$$XDG_CONFIG_HOME" \
	    -- "$$cli" host run --state state --ports $(SEALED_PORT) >host.log 2>&1 &
	parent=$$!
	for i in {1..300}; do
	    if "$$cli" login state --local >login.log 2>&1; then break; fi
	    if ! test -d "/proc/$$parent" || test "$$i" = 300; then cat login.log; exit 1; fi
	    sleep .1
	done
	printf initial | seal set after
	printf '\013%.0s' {1..20} | seal rotate after
	printf '%s' '{"AccessKeyId":"AKIDSEALEDLAW","SecretAccessKey":"law","Token":"","Expiration":"never"}' | seal set account
	listen=127.0.0.1:$$(( $(SEALED_PORT) + 1 ))
	deploy() {
	    for i in {1..5}; do
	        if "$$cli" deploy app.hirsel --set deploy.listen.ledger="$$listen" "$$@" --wait --json >reply; then break; else rc=$$?; fi
	        if test "$$rc" != 75 || test "$$i" = 5; then tail -c 1500 reply; exit 1; fi
	        python3 -c 'import json,subprocess,sys; a=next(n["argv"] for n in json.load(open("reply"))["next"] if "--approve" in n["argv"]); assert a[1:3]==["op","decide"]; subprocess.run([sys.argv[1],*a[1:]],check=True)' "$$cli"
	    done
	}
	empty_rows() {
	    "$$cli" call --url "ws://$$listen/hirsel" -- main/rows |
	        python3 -c 'import json,sys; cut=json.load(sys.stdin); assert cut["complete"] and cut["rows"] == [] and cut["value"] == sys.argv[1], cut' "$$1"
	}
	deploy
	"$$cli" status --group ledger --ready --json >before
	"$$cli" status --group beat --ready --json >beat.status
	grep -Eq '^place\[[0-9a-f]{16}\] stderr: beat runs$$' host.log
	empty_rows original
	previous=$$(python3 -c 'import json; print(json.load(open("before"))["result"]["revision"])')
	sed -i 's/"original"/"updated"/' ledger/main.hirsel
	deploy --set deploy.previous_revision="$$previous"
	"$$cli" status --group ledger --ready --json >after
	python3 -c 'import json; a,b=(json.load(open(p))["result"] for p in ("before","after")); assert a["store_id"] == b["store_id"] and a["incarnation"] == b["incarnation"], (a,b)'
	empty_rows updated
	sudo -n systemctl stop "$$unit"
	wait "$$parent"
	parent=
	# Each start logs the disclosed Secret once, after its own ID, and nothing else.
	grep -F ' stdout: ' host.log | cut -c1-22 | sort >told
	test "$$(wc -l <told)" -ge 2
	test -z "$$(uniq -d told)"
	test "$$(grep -Ec '^place\[[0-9a-f]{16}\] stdout: early=<Jefe>$$' host.log)" = "$$(wc -l <told)"
	echo "Live host pre-boot Secret, post-boot rotation, Cred, disclosed output, empty table update and a program without a Runner passed"

# A host with certificate settings runs `certs@1` and serves HTTPS (certs.md, CERT-9). The kit
# also needs certs_host. The host and a private CA share a network namespace that has loopback
# alone, and the host trusts that CA in place of the system's roots. Needs sudo and openssl.
# Every folder above OUT must be private, and the suite leaves its files there.
.PHONY: certs
certs:
	@test -n "$(OUT)"
	umask 077
	cli=$$(realpath "$(HIRSEL)")
	mkdir -p "$(OUT)"
	root=$$(realpath "$(OUT)")
	unit=hirsel-certs-$$$$
	stop_certs() {
	    rc=$$?
	    test "$$rc" = 0 || { tail -c 1500 "$$root/host.log"; cat "$$root/ca/log"; } >&2 || :
	    sudo -n systemctl stop "$$unit.service" "$$unit-ca.service" 2>/dev/null || :
	    wait || :
	}
	trap stop_certs EXIT
	cp -R $(HERE)/acme-ca "$$root/ca"
	cd "$$root"
	"$$cli" lock ca --offline
	"$$cli" build ca --frozen --dir . --grant Args --grant Stdout --grant Clock --grant Random \
	    --grant 'Net=Listen 127.0.0.1/32 1-65535' -o ca/acme-ca
	"$$cli" new app --place >/dev/null
	sed -i 's/pkg_v1.Package(/pkg_v1.Package(apps: [("app.hirsel", "site")],/' app/hirsel.hdata
	cat > app/app.hirsel <<-'END'
	pub fn compose() -> List[app.Decl] {
	    let place = app.place("site", ".")
	    [app.host(place, app.Process), app.memory(place, 3221225472u64),
	        app.place_assets(place, "web", "web"),
	        http.publish(http.site("www.test", place)), http.publish(http.site("*.wild.test", place))]
	}
	END
	"$$cli" lock app --offline
	mkdir state config operator
	export XDG_CONFIG_HOME=$$root/config XDG_STATE_HOME=$$root/operator
	seal() { "$$cli" secret "$$@" --state state; }
	seal init --recovery-recipient de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f
	recipient=$$(seal status | grep -o 'recipient=[0-9a-f]*' | head -1 | cut -d= -f2)
	seal edge-key 1 --recipient "$$recipient" | seal set edge.1 --encrypted
	printf made-up-dns-token | seal set cf
	cat > settings.hdata <<-'END'
	host_v1.Host(
	    edge: Some(EdgeSettings(kek: [1])),
	    certs: Some(CertSettings(
	        directory: Some("https://127.0.0.1:14000/dir"),
	        contact: Some("mailto:ops@www.test"),
	        terms_agreed: Some(true),
	        dns: Some([DnsEntry(name: "wild", provider: Cloudflare(zone_id: "made-up", token: Sealed("cf")))]),
	    )),
	)
	END
	contained() {
	    local name=$$1; shift
	    sudo -n systemd-run --quiet --collect --wait --pipe --same-dir --unit="$$name" \
	        --uid="$$(id -u)" --gid="$$(id -g)" -p PrivateNetwork=yes -p RuntimeMaxSec=1200 "$$@"
	}
	inside() { sudo -n nsenter --net="/proc/$$(systemctl show -P MainPID "$$unit-ca.service")/ns/net" "$$@"; }
	# RFC 8737: the ingress must present the digest the CA expects before the CA is told so.
	validate() {
	    while read -r kind n name digest; do
	        echo "$$kind $$n $$name $$digest" >> log
	        if test "$$kind" = tls-alpn-01; then
	            inside openssl s_client -connect 127.0.0.1:18443 -servername "$$name" -alpn acme-tls/1 </dev/null 2>/dev/null \
	                | openssl x509 -outform DER | od -An -v -tx1 | tr -d ' \n' | grep -q "2b0601050507011f0101ff04220420$$digest" \
	                && touch "proved-$$n" || echo "unproved $$n" >> log
	        fi
	    done
	}
	echo 86400 > ca/lifetime
	(cd ca && contained "$$unit-ca" ./acme-ca 14000 2>&1 | validate) &
	for i in {1..100}; do test -s ca/ca.pem && grep -q ready ca/log && break; sleep .1; done
	host() {
	    contained "$$unit" -p "JoinsNamespaceOf=$$unit-ca.service" -p "After=$$unit-ca.service" \
	        -p "BindReadOnlyPaths=$$root/ca/ca.pem:/etc/ssl/certs/ca-certificates.crt" \
	        -p Delegate=yes -p DelegateSubgroup=hirsel-launcher -p KillMode=mixed \
	        --setenv=HOME="$$HOME" --setenv=XDG_CONFIG_HOME="$$XDG_CONFIG_HOME" \
	        -- "$$cli" host run --state state --ports 18080,18443 --settings settings.hdata >>host.log 2>&1 &
	    parent=$$!
	    for i in {1..300}; do
	        if "$$cli" login state --local >login.log 2>&1; then return; fi
	        if ! test -d "/proc/$$parent"; then break; fi
	        sleep .1
	    done
	    cat login.log >&2
	    return 1
	}
	fetch() { inside curl -sS --max-time 5 --cacert ca/ca.pem --connect-to "$$1:443:127.0.0.1:18443" "https://$$1/"; }
	serial() {
	    inside openssl s_client -connect 127.0.0.1:18443 -servername "$$1" -CAfile ca/ca.pem -verify_hostname "$$1" \
	        -verify_return_error </dev/null 2>/dev/null | openssl x509 -noout -serial
	}
	served() {
	    for i in {1..600}; do
	        if fetch "$$1" 2>fetch.log | grep -q '<title>Hirsel Place</title>'; then return; fi
	        sleep .1
	    done
	    cat fetch.log >&2
	    return 1
	}
	host
	# The first certificate lasts two minutes, so its renewal is due after about 80 seconds.
	echo 120 > ca/lifetime
	for i in {1..5}; do
	    if (cd app && "$$cli" deploy app.hirsel --wait --json) >reply; then break; else rc=$$?; fi
	    if test "$$rc" != 75 || test "$$i" = 5; then tail -c 1500 reply; exit 1; fi
	    python3 -c 'import json,subprocess,sys; a=next(n["argv"] for n in json.load(open("reply"))["next"] if "--approve" in n["argv"]); assert a[1:3]==["op","decide"]; subprocess.run([sys.argv[1],*a[1:]],check=True)' "$$cli" >>approved
	done
	served www.test
	served a.wild.test
	first=$$(serial www.test)
	sudo -n systemctl stop "$$unit.service"
	wait "$$parent" || :
	host
	served www.test
	served a.wild.test
	test "$$(serial www.test)" = "$$first"
	test "$$(grep -c '^order' ca/log)" = 2
	echo 86400 > ca/lifetime
	for i in {1..1200}; do
	    if test "$$(serial www.test)" != "$$first"; then break; fi
	    sleep .1
	done
	test "$$(serial www.test)" != "$$first"
	served www.test
	# Nothing was looked up, and no address outside loopback was tried.
	inside cat /proc/net/snmp > traffic
	counter() { awk -v p="$$1:" -v f="$$2" '$$1==p && !h {split($$0,k); h=1; next} $$1==p {for (i in k) if (k[i]==f) print $$i}' traffic; }
	test "$$(counter Ip OutNoRoutes) $$(counter Udp OutDatagrams)" = '0 0'
	if grep -rq made-up-dns-token host.log state/catalog reply; then exit 1; fi
	cat ca/log
	echo "Exact and wildcard HTTPS, restart and renewal passed"

# Installed Linux CLI, with the catalog helpers plus fleet_pair. Use a private
# parent for the workstation and host even when the checkout is group-writable.
PAIR_PORT ?= 17443
.PHONY: owner-pair
owner-pair:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile catalog-observer OUT=$(OUT) HIRSEL=$(HIRSEL)
	cp -R $(HERE)/owner-pair $(OUT)/client-src
	$(HIRSEL) build $(OUT)/client-src --frozen --dir . --grant Stdout -o $(OUT)/verify
	umask 077
	out=$$(realpath "$(OUT)")
	cli=$$(realpath "$(HIRSEL)")
	helpers=$$(dirname "$$cli")/toolchain/libexec/hirsel
	compiler=$$("$$cli" --version | awk '$$1=="compiler"{print $$2}')
	pin() { sha256sum "$$helpers/$$1" | cut -d' ' -f1; }
	pins="$$(pin platform_main)$$compiler$$(pin assembly-worker)$$(pin packed-place)$$(pin code_publish)$$(pin store_control)$$(pin directory_fork)"
	address=127.0.0.1:$(PAIR_PORT)
	root=$$(mktemp -d "$$HOME/.hirsel-pair-XXXXXXXX")
	stop_pair_host() {
	    if test -n "$${parent:-}"; then
	        if test "$$(ps -o comm= -p "$$parent")" = host-run; then kill -TERM "$$parent"; fi
	        wait "$$parent" || tail -5 "$$root/host.log" >&2
	    fi
	    rm -rf -- "$$root" "$$out"
	}
	trap stop_pair_host EXIT
	cd "$$root"
	mkdir state config workstation
	export XDG_CONFIG_HOME=$$root/config
	(cd state && HIRSEL_SERVING_PINS="$$pins" exec "$$helpers/host-run" "$$PWD" dev-launcher \
	    "$$helpers/platform_main" "host.operator_listen=$$address" 21784) >host.log 2>&1 &
	parent=$$!
	"$$out/observer" state launcher-pair.sock wait
	redeem() { "$$cli" login "$$address" --invitation "$$1" >login.log 2>&1; }
	refused() { local code=0; "$$@" >refused.log 2>&1 || code=$$?; test "$$code" = 75; }
	keys() { "$$cli" host operators --context local --json >inventory.json; }
	"$$cli" login "$$root/state" --local
	cp config/hirsel/contexts.json saved
	for field in founder catalog secret; do
	    "$$cli" host pair copy --context local
	    "$$out/verify" "$$field"
	    refused redeem bad
	    grep -q 'host operators' login.log
	    test -f bad
	    rm bad copy
	done
	"$$cli" host pair owner.invitation --context local
	cp owner.invitation copy
	refused redeem missing
	echo malformed > bad
	refused redeem bad
	rm bad
	"$$out/verify" expired
	refused redeem bad
	grep -q expired login.log
	rm bad
	ln -s owner.invitation bad
	refused redeem bad
	chmod 644 owner.invitation
	refused redeem owner.invitation
	chmod 600 owner.invitation
	chmod 755 config/hirsel
	refused redeem owner.invitation
	chmod 700 config/hirsel
	chmod 644 config/hirsel/contexts.json
	refused redeem owner.invitation
	chmod 600 config/hirsel/contexts.json
	cmp config/hirsel/contexts.json saved
	cmp owner.invitation copy
	keys
	grep -Fq '"keys":[]' inventory.json
	redeem owner.invitation
	test ! -e owner.invitation
	test "$$(stat -c %a config/hirsel)" = 700
	test "$$(stat -c %a config/hirsel/contexts.json)" = 600
	keys
	key=$$("$$out/verify" verify "$$address")
	"$$cli" host show --json >active.json
	"$$cli" ps --context "$$address" --json >selected.json
	cp config/hirsel/contexts.json saved
	refused redeem copy
	grep -q 'host operators' login.log
	test -f copy
	cmp config/hirsel/contexts.json saved
	"$$cli" host operators revoke "$$key" --context local --json >revoked.json
	grep -Fq "$$key" revoked.json
	refused "$$cli" host show --json
	keys
	grep -Fq '"keys":[]' inventory.json
	"$$cli" login "$$root/state" --local
	grep -Fq "$$address" config/hirsel/contexts.json
	refused "$$cli" ps --context "$$address" --json
	"$$cli" host show --json >local.json
	"$$cli" host pair workstation/owner.invitation
	cd workstation
	mkdir config
	cp owner.invitation copy
	XDG_CONFIG_HOME=$$PWD/config redeem owner.invitation
	keys
	second=$$("$$out/verify" fresh "$$address")
	test "$$key" != "$$second"
	XDG_CONFIG_HOME=$$PWD/config "$$cli" host show --json >fresh.json
	"$$cli" host operators revoke "$$second" --context local --json >revoked.json
	XDG_CONFIG_HOME=$$PWD/config refused "$$cli" host show --json
	echo "$$address $$key paired, read, replay refused, revoked, access denied"
