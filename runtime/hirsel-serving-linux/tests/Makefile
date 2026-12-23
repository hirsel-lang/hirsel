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

.PHONY: packed
packed:
	@test -n "$(OUT)"
	trap 'rm -rf -- "$(OUT)"' EXIT
	$(MAKE) -sf runtime/tests/Makefile OUT=$(OUT)/rt HIRSEL=$(HIRSEL)
	bash tools/self-hosting/build_helpers.sh "$(KIT)" "$(OUT)/rt" "" "$(OUT)/kit" host-run
	cp $(OUT)/kit/linux-x86_64/libexec/hirsel/{host-run,pack-worker,pack-check} $(OUT)/
	mkdir -m700 $(OUT)/state
	mkdir -p $(OUT)/state/objects/{bodies,annexes,groups,recipes,archives,values,images,assemblies} $(OUT)/project
	cp -R tools/pack-host/{check/.,mod} $(HERE)/fixture \
	    compiler/{hirsel-compiler,hirsel-guest-eval,hirsel-unicode-text,hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-source} $(OUT)/project/
	sed -i 's/"program"/"fixture", "hirsel-compiler", "hirsel-guest-eval", "hirsel-unicode-text"/' $(OUT)/project/hirsel.hdata
	$(HIRSEL) lock $(OUT)/project --offline
	$(HIRSEL) build $(OUT)/project/fixture --frozen --dir . --grant Stdout --grant Stderr -o $(OUT)/make-fixture
	$(R) --runtime-build --target=linux-x86_64 --emit=obj $(HERE)/serve.hirsel > $(OUT)/state/serve.o
	for suite in packed laws; do
	    main=hirsel_core_test_platform filter=
	    if [[ $$suite == laws ]]; then
	        main=hirsel_core_serving_tests filter=runtime/hirsel-rt-host/tests/filter.hirsel
	    fi
	    $(R) --runtime-build --emit=obj --target=linux-x86_64 $(COMMON) $$filter $(HERE)/$$suite.hirsel > $(OUT)/$$suite.o
	    $(R) --runtime-link --target=linux-x86_64 --emit=program $$main $(OUT)/$$suite.o > $(OUT)/$$suite
	    chmod 500 $(OUT)/$$suite
	done
	(
	    cd $(OUT)
	    ./laws
	    pin=$$(sha256sum packed | cut -d' ' -f1)
	    cp packed state/dedicated
	    (cd state && ../make-fixture > keys && mv dedicated "objects/images/$$pin")
	    coproc TEST { exec env HIRSEL_SERVING_PINS="$$pin$$pin" ./host-run "$$PWD/state" dev-launcher "$$PWD/packed" test 41782 2>&1; }
	    parent=$$TEST_PID
	    channel=$${TEST[0]}
	    passed=0
	    while read -r -t 25 -u "$$channel" line; do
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
	)
	echo 'Dedicated and packed custody laws passed'
