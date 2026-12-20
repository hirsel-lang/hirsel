#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
runtime=.build/ordinary.a
cc -O2 -Wall -Wextra -Werror -I.build integration/retire.c .build/runtime-x86_64-unknown-linux-gnu.a \
    "$runtime" -pthread -lm -ldl -static -o .build/retire-static
.build/retire-static
cc -O2 -Wall -Wextra -Werror -I.build -I.build/pack-runtime integration/ownership.c \
    .build/runtime-x86_64-unknown-linux-gnu.a "$runtime" -pthread -lm -ldl -static -o .build/ownership-static
.build/ownership-static
if [[ -n ${QEMU_AARCH64:-} ]]; then
    aarch64-linux-gnu-gcc -O2 -Wall -Wextra -Werror -I.build -I.build/pack-runtime integration/ownership.c \
        .build/arm64/{runtime-aarch64-unknown-linux-gnu,ordinary}.a -pthread -lm -ldl -static -o .build/arm64/ownership-static
    "$QEMU_AARCH64" .build/arm64/ownership-static
fi
