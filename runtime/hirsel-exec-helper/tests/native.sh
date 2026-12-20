#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive <../hirsel-rt-host/native/linux_amd64.hirsel >"$work/host.a"
cat ./*.hirsel | "$tool" --runtime-build --emit=obj >"$work/helper.o"
"$tool" --runtime-build --emit=obj <tests/client.hirsel >"$work/client.o"
"$tool" --runtime-build --emit=obj <tests/orphan.hirsel >"$work/orphan.o"
cat ../../crates/hirsel-rt-host/src/host/exec_helper/{wire,serve,client}.rs >"$work/protocol"
cd -- "$work"
ld -static -e hirsel_core_orphan orphan.o -o orphan
ld -static -e hirsel_core_exec_main helper.o host.a -o helper
ld -static -e hirsel_core_client client.o host.a -o client
test -z "$(nm -u helper)"
status=0
./helper 3</dev/null || status=$?
test "$status" = 2
sha256sum /bin/cat | cut -d' ' -f1 | xxd -r -p >pin
./client 8<pin 9<protocol
echo 'static exec helper passed identity, pin, launch, pipe, PTY, signal, exit, release, adoption and disconnect laws'
