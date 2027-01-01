SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:

members := compiler/hirsel-source compiler/hirsel-unicode-text compiler/hirsel-guest-eval \
           compiler/hirsel-cli-args core/net_client core/programs/claim_rule \
           core/programs/store core/programs/store-history core/programs/runner
net := Net=Listen 127.0.0.1/32 0-65535; Connect 127.0.0.1/32 1-65535; Tls 127.0.0.1 1-65535 Roots=sha256:53906a94010232965ca60d2a9d442f91dd1e70eab302bc5099f527e0db425d85

.PHONY: systems
systems:
	kit=$$(dirname "$$(readlink -f "$(BUNDLE)/toolchain/hirsel")")
	rev=$$(head -1 "$(BUNDLE)/toolchain/revision" 2>/dev/null || head -1 "$$kit/revision")
	[[ "$$rev" =~ ^[0-9a-f]{40}$$ ]] || { echo "missing toolchain revision" >&2; exit 1; }
	repo=$${HIRSEL_REPO_ROOT:-$$(cd "$(WORKLOAD)/../../../../.." && pwd)}
	if [[ ! -f "$$repo/tools/self-hosting/place-client/load.hdata" || ! -d "$$repo/core/vendor" ]]; then
	    kit_sys="$(BUNDLE)/kits/systems"
	    src_rev=$$(awk '$$1 == "source" { print $$2; exit }' "$$kit_sys/kit.manifest")
	    [[ "$$src_rev" == "$$rev" ]] || { echo "stale systems kit ($$src_rev, need $$rev)" >&2; exit 1; }
	    test -x "$$kit_sys/place-serve" && test -x "$$kit_sys/load-client" || exit 1
	    cp "$$kit_sys/place-serve" "$$kit_sys/load-client" .
	    exit 0
	fi
	export HIRSEL_CACHE_DIR=$${HIRSEL_CACHE_DIR:-$$HOME/.cache/hirsel} HIRSEL_MAX_JOBS=$${HIRSEL_MAX_JOBS:-8}
	out=$$PWD
	build=$$(mktemp -d "$$out/ws.XXXXXXXX")
	trap 'rm -r -- "$${build:?}"' EXIT
	if [[ -e "$$repo/.git" ]]; then
	    mkdir "$$build/src"
	    git -C "$$repo" archive "$$rev" tools/self-hosting/place-client $(members) \
	        core/programs/wire/load_stats.hirsel core/vendor | tar -xf - -C "$$build/src"
	    repo=$$build/src
	fi
	cd "$$build"
	cp -a "$$repo/tools/self-hosting/place-client" place-load
	for m in $(members); do cp -a "$$repo/$$m" "$${m##*/}"; done
	cp place-load/load.hdata place-load/hirsel.hdata
	cp place-load/render.hdata hirsel-cli-args/hirsel.hdata
	cp "$$repo/core/net_client/loopback_identity.hirsel" "$$repo/core/programs/wire/load_stats.hirsel" place-load/
	ln -s "$$repo/core/vendor" vendor
	printf 'pkg_v1.Workspace(members: ["place-load"' > hirsel.hdata
	printf ', "%s"' $(notdir $(members)) >> hirsel.hdata
	printf '])\n' >> hirsel.hdata
	"$(HIRSEL)" lock . --offline --package-store vendor
	build_load=("$(HIRSEL)" build place-load --package-store vendor --release --frozen \
	    --set build.root_limit=536870912 --grant Args --grant Clock --grant Random \
	    --grant Tasks --grant Stdout --grant '$(net)')
	"$${build_load[@]}" --grant Telemetry --entry local/place_load@1/main/place_serve -o "$$out/place-serve"
	"$${build_load[@]}" --grant Stderr --entry local/place_load@1/main/place_load -o "$$out/load-client"
