SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -euo pipefail -c
MAKEFLAGS += --no-print-directory
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
BUILD ?= $(HOME)/.cache/hirsel-scratch/place-objects
ifndef COMMIT
ifdef BUNDLE
COMMIT := $(shell python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["commit"])' "$(BUNDLE)/bundle.json")
else
COMMIT := $(shell git rev-parse HEAD)
endif
endif
export COMMIT
SOURCE := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export HIRSEL BUILD SOURCE
export HIRSEL_MAX_JOBS := 8

.PHONY: prepare recipes recipe-hub recipe-object deploy driver stage small full inside
prepare:
	@umask 077
	mkdir -p "$(BUILD)/src"
	cp -R "$(SOURCE)"{hub,object,contract,driver,app.hirsel,hirsel.hdata,hirsel.lock} "$(BUILD)/src/"
	cd "$(BUILD)/src"
	$(MAKE) -sf "$(SOURCE)Makefile" -j3 deploy driver

deploy: recipes
	$(MAKE) -sf "$(SOURCE)Makefile" stage

recipes: recipe-hub recipe-object

recipe-hub recipe-object: recipe-%:
	@"$(HIRSEL)" build "$*" --frozen --release --emit recipe --code-store code >"$(BUILD)/$*.hash"

driver:
	@"$(HIRSEL)" build driver --release --frozen --grant Args --grant Tasks --grant Clock --grant Random \
	    --grant Stdout --grant Stderr --grant Stdin --grant 'Net=Connect 127.0.0.1/32 1-65535' -o "$(BUILD)/drive"

stage small full:
	@umask 077
	export XDG_RUNTIME_DIR=/run/user/$$(id -u)
	if [[ $@ == stage ]]; then
	    job=$$(mktemp -d "$(BUILD)/host.XXXXXXXX")
	    printf '%s\n' "$$job" >"$(BUILD)/host-path"
	else
	    job=$$(<"$(BUILD)/host-path")
	fi
	[[ $$job == "$(BUILD)"/host.* && -d $$job ]]
	exec 8>"$$job/run.lock"
	flock -n 8
	systemd-run --user --quiet --collect --wait --pipe --same-dir -p Delegate=yes \
	    -p DelegateSubgroup=hirsel-launcher -p KillMode=mixed -p LimitNOFILE=65536 \
	    -p RuntimeMaxSec=1700 -p TimeoutStopSec=15 --setenv=HOME="$$HOME" \
	    --setenv=HIRSEL_CACHE_DIR="$$HOME/.cache/hirsel" \
	    -- bwrap --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 --ro-bind /etc /etc \
	    --ro-bind "$$(dirname "$$(readlink -f "$(HIRSEL)")")" /kit --ro-bind "$(BUILD)" /build \
	    --ro-bind "$(SOURCE)Makefile" /Makefile --bind "$$HOME/.cache/hirsel" "$$HOME/.cache/hirsel" \
	    --ro-bind /sys /sys --bind /sys/fs/cgroup /sys/fs/cgroup --dev /dev --tmpfs /tmp --chdir /job --unshare-user --uid 0 --gid 0 --cap-drop ALL --unshare-net \
	    --bind "$$job" /job --unshare-pid --proc /proc --die-with-parent -- \
	    $(MAKE) -sf /Makefile HIRSEL=/kit/hirsel BUILD=/build WORK=/job ROW="$@" COMMIT="$(COMMIT)" inside

define decision
import json, sys
r = json.load(open("reply"))
if "the same command resumes" in (r.get("error") or {}).get("message",""):
    print("resume")
elif sys.argv[1]=="75" and r["outcome"]["kind"]=="AwaitDecision":
    m, = [m for m in r["result"]["members"] if m["state"]=="held"]
    if m["member"]!="hub": sys.exit("unexpected decision")
    print(m["operation"], m["decision"])
else:
    sys.exit(str(r.get("error")))
endef

define cold
import json,subprocess,sys
from pathlib import Path
expected=json.load(open("expected"))
if len(set(expected))!=len(expected): sys.exit("duplicate Place birth")
seen={}
more=[]
while True:
    result=json.loads(subprocess.check_output([sys.argv[1],"ps","--json",*more]))["result"]
    seen.update((g["group"],g) for g in result["groups"])
    if not result["after"]: break
    more=["--after",result["after"]]
wrong=[(g,seen.get(g)) for g in expected if seen.get(g,{}).get("health")!="Cold"]
if wrong:
    birth,row=wrong[0]
    sys.exit(f"{len(wrong)} of {len(expected)} not Cold, first {birth}: {row and (row.get('health'),row.get('last_exit'))}")
for pid in subprocess.check_output(["ps","-eo","pid="],text=True).split():
    try: cwd=Path("/proc",pid,"cwd").readlink()
    except FileNotFoundError: continue
    if cwd.name in expected: sys.exit(f"{cwd.name} still has process {pid}")
endef

