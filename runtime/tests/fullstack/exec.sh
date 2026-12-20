#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$out"
cat "$src/runtime/hirsel-exec-helper/tests/client.hirsel" "$here/supervise.hirsel" | "$builder" --runtime-build --emit=obj --entry=hirsel_core_supervise >client.o
"$builder" --runtime-build --emit=archive <"$src/runtime/hirsel-rt-host/native/linux_amd64.hirsel" >host.a
ld -static -e hirsel_core_supervise client.o host.a -o client

. "$here/launch.sh"
ulimit -c 0
for arch in x86_64 arm64; do
    mkdir "$arch/child"
    cd "$arch"
    cc=gcc
    if [[ $arch == arm64 ]]; then
        cc=aarch64-linux-gnu-gcc
        install -m555 "$qemu" child/emulator
        ln -s child/emulator helper
        cp "$helpers/linux-$arch/hirsel-exec-helper" subject
        engine="$base/precompile-3target/live/linux-arm64/libexec/hirsel/hirsel-precompile"
    else
        cp "$helpers/linux-$arch/hirsel-exec-helper" helper
        engine="$base/precompile/hirsel-precompile"
    fi
    install -m555 "$engine" child/validate
    cat "$abi" "$here/worker.hirsel" | "$builder" --runtime-build --emit=obj --target="linux-$arch" >worker.o
    "$cc" -static -no-pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_worker worker.o \
        "$libs/libhirsel_rt_linux_$arch.a" -o child/worker
    chmod 555 child/worker
    printf OK >child/marker
    (umask 077; head -c32 /dev/urandom >child/key)
    trap 'rm -f -- "$out/$arch/child/key"' EXIT
    chmod 644 child/key
    launch 5 ./worker H=ok </dev/null >reply
    test ! -s reply
    chmod 600 child/key
    head -c72 "$wal" >child/j-4
    for mode in 6 0 1 3 2; do
        {
            byte "$mode"
            if [[ $mode == 2 ]]; then tail -c205 "$wal"; fi
        } | launch "$mode" ./worker H=ok >reply
        test ! -s reply
    done
    rm child/key
    trap - EXIT
    cmp child/j-4 "$wal"
    echo "$arch verified pin and world-readable secret refusal, secret custody, clean exit, TERM, ABRT, KILL after WAL fsync, JOIN"
    cd ..
done
