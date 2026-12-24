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
	mkdir "$$work/source"; \
	git -C "$$GIT_REPO" archive "$$REV" > "$$work/source.tar"; \
	tar -xf "$$work/source.tar" -C "$$work/source"; \
	(cd "$$work/source" && "$$HIRSEL" lock . --locked && "$$HIRSEL" pack git --frozen -o git.hpkg); \
	mv "$$work/source/git.hpkg" "$$work/"; \
	echo 'pkg_v1.Package(name: "local/git_pin", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])' > "$$work/hirsel.hdata"; \
	echo 'pub fn ready() -> bool { true }' > "$$work/main.hirsel"; \
	(cd "$$work" && "$$HIRSEL" add git.hpkg --as git --allow Dir,Tasks --package-store store); \
	pin() { "$$HIRSEL" config export "$$1" --json | jq -er '.result.value.dependencies[] | select(.[1].fields.package == "hirsel.ai/git" and .[1].fields.major == 1) | .[1].fields.root | capture("^sha256:(?<hex>[0-9a-f]{64})$$").hex'; }; \
	old=$$(pin compiler/hirsel-cli-args/hirsel.hdata); \
	new=$$(pin "$$work/hirsel.hdata"); \
	roots() { grep -ho 'sha256:[0-9a-f]\{64\}' {compiler,tools/perf,tools/hirsel-ci}/hirsel.lock | sort -u; }; \
	roots > "$$work/before"; \
	cp -R "$$work/store/." core/vendor/; \
	for manifest in compiler/hirsel-{cli-args,git-workspace,git-impact,git-changes,git-changes/agent}/hirsel.hdata tools/{hirsel-ci,perf/cli}/hirsel.hdata; do \
		grep -Fq "sha256:$$old" "$$manifest"; \
		sed "/sha256:$$old/,/authority:/{s/sha256:$$old/sha256:$$new/; s/authority: .*/authority: [Dir, Tasks],/;}" "$$manifest" > "$$work/new"; \
		cat "$$work/new" > "$$manifest"; \
	done; \
	for package in compiler tools/perf tools/hirsel-ci; do \
		"$$HIRSEL" lock "$$package" --offline --package-store core/vendor; \
	done; \
	roots > "$$work/after"; \
	for root in $$(comm -23 "$$work/before" "$$work/after"); do \
		git grep -Fq "$$root" -- '*.hdata' '*.lock' || rm "core/vendor/$$(printf '%s' "$${root#sha256:}" | sed 's|^..|&/|')"; \
	done; \
	echo "hirsel.ai/git@1 sha256:$$new"