export decision cold
inside:
	@umask 077
	export XDG_CONFIG_HOME="$(WORK)/config" XDG_STATE_HOME="$(WORK)/data" TMPDIR="$(WORK)"
	cd "$(WORK)"
	mkdir -p state config data run
	export HOME=/job XDG_RUNTIME_DIR=/job/run HIRSEL_OFFLINE=1
	p=/sys/fs/cgroup$$(cut -d: -f3 /proc/self/cgroup)
	p=$${p%/hirsel-launcher}
	echo +memory +pids >"$$p/cgroup.subtree_control"
	host_generation=0
	host_group=
	if [[ "$(ROW)" == stage ]]; then
	    recipient=$$(head -c 32 /dev/urandom | "$(HIRSEL)" secret recovery-public)
	    "$(HIRSEL)" secret init --state state --recovery-recipient "$$recipient" >/dev/null
	fi
	start() {
		host_generation=$$((host_generation + 1))
		host_group="$$p/host-$$host_generation"
		mkdir "$$host_group"
		python3 -c 'import os,sys; os.setxattr(sys.argv[1],"user.delegate",b"1")' "$$host_group"
	    rm -f /job/state/operator.sock
	    : >host.log
	    (echo $$BASHPID >"$$host_group/cgroup.procs"
	     exec "$(HIRSEL)" host run --state "$(WORK)/state" --ports 18880 \
	         --set host.edge.tls=proxy --set host.idle_ms=5000 --set host.places.running=8192) >>host.log 2>&1 &
	    launcher=$$!
	    timeout 90 python3 -c 'import ctypes,os
	lib = ctypes.CDLL(None)
	fd = lib.inotify_init()
	assert lib.inotify_add_watch(fd, b"state", 0x180) >= 0
	while not os.path.exists("state/operator.sock"): os.read(fd,4096)' || { tail -c 1000 host.log >&2; exit 1; }
	}
	trap 'tail -c 1200 host.log >&2' ERR
	start
	if [[ "$(ROW)" == stage ]]; then
	    "$(HIRSEL)" login "$(WORK)/state" --local >/dev/null
	    for stage in {1..5}; do
	        rc=0
	        (cd "$(BUILD)/src" && "$(HIRSEL)" deploy app.hirsel --code-store code \
	            --recipe hub=$$(<"$(BUILD)/hub.hash") --recipe objects=$$(<"$(BUILD)/object.hash") \
	            --set deploy.trusted.hub=true --set deploy.tenant.hub=objects \
	            --set 'deploy.suffix.objects=*.objects.objects.test' --set deploy.listen.hub=127.0.0.1:18881 \
	            --wait --json) >reply || rc=$$?
	        if ((rc == 0)); then break; fi
	        read -r op digest < <(python3 -c "$$decision" "$$rc")
	        if [[ $$op == resume ]]; then continue; fi
	        "$(HIRSEL)" op decide "$$op" --approve "$$digest" --json >decision 2>review
	    done
	    ((rc == 0))
	    "$(HIRSEL)" status --group hub --ready --json >hub-status
	    exit 0
	fi
	"$(HIRSEL)" login "$(WORK)/state" --local >/dev/null
	kit=$$(sha256sum "$(HIRSEL)" | cut -d' ' -f1)
	load=$$(cut -d' ' -f1 /proc/loadavg)
	coproc DRIVER { "$(BUILD)/drive" "$(ROW)" "$(COMMIT)" "$$kit" "$$(hostname)" "$$load"; }
	driver=$$DRIVER_PID
	exec 3<&$${DRIVER[0]} 4>&$${DRIVER[1]}
	while read -r line <&3; do
	    case "$$line" in
	        evicted\ *)
	            printf '%s\n' "$${line#evicted }" >expected
	            if python3 -c "$$cold" "$(HIRSEL)"; then echo ok >&4; else echo refused >&4; fi ;;
	        crash\ *)
	            birth="$${line#crash }"
	            target=
	            for proc in /proc/[0-9]*; do
	                [[ -r "$$proc/cmdline" ]] || continue
	                grep -azqF -- "$$birth" "$$proc/cmdline" || continue
	                pid="$${proc##*/}"
	                [[ "/sys/fs/cgroup$$(cut -d: -f3 "/proc/$$pid/cgroup")" == "$$host_group/"* ]] || continue
	                name=$$(ps -o comm= -p "$$pid") || continue
	                [[ -n $$name && $$name != host-run && $$name != platform_main ]] || continue
	                [[ $$(basename "$$(readlink "$$proc/cwd")") == "$$birth" ]] || continue
	                target="$$pid"
	                break
	            done
	            [[ -n "$$target" ]]
	            /usr/bin/kill -KILL "$$target"
	            echo ok >&4 ;;
	        restart)
	            [[ $$(ps -o comm= -p "$$launcher") == host-run ]]
	            /usr/bin/kill -TERM "$$launcher" || true
	            wait "$$launcher" || true
	            start
	            echo ok >&4 ;;
	        \{*) printf '%s\n' "$$line" ;;
	        *) exit 1 ;;
	    esac
	done
	wait "$$driver"
