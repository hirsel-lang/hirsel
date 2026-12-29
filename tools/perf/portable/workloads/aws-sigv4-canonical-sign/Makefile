SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/aws-sigv4-canonical-sign
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
HIRSEL_BIN ?= $(root)/hirsel-bin
AUTH_REV = $(AUTH_REV_A)$(AUTH_REV_B)$(AUTH_REV_C)
AUTH_REV_A := 24bae874ee6964b56
AUTH_REV_B := f1ccc9aac6cae220
AUTH_REV_C := f699907
AUTH_TARBALL_SHA256 = $(AUTH_SHA_A)$(AUTH_SHA_B)$(AUTH_SHA_C)$(AUTH_SHA_D)
AUTH_SHA_A := 4ce527d2d9154a54
AUTH_SHA_B := 59a8c6fe8c0bd85a
AUTH_SHA_C := 77f0bff01e03a755
AUTH_SHA_D := a1b009187917c7f5
COMMON_REV := 0e5b51975a16d7ea4f479086b57c8a87bd0d9331
CAL_REV := 2441187f3bdbe0f0fe7fa5dd1736be98227ad556
IO_REV := b4c3aee6032b58bd5b597f3bb518d53d8aa3c1c1
HTTP_REV := 86bf739bc8931f249bc8a61210a7f017f422cefb
SDKUTILS_REV := cbc41ad162f8bc08edc3d345486acc5cfaf68ed3
COMPRESSION_REV := 891312c058e69a4d55f569f79dde1ee221982532
.PHONY: peer check aws-c-auth
peer:
	@mkdir -p "$(cache)"
	rustc --edition 2021 $(flags) "$(root)peer.rs" -o "$(cache)/peer"
	cp "$(cache)/peer" "$(root)peer"
	"$(root)peer" check > "$(root)peer.answers"
check: peer
	@"$(HIRSEL)" fmt --check "$(root)hirsel/main.hirsel" "$(root)hirsel/laws.hirsel"
	@"$(root)peer" generate
	@sha256sum --quiet -c "$(root)corpus.sha256"
	@"$(root)peer" check > "$(root)peer.answers"
	@"$(HIRSEL_BIN)" check > "$(root)hirsel.answers"
	@cmp -s "$(root)peer.answers" "$(root)hirsel.answers"
aws-c-auth:
	@set -e; prefix="$(cache)/aws-prefix"; src="$(cache)/aws-src"; tarroot="$(cache)/aws-tarballs"; mkdir -p "$$prefix" "$$src" "$$tarroot"; \
	  for spec in "aws-c-common $(COMMON_REV)" "aws-c-cal $(CAL_REV)" "aws-c-compression $(COMPRESSION_REV)" "aws-c-io $(IO_REV)" "aws-c-http $(HTTP_REV)" "aws-c-sdkutils $(SDKUTILS_REV)" "aws-c-auth $(AUTH_REV)"; do \
	    set -- $$spec; repo=$$1; rev=$$2; file="$$repo-$$rev.tar.gz"; tar="$$tarroot/$$file"; sha=$$(awk -v f="$$file" '$$2 == f { print $$1 }' "$(root)sources.sha256"); \
	    test -f "$$tar" || curl -fsSL --retry 3 "https://codeload.github.com/awslabs/$$repo/tar.gz/$$rev" -o "$$tar"; echo "$$sha  $$tar" | sha256sum --quiet -c -; d="$$src/$$repo-$$rev"; \
	    test -d "$$d" || { mkdir -p "$$d"; tar -xzf "$$tar" -C "$$d" --strip-components=1; }; \
	    cmake -S "$$d" -B "$$d/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS='-std=c99 -D_DEFAULT_SOURCE -O3 -march=x86-64-v3 -flto' -DCMAKE_INSTALL_PREFIX="$$prefix" -DCMAKE_PREFIX_PATH="$$prefix" -DBUILD_TESTING=OFF -DBUILD_SHARED_LIBS=OFF -DUSE_S2N=OFF -DBYO_CRYPTO=ON; \
	    cmake --build "$$d/build" --target install -j4; \
	  done; \
	  cc -std=c99 -O3 -march=x86-64-v3 -flto -I"$$prefix/include" -c "$(root)aws_peer.c" -o "$$prefix/aws_peer.o"; \
	  nm "$$prefix/lib/libaws-c-auth.a" > "$$prefix/aws-c-auth.nm"; grep -q 'aws_sign_request_aws' "$$prefix/aws-c-auth.nm"
