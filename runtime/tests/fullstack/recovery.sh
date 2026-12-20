#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$out"
bare=$src/runtime/hirsel-core-rt/bare
{
    echo 'struct Pair { first: u64, second: u64 }'
    echo 'struct Reply { value: u64, error: u64, written: u64, status: u8, kind: u8 }'
    grep '^struct ReplayStep ' "$bare/record.hirsel" | sed 's/Outcome/Reply/g'
    sed -n '/^struct TapeRequest /,/^}$/p' "$bare/grants.hirsel" | sed 's/Outcome/Reply/g'
    cat "$model"/native/{state,damage,events,provider,trace}.hirsel "$here/recovery.hirsel"
} >recovery-unit.hirsel
for arch in x86_64 arm64; do
    cc=gcc
    if [[ $arch == arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
    "$builder" --runtime-build --emit=obj --target="linux-$arch" <recovery-unit.hirsel >"$arch/recovery.o"
    "$cc" -static -no-pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_recover "$arch/recovery.o" \
        "$kits/linux-$arch/lib/libhirsel_core_rt.a" -o "$arch/recover"
done
for arch in x86_64 arm64; do
    cd "$out/$arch"
    record=(./recover)
    replay=("$qemu" -cpu max ../arm64/recover replay)
    if [[ $arch == arm64 ]]; then
        record=("$qemu" -cpu max ./recover)
        replay=(../x86_64/recover replay)
    fi
    HIRSEL_RECORD=wal.htb "${record[@]}" >recorded
    test "$(wc -c <recorded)" = 64
    test "$(head -c4 wal.htb | xxd -p)" = 00485442
    test "$(od -An -tu2 -j20 -N2 wal.htb | tr -d ' ')" = 36
    sha256sum wal.htb >pin
    mv child/j-4 recovered
    cut -d' ' -f1 pin | xxd -r -p | "${replay[@]}" >replayed
    cmp recorded replayed
    sha256sum -c pin
    rc=0
    head -c32 /dev/zero | "${replay[@]}" >denied || rc=$?
    test "$rc" = 2 && test ! -s denied || exit 1
    echo "$arch WAL file and directory cuts (72 / 277), cross replay, no live provider, wrong pin refused"
    sha256sum recorded replayed wal.htb recovered
    tail -c32 recorded | xxd -p -c32
done
cmp "$out/x86_64/recorded" "$out/arm64/recorded"
