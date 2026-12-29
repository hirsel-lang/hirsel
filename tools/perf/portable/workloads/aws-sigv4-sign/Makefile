SHELL := /usr/bin/bash
.ONESHELL:
.SHELLFLAGS := -euo pipefail -c

PREFIX ?= $(HOME)/.cache/hirsel-bench-peers/aws-sigv4-sign/install
SRC_ROOT ?= $(HOME)/.cache/hirsel-bench-peers/aws-sigv4-sign/src
BUILD_ROOT := $(PREFIX).build
JOBS ?= 8
STAMP_VALUE := clang-x86-64-v3-lto-aws-c-auth-24bae874ee6964b56f1ccc9aac6cae220f699907

.PHONY: install
install:
	if [[ -f "$(PREFIX)/.stamp" && "$$(cat "$(PREFIX)/.stamp")" == "$(STAMP_VALUE)" \
	   && -f "$(PREFIX)/lib/libaws-c-auth.a" \
	   && -f "$(PREFIX)/include/aws/auth/private/aws_signing.h" ]]; then
	  exit 0
	fi
	PINS=(
	  "aws-c-common|https://github.com/awslabs/aws-c-common.git|c196c71b2b5dcfae842ef3b78d171657473ec93b"
	  "s2n-tls|https://github.com/aws/s2n-tls.git|f916eceb97f8cb298264b1fedfbe6bca9813c9df"
	  "aws-c-cal|https://github.com/awslabs/aws-c-cal.git|236f8fce727775db7481de19ae50ac47a3078af6"
	  "aws-c-compression|https://github.com/awslabs/aws-c-compression.git|f6ec4f41d4e7d4d637a2ccf74db37eaf1518ee01"
	  "aws-c-sdkutils|https://github.com/awslabs/aws-c-sdkutils.git|73b824177cbccd814104a395b59eab638a5c05e5"
	  "aws-c-io|https://github.com/awslabs/aws-c-io.git|a7f60214f6ab6201f882569ece32fbe02446b22f"
	  "aws-c-http|https://github.com/awslabs/aws-c-http.git|8aa5c68b2c662d694de322d5440a35b45cfe5172"
	  "aws-c-auth|https://github.com/awslabs/aws-c-auth.git|24bae874ee6964b56f1ccc9aac6cae220f699907"
	)
	mkdir -p "$(SRC_ROOT)"
	for entry in "$${PINS[@]}"; do
	  IFS='|' read -r name url rev <<< "$$entry"
	  dir="$(SRC_ROOT)/$$name"
	  if [[ ! -d "$$dir/.git" ]]; then
	    git clone --quiet "$$url" "$$dir"
	  fi
	  if [[ "$$(git -C "$$dir" rev-parse HEAD)" != "$$rev" ]]; then
	    git -C "$$dir" fetch --quiet origin "$$rev" || true
	    git -C "$$dir" checkout --quiet "$$rev"
	  fi
	  actual="$$(git -C "$$dir" rev-parse HEAD)"
	  if [[ "$$actual" != "$$rev" ]]; then
	    echo "pin mismatch for $$name: got $$actual expected $$rev" >&2
	    exit 1
	  fi
	done
	AR_BIN="$$(command -v llvm-ar || find /usr/lib -name llvm-ar 2>/dev/null | head -n 1)"
	RANLIB_BIN="$$(command -v llvm-ranlib || find /usr/lib -name llvm-ranlib 2>/dev/null | head -n 1)"
	mkdir -p "$(PREFIX)" "$(BUILD_ROOT)"
	COMMON_ARGS=(
	  "-DCMAKE_BUILD_TYPE=Release"
	  "-DCMAKE_C_COMPILER=clang"
	  "-DCMAKE_AR=$$AR_BIN"
	  "-DCMAKE_RANLIB=$$RANLIB_BIN"
	  "-DCMAKE_C_FLAGS_RELEASE=-O3 -DNDEBUG -march=x86-64-v3 -flto"
	  "-DCMAKE_EXE_LINKER_FLAGS=-flto"
	  "-DCMAKE_INSTALL_PREFIX=$(PREFIX)"
	  "-DCMAKE_PREFIX_PATH=$(PREFIX)"
	  "-DBUILD_TESTING=OFF"
	  "-DBUILD_SHARED_LIBS=OFF"
	)
	build_one() {
	  local name="$$1"
	  shift
	  rm -rf "$(BUILD_ROOT)/$$name"
	  cmake -S "$(SRC_ROOT)/$$name" -B "$(BUILD_ROOT)/$$name" "$${COMMON_ARGS[@]}" "$$@" >/dev/null
	  cmake --build "$(BUILD_ROOT)/$$name" -j "$(JOBS)" >/dev/null
	  cmake --install "$(BUILD_ROOT)/$$name" >/dev/null
	}
	build_one aws-c-common -DENABLE_WERROR=OFF
	build_one s2n-tls -DUNSAFE_TREAT_WARNINGS_AS_ERRORS=OFF -DS2N_USE_CRYPTO_SHARED_LIBS=ON -DS2N_LTO=ON
	build_one aws-c-cal -DENABLE_WERROR=OFF -DUSE_OPENSSL=ON
	build_one aws-c-compression -DENABLE_WERROR=OFF
	build_one aws-c-sdkutils -DENABLE_WERROR=OFF
	build_one aws-c-io -DENABLE_WERROR=OFF
	build_one aws-c-http -DENABLE_WERROR=OFF
	build_one aws-c-auth -DENABLE_WERROR=OFF
	mkdir -p "$(PREFIX)/include/aws/auth/private"
	cp "$(SRC_ROOT)/aws-c-auth/include/aws/auth/private/"*.h "$(PREFIX)/include/aws/auth/private/"
	printf '%s\n' "$(STAMP_VALUE)" > "$(PREFIX)/.stamp"
	rm -rf "$(BUILD_ROOT)"
