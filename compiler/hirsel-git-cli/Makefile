HIRSEL ?= hirsel
DEST ?= target/hirsel-git
HTTPS_HOST ?=
HTTPS_PORT ?= 443
HTTPS_TRUST ?= System
export HIRSEL DEST HTTPS_HOST HTTPS_PORT HTTPS_TRUST

.PHONY: install
install:
	@set -eu; \
	test ! -e "$$DEST" && test ! -L "$$DEST" || { echo "Destination already exists: $$DEST" >&2; exit 1; }; \
	mkdir -p target; \
	work=$$(mktemp -d target/git-build.XXXXXXXX); \
	trap 'rm -rf -- "$$work"' EXIT; \
	mkdir "$$work/bin"; \
	if test -n "$$HTTPS_HOST"; then \
		mkdir "$$work/src"; \
		"$$HIRSEL" build tools/distribution/stage --frozen --grant Args --dir . --dir "$$work/src" --grant Stdout --grant Stderr -o "$$work/stage"; \
		"$$work/stage" git-https "$$HTTPS_HOST" "$$HTTPS_PORT" "$$HTTPS_TRUST"; \
		"$$HIRSEL" lock "$$work/src" --offline; \
		pkg="$$work/src/https"; \
	else \
		pkg=compiler/hirsel-git-cli; \
	fi; \
	"$$HIRSEL" build "$$pkg" --frozen --release -o "$$work/bin/hirsel-git"; \
	cp compiler/hirsel-git-cli/README.md "$$work/bin/README.md"; \
	mkdir -p -- "$$(dirname -- "$$DEST")"; \
	mv -nT -- "$$work/bin" "$$DEST"; \
	test ! -e "$$work/bin" || { echo "Destination already exists: $$DEST" >&2; exit 1; }; \
	printf 'Installed %s/hirsel-git\n' "$$DEST"
