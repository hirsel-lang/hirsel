#!/usr/bin/env bash
set -euo pipefail
step=system
platform=linux-x86_64
case ${1:?expected rt-build or check} in
    kernel|static|retire) step=$1 ;;
    *) tool=$(realpath "$1")
       if [[ ${2:-} == fips204 ]]; then step=fips204; else platform=${2:-linux-x86_64}; fi ;;
esac
cd "$(dirname "$0")/.."
H=$HOME/.cache/hirsel/self-host/hirsel
suffix=
out=$PWD/.build/check-$step
compiler=gcc
section=objcopy
case $step in
    kernel) names=(nm readelf hirsel cc fixture) ;;
    static) names=(nm readelf host qemu) ;;
    retire) names=(cc fixture)
        if [[ -n ${QEMU_AARCH64:-} ]]; then names+=(cross qemu); fi ;;
    fips204)
        names=(rt-build objcopy cc cross qemu fixture)
        mkdir -p .build/vectors
        cp -R ../../core/core/tests/vectors/mldsa65/acvp/. .build/vectors/
        cp ../../runtime/hirsel-rt-tls/pq/keccak{,_api}.hirsel .build/vectors/
        ;;
    system)
        names=(rt-build nm objcopy ar cc hirsel)
        case $platform in
            linux-x86_64)
                out=$PWD/.build
                names+=(section as ld)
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
            linux-arm64) out=$PWD/.build/arm64; compiler=aarch64-linux-gnu-gcc; section=aarch64-linux-gnu-objcopy; names+=(section) ;;
            darwin-arm64) out=$PWD/.build/darwin; suffix=-21; compiler=clang-21 ;;
            *) exit 2 ;;
        esac
        mkdir -p "$out/decoder"
        git -C ../.. archive 393fe6973673e474d962f101a0bd6185a92e8ca9 core/core core/std compiler/{hirsel-guest-eval,hirsel-source} \
            crates/hirsel-core-rt/src/data_decode/entry.c | tar -x -C "$out/decoder"
        echo 'pkg_v1.Workspace(members:["hirsel-guest-eval","hirsel-source"])' >"$out/decoder/compiler/hirsel.hcfg"
        ;;
esac
mkdir -p "$out/driver" "$out/distribution/programs"
cp native/driver/*.hirsel mod/rows.hirsel "$out/driver/"
cp native/driver/hirsel.hcfg.in "$out/driver/hirsel.hcfg"
cp -R ../ci/{tooling,projection} "$out/"
cp ../distribution/{hirsel.hcfg,*.hirsel} "$out/distribution/"
cp ../distribution/programs/generation.hirsel "$out/distribution/programs/"
echo 'pkg_v1.Workspace(members:["driver","tooling","projection","distribution"])' >"$out/hirsel.hcfg"
{
    echo 'exec_v1.Policy(profiles: ['
    for name in "${names[@]}"; do
        args='[[Rest]]'
        case $name in
            rt-build) binary=$tool ;;
            nm|objcopy) binary=llvm-$name$suffix ;;
            cc) binary=$compiler ;;
            section) binary=$section ;;
            cross) binary=aarch64-linux-gnu-gcc ;;
            hirsel) binary=$H ;;
            qemu) binary=${QEMU_AARCH64:-qemu-aarch64-static} ;;
            host) binary=$PWD/.build/pack-host-static ;;
            fixture) binary="env"; args='[[Lit("-i"),Lit("--"),Lit("./frames")],[Lit("-i"),Lit("--"),Lit("./probe")]]' ;;
            *) binary=$name ;;
        esac
        image=$(realpath -e "$(command -v "$binary")")
        [[ $image != *[\"\\]* && $PWD != *[\"\\]* && $HOME != *[\"\\]* ]] || exit 1
        printf '("%s", Profile(image: "%s", sha256: "%s", argv0: "%s", args: %s, env: [("PATH",Fixed("/usr/bin:/bin")),("HOME",Fixed("%s"))], dirs: [("pack", "%s")])),\n' \
            "$name" "$image" "$(sha256sum "$image" | cut -d' ' -f1)" "$image" "$args" "$HOME" "$PWD"
    done
    echo '])'
} >"$out/native.hcfg"
(
    cd "$out"
    "$H" lock --offline
    if [[ $step == kernel ]]; then "$H" test driver --all -j2; fi
    policy="native.hcfg $(IFS=,; echo "${names[*]}")"
    printf '%s\n' "$policy" >profiles
    "$H" build driver --dir "$OLDPWD" --grant Tasks --grant Stdin --grant Stdout --grant Stderr --grant "Exec=$policy" -o native-build
    ./native-build "--hirsel-exec=$policy" "$step" "$platform" "$OLDPWD" "$HOME"
    if [[ $step == retire && -n ${QEMU_AARCH64:-} ]]; then
        ./native-build "--hirsel-exec=$policy" ownership linux-arm64 "$OLDPWD" "$HOME"
    fi
)
if [[ $step != system ]]; then exit 0; fi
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
ar rcsD .build/ordinary.a.new .build/{packed-core,kernel,entry.c.pic}.o
mv .build/ordinary.a{.new,}
