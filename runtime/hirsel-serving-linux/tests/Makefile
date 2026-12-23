# Linux x86-64. From the repository root with HIRSEL pointing at a prepared kit:
# make -f runtime/hirsel-serving-linux/tests/Makefile packed
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -eu -o pipefail -c
HIRSEL ?= $(HOME)/.cache/hirsel/self-host/hirsel
HERE := runtime/hirsel-serving-linux/tests
OUT := $(shell mkdir -p target && mktemp -d target/custody-XXXXXXXX)
R := $(OUT)/rt/rt-build
KIT := $(dir $(HIRSEL))
COMMON := runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel \
    runtime/hirsel-rt-tls/bare/sha256.hirsel runtime/hirsel-launcher-shell/linux/resolver{,_abi,_image}.hirsel \
    runtime/hirsel-launcher-shell/native/resolve_names.hirsel

.PHONY: packed-tree
packed-tree:
	@test -n "$(OUT)"
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	bash tools/self-hosting/build_helpers.sh "$(KIT)" "$(OUT)/rt" "" "$(OUT)/kit" host-run
	cp $(OUT)/kit/linux-x86_64/libexec/hirsel/{host-run,pack-worker,pack-check} $(OUT)/
	mkdir -m700 $(OUT)/state
	mkdir -p $(OUT)/state/objects/{bodies,annexes,groups,recipes,archives,values,images,assemblies} $(OUT)/project
	cp -R tools/pack-host/{check/.,mod} $(HERE)/fixture \
	    compiler/{hirsel-compiler,hirsel-guest-eval,hirsel-unicode-text,hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-source} $(OUT)/project/
	cp compiler/hirsel-packed-place/admit_serving.hirsel $(OUT)/project/program/
	cp compiler/hirsel-packed-place/{hirsel_mod,hirsel_mod_binding,rows}.hirsel $(OUT)/project/mod/
	sed -i 's/"program"/"fixture", "hirsel-compiler", "hirsel-guest-eval", "hirsel-unicode-text"/' $(OUT)/project/hirsel.hdata
	$(HIRSEL) lock $(OUT)/project --offline
	$(HIRSEL) build $(OUT)/project/fixture --frozen --dir . --grant Stdout --grant Stderr -o $(OUT)/make-fixture
	$(R) --runtime-build --target=linux-x86_64 --emit=obj $(HERE)/serve.hirsel > $(OUT)/state/serve.o
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $(HERE)/packed.hirsel > $(OUT)/packed.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_test_platform $(OUT)/packed.o > $(OUT)/packed
	chmod 500 $(OUT)/packed
	cd $(OUT)
	pin=$$(sha256sum packed | cut -d' ' -f1)
	cp packed state/dedicated
	mkdir -p state/groups/{A,B/data,C,I}
	touch state/groups/{A/a,B/data/b,C/a,B/a,I/a}
	(cd state && ../make-fixture > keys && mv dedicated "objects/images/$$pin")

.PHONY: packed
packed:
	@trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf $(HERE)/Makefile packed-tree OUT=$(OUT) HIRSEL=$(HIRSEL)
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) runtime/hirsel-rt-host/tests/filter.hirsel $(HERE)/laws.hirsel > $(OUT)/laws.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_serving_tests $(OUT)/laws.o > $(OUT)/laws
	chmod 500 $(OUT)/laws
	(
	    cd $(OUT)
	    ./laws
	    pin=$$(sha256sum packed | cut -d' ' -f1)
	    coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$pin$$pin$$pin" ./host-run "$$PWD/state" dev-launcher "$$PWD/packed" test 41782 2>&1; }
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
	            kill -KILL "$$pid" ;;
	        P5)
	            passed=1
	            test "$$(ps -o comm= -p "$$parent")" = host-run
	            kill -TERM "$$parent"
	            break ;;
	        *) echo "$$line" >&2 ;;
	        esac
	    done
	    wait "$$parent"
	    test "$$passed" = 1
	    grep -Fxq 'pack-check: Stdin requires a dedicated process' messages
	    for id in 41 42; do
	        letter=a
	        if [[ $$id == 42 ]]; then letter=b; fi
	        prefix="packed[00000000000000$$id]"
	        grep -Fxq "$$prefix stdout: $$letter" messages
	        grep -Fxq "$$prefix stderr: $$letter" messages
	        grep -Fxq "$$prefix trace:0 0000000000000009 0000000000000000 $$letter" messages
	    done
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
	    coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$pin$$pin$$pin" "$$rounds/host-run" "$$state" dev-launcher "$$PWD/packed" test 41782 2>&1; }
	    parent=$$TEST_PID
	    channel=$${TEST[0]}
	    passed=0
	    while read -r -t 3600 -u "$$channel" line; do
	        case "$$line" in
	        P5) passed=1; break ;;
	        packed\[*|'Cancelled at 0') ;;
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
	test ! -e state/objects
	mkdir -m700 scratch
	touch store secret
	./platform "$$kit" scratch store secret
	coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$compiler$$worker$$packed" "$$helpers/host-run" "$$PWD/state" dev-launcher "$$PWD/platform" test 41783 2>&1; }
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

