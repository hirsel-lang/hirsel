#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build}")
platform=${2:-linux-x86_64}
cd "$(dirname "$0")/.."
H=$HOME/.cache/hirsel/self-host/hirsel
suffix=
case $platform in
    linux-x86_64)
        out=$PWD/.build
        mkdir -p .build/{runtime,primitives}
        git -C ../.. archive 42318ff09345b3039af8a527e374b430d3115bfb:runtime/hirsel-direct-shells/bare \
            {edwards,scalar,hash,mac}.hirsel | tar -x -C .build/primitives
        cp -r ../../runtime/. .build/runtime/
        cp -R native/adapters/. .build/runtime/hirsel-direct-adapters/
        cp .build/runtime/hirsel-direct-shells/adapters/poly1305.hirsel .build/runtime/hirsel-direct-adapters/bare/
        cp native/services.hirsel .build/runtime/
        patch --quiet -d .build/runtime -p1 <native/resource.patch
        # The packed launcher owns these providers and their lifetime rules.
        sed -i -E 's/\bhirsel_core_(host_connect|host_connect_unix|host_listen|host_op|host_udp_bind|host_udp_send|os_run|secret_drop|secret_hmac_sha256|secret_share|secret_verify_hmac_sha256|secret_wrap|socket_drop)\b/hpr_tape_\1/g; s/pub fn hpr_tape_/fn hpr_tape_/' .build/runtime/hirsel-core-rt/bare/*.hirsel
        ;;
    linux-arm64) out=$PWD/.build/arm64 ;;
    darwin-arm64) out=$PWD/.build/darwin; suffix=-21 ;;
    *) exit 2 ;;
esac
mkdir -p "$out/driver"
cp native/driver/*.hirsel mod/rows.hirsel "$out/driver/"
cp native/driver/hirsel.hcfg.in "$out/driver/hirsel.hcfg"
echo 'pkg_v1.Workspace(members:["driver"])' >"$out/hirsel.hcfg"
{
    echo 'exec_v1.Policy(profiles: ['
    for name in rt-build nm objcopy as ld ar; do
        case $name in
            rt-build) image=$tool ;;
            nm|objcopy) image=$(realpath "$(command -v "llvm-$name$suffix")") ;;
            *) image=$(realpath "$(command -v "$name")") ;;
        esac
        [[ $image != *[\"\\]* && $PWD != *[\"\\]* ]] || exit 1
        printf '("%s", Profile(image: "%s", sha256: "%s", argv0: "%s", args: [[Rest]], env: [], dirs: [("pack", "%s")])),\n' \
            "$name" "$image" "$(sha256sum "$image" | cut -d' ' -f1)" "$name" "$PWD"
    done
    echo '])'
} >"$out/native.hcfg"
(
    cd "$out"
    "$H" lock --offline
    policy='native.hcfg rt-build,nm,objcopy,as,ld,ar'
    "$H" build driver --dir "$OLDPWD" --grant Tasks --grant Stderr --grant "Exec=$policy" -o native-build
    ./native-build "--hirsel-exec=$policy" system "$platform"
)
(
    cd .build/runtime
    # shellcheck source=runtime/inputs.sh
    source inputs.sh
    runtime_inputs "$platform" sdk
    for part in hirsel-direct-adapters/bare/*.hirsel; do
        if [[ $part != */abi.hirsel ]]; then inputs+=("$part"); fi
    done
    inputs+=("hirsel-direct-adapters/platform/${platform%-*}.hirsel")
    for part in hirsel-rt-tls/pq/*.hirsel; do
        if [[ " ${inputs[*]} " != *" $part "* ]]; then inputs+=("$part"); fi
    done
    "$tool" --runtime-build --emit=obj --target="$platform" "${inputs[@]}" services.hirsel operator/*.hirsel >"$out/core.o"
)
if [[ $platform != linux-x86_64 ]]; then exit 0; fi
for op in os_run_with_sources os_run_without_digest os_run_with_units os_run_foreign_with_sources os_directory_ops host_op host_io hostfile_drop host_stat host_rename host_rename_dir env_get; do
    echo "hirsel_core_$op hpr_core_$op"
done >.build/host.names
objcopy --redefine-syms=.build/host.names .build/core.o
cc -c native/init.S -o .build/init.o
ld -r .build/{core,system,init,pools,loader/registry}.o -o .build/packed-core.o
native/decode.sh
ar rcsD .build/ordinary.a.new .build/{packed-core,kernel,entry.c.pic}.o
mv .build/ordinary.a{.new,}
