#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .build/static
ln -sfn "$(cc -print-file-name=libgcc_eh.a)" .build/static/libgcc_s.a
cat >.build/static-cc <<'DRIVER'
#!/usr/bin/env bash
exec cc "$@" -L"$(dirname "$0")/static" -static -no-pie
DRIVER
chmod 700 .build/static-cc
"${HIRSEL:-$HOME/.hirsel/bin/hirsel}" build host --frozen --backend cranelift --runtime "$PWD/.build/ordinary.a" --cc "$PWD/.build/static-cc" -o .build/pack-host-static
