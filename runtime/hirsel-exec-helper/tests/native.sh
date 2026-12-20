#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
image=${2:+$(realpath "$2")}
emulator=${3:+$(realpath "$3")}
cd -- "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=archive <../hirsel-rt-host/native/linux_amd64.hirsel >"$work/host.a"
if [[ -z $image ]]; then
    "$tool" --runtime-build --emit=obj --entry=hirsel_core_exec_main ./*.hirsel >"$work/helper.o"
    ld -static -e hirsel_core_exec_main "$work/helper.o" "$work/host.a" -o "$work/helper"
elif [[ -z $emulator ]]; then
    ln -s "$image" "$work/helper"
else
    printf '#!/bin/bash\nexec %q %q\n' "$emulator" "$image" >"$work/helper"
    chmod 500 "$work/helper"
fi
"$tool" --runtime-build --emit=obj --entry=hirsel_core_client tests/client.hirsel >"$work/client.o"
"$tool" --runtime-build --emit=obj --entry=hirsel_core_wait_error tests/client.hirsel >"$work/fault.o"
"$tool" --runtime-build --emit=obj --entry=hirsel_core_orphan tests/orphan.hirsel >"$work/orphan.o"
"$tool" --runtime-build --emit=obj tests/worker.hirsel >"$work/worker.o"
# The production embedder includes JOIN. The archive branch predates that wire change.
for source in wire serve client; do
    git show "0fdd42c59b8ebaa98eaeb98c4b9e48bbf16433e7:crates/hirsel-rt-host/src/host/exec_helper/$source.rs"
done >"$work/protocol"
cd -- "$work"
ld -static -e hirsel_core_orphan orphan.o -o orphan
ld -static -e hirsel_core_client client.o host.a -o client
mkdir child
touch child/marker
gcc -static -no-pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_worker worker.o -o child/worker
cp child/worker child/unsafe
cp orphan other
ln -s worker child/linked
chmod 555 orphan child/worker other
chmod 755 child/unsafe
test -z "$(nm -u "${image:-helper}")"
status=0
./helper 3</dev/null || status=$?
test "$status" = 2
sha256sum /bin/cat | cut -d' ' -f1 | xxd -r -p >pin
./client 8<pin 9<protocol
echo 'Exec passed READY identity, rights, pins, read-only images, traversal, framing, argv/env/cwd, limits, stdio, PTY, signals, exit, join, release, adoption and disconnect'

# The first waitid is the startup probe. Fail the next observation, then
# require exactly one WAIT_FAILED and a JOIN that actually closes stdout.
ld -static -e hirsel_core_wait_error fault.o host.a -o fault
mv helper subject
cat >helper <<'WRAPPER'
#!/bin/bash
exec /usr/bin/strace -qq -e trace=waitid -e inject=waitid:error=EIO:when=2 -o waits ./subject
WRAPPER
chmod 500 helper
./fault
grep 'EIO .*INJECTED' waits
echo 'Exec reported WAIT_FAILED once and reaped on JOIN'
