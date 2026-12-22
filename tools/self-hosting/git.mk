SHELL := /bin/bash
HIRSEL ?= hirsel
GIT_REPO ?= ../git
REV ?= HEAD
export HIRSEL GIT_REPO REV

.PHONY: refresh
refresh:
	@set -eu; \
	mkdir -p target; \
	work=$$(mktemp -d target/git-pin.XXXXXXXX); \
	trap 'rm -rf -- "$$work"' EXIT; \
	git -C "$$GIT_REPO" archive "$$REV" git > "$$work/source.tar"; \
	tar -xf "$$work/source.tar" -C "$$work"; \
	(cd "$$work/git" && "$$HIRSEL" lock . --offline && "$$HIRSEL" pack . --frozen -o git.hpkg); \
	mv "$$work/git/git.hpkg" "$$work/"; \
	echo 'pkg_v1.Package(name: "local/git_pin", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])' > "$$work/hirsel.hdata"; \
	echo 'pub fn ready() -> bool { true }' > "$$work/main.hirsel"; \
	(cd "$$work" && "$$HIRSEL" add git.hpkg --as git --allow Dir --package-store store); \
	pin() { "$$HIRSEL" config export "$$1" --json | jq -er '.result.value.dependencies[] | select(.[1].fields.package == "hirsel.ai/git" and .[1].fields.major == 1) | .[1].fields.root | capture("^sha256:(?<hex>[0-9a-f]{64})$$").hex'; }; \
	old=$$(pin compiler/hirsel-cli-args/hirsel.hdata); \
	new=$$(pin "$$work/hirsel.hdata"); \
	file=$$(printf '%s' "$$new" | sed 's|^..|&/|'); \
	mkdir -p "core/vendor/$${file%/*}"; \
	cp "$$work/store/$$file" "core/vendor/$$file"; \
	for manifest in compiler/hirsel-{cli-args,git-workspace,git-impact,git-changes,git-changes/agent}/hirsel.hdata core/net_client/hirsel.hdata tools/{hirsel-ci,perf/cli}/hirsel.hdata; do \
		grep -Fq "sha256:$$old" "$$manifest"; \
		sed "s/sha256:$$old/sha256:$$new/g" "$$manifest" > "$$work/new"; \
		cat "$$work/new" > "$$manifest"; \
	done; \
	for package in compiler core/net_client tools/perf tools/hirsel-ci; do \
		"$$HIRSEL" lock "$$package" --offline --package-store core/vendor; \
	done; \
	if test "$$new" != "$$old"; then rm "core/vendor/$$(printf '%s' "$$old" | sed 's|^..|&/|')"; fi; \
	echo "hirsel.ai/git@1 sha256:$$new"