.PHONY: catalog
catalog:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	$(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $(HERE)/packed.hirsel > $(OUT)/test.o
	$(R) --runtime-link --target=linux-x86_64 --emit=program hirsel_core_test_platform $(OUT)/test.o >$(OUT)/observer
	chmod 500 $(OUT)/observer
	cp -R $(HERE)/catalog $(OUT)/client-src
	cp -R compiler/hirsel-source $(OUT)/client-src/
	cp compiler/hirsel-cli-args/release_input.hirsel $(OUT)/client-src/program/
	sed -n '/^pub fn sort_strings(/,/^}/p' compiler/hirsel-cli-args/app_review_core.hirsel >$(OUT)/client-src/program/app_review_core.hirsel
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
	test ! -e objects
	mkdir -p positional/{assets,catalog}
	status=0
	(cd positional && exec "$$helpers/platform_main" ctl launcher.sock 1073741824 60000 operator.sock \
	    30000 30000 1048576 1048576 65536 1048576 1 60 60 60 60 100 1000 100 1024 65536 1 60 1073741824 60000 - 1 \
	    1073741824 "$$compiler" "$$(id -u)" - 8388608 1024 8388608 8388608 64 64 "$$PWD" linux-x86_64 1000 4 0 dedicated) || status=$$?
	test "$$status" = 64
	test "$$(find positional | sort | xargs)" = "positional positional/assets positional/catalog"
	HIRSEL_SERVING_PINS="$$pin$$compiler$$worker$$packed" "$$helpers/host-run" "$$PWD" dev-launcher "$$helpers/platform_main" "" 41784 >host.log 2>&1 &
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
	refusal="hirsel.ai/s3@2 sha256:2c08ac7047a7671861aa00d1619d709ba25af46ca466a38013b1f93cfbcb2786 is not one of the group's package roots, and --frozen does not fetch (source via:runner@1)"
	plan_release missing missing
	if publish_release >missing.log; then exit 1; fi
	grep -Fq "$$refusal" missing.log
	mv source/main.hirsel valid.hirsel
	printf '%s\n' 'pub fn main() -> u8 { "bad result" }' >source/main.hirsel
	plan_release broken complete
	if publish_release >broken.log; then exit 1; fi
	grep -Fq 'expected u8, found core@1/core/String' broken.log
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
	grep -Fxq '{"member":"interrupted","state":"failed","message":"assembly worker exited"}' interrupted.log
	test ! -e objects/assemblies
	plan_release ledger complete
	publish_release | tee installed.log
	grep -Fxq '{"member":"ledger","state":"installed"}' installed.log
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
	    coproc WORKER { cd store; exec ../assembly-worker unused "$$pin" unused "$$pin"; }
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
	    coproc WORKER { cd store; exec ../assembly-worker unused "$$pin" unused "$$pin"; }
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

.PHONY: upload-traces
upload-traces:
	@test -n "$(OUT)" -a -n "$(TRACES)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf tools/pack-host/Makefile assembly-sources OUT="$(OUT)"
	cat tools/pack-host/assembly/program/fixture.hirsel $(HERE)/assembly/record.hirsel \
	    > "$(OUT)/assembly/program/entry.hirsel"
	"$(HIRSEL)" build "$(OUT)/assembly/program" --frozen --grant Exec=host -o "$(OUT)/capture"
	mkdir -p "$(TRACES)"
	dest=$$(realpath "$(TRACES)")
	cd "$(OUT)"
	for mode in refused aborted restart; do
	    mkdir "$$mode"
	    if [[ $$mode == restart ]]; then
	        coproc RECORDER { cd restart; exec ../capture crash; }
	        pid=$$RECORDER_PID
	        read -r -u "$${RECORDER[0]}" point
	        test "$$point" = staged
	        test "$$(ps -o comm= -p "$$pid")" = capture
	        kill -KILL "$$pid"
	        rc=0
	        wait "$$pid" || rc=$$?
	        test "$$rc" = 137
	        test -n "$$(find restart -type f -path 'restart/.work-*/*' -size 1c -print -quit)"
	    fi
	    (cd "$$mode"; exec ../capture "$$mode") > "$$dest/recipe-upload-$$mode.ndjson"
	done
