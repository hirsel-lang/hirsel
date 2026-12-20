#!/usr/bin/env bash
set -euo pipefail
step=system
platform=linux-x86_64
extra=()
case ${1:?expected rt-build or check} in
    kernel|static|retire|live|serving|places) step=$1 ;;
    stage) tool=$(realpath -e "${2:?rt-build}"); platform=${3:-linux-x86_64} ;;
    targets)
        step=$1; tool=$(realpath -e "${2:?rt-build}"); extra=("$tool")
        workdir=$(realpath -m "${3:-tools/pack-host/.build/targets}") ;;
    density)
        step=$1
        density_host=$(realpath -e "${2:?pack-host binary}")
        workdir=$(realpath -e "${3:?compiled cohort fixtures}")
        case ${4:-} in
            arm64) platform=linux-arm64 ;;
            "") ;;
            *) exit 2 ;;
        esac
        extra=("$density_host") ;;
    loaded) step=$1; extra=("${2:-cranelift}") ;;
    embedded) step=$1; extra=("$(realpath -e "${2:?helper}")" "${3:?expected digest}" "${DELEGATED_PARENT:-/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)}") ;;
    cohort)
        step=$1; extra=("$(realpath -m "${2:?fixture directory}")")
        case ${3:-x86_64-unknown-linux-gnu} in
            x86_64-unknown-linux-gnu) ;;
            aarch64-unknown-linux-gnu) platform=linux-arm64 ;;
            aarch64-apple-darwin) platform=darwin-arm64 ;;
            *) exit 2 ;;
        esac ;;
    *) tool=$(realpath "$1")
       if [[ ${2:-} == fips204 ]]; then step=fips204; else platform=${2:-linux-x86_64}; fi ;;
esac
cd "$(dirname "$0")/.."
H=$HOME/.cache/hirsel/self-host/hirsel
suffix=
out=$PWD/.build/check-$step
compiler=gcc
section=objcopy
work=$PWD
caller=
case $step in
    targets)
        work=$workdir
        mkdir -p "$work"
        names=(build-runtime rt-build nm objdump cmp cat) ;;
    density)
        work=$workdir
        names=(nc fuser readlink ls cat getconf)
        if [[ $platform == linux-arm64 ]]; then names+=(qemu); else names+=(density-host); fi ;;
    serving)
        names=(host-cli cc install git host fixtures nc fuser readlink cat)
        extra=("compiler-$(sha256sum "$H" | cut -d' ' -f1).sock") ;;
    live) names=(host-cli live-host chmod) ;;
    loaded) names=(host-cli cc archive); caller=',("PLACE_FIXTURE",Caller)' ;;
    embedded) names=(host-cli install); caller=',("EMB_FIXTURE",Caller),("EMB_PARENT",Caller),("EMB_DIGEST",Caller)' ;;
    places) names=(host-cli cc install live-host pins nc fuser readlink cat find ps readelf listener ln); caller=',("PLACE_FIXTURE",Caller)' ;;
    cohort)
        work=${extra[0]}
        names=(host-cli pins ln)
        mkdir -p "$work"/{pin,source}
        mkdir -p "$work/libraries/programs"
        git -C ../.. archive 393fe697:core core std | tar -x -C "$work/libraries"
        git -C ../.. archive 393fe697:core/programs runner store claim_rule | tar -x -C "$work"
        cp -R mod integration/guest.hirsel "$work/"
        cp integration/pin.hirsel "$work/pin/main.hirsel"
        cp integration/pin.hcfg.in "$work/pin/hirsel.hcfg"
        cp "integration/$step.hcfg.in" "$work/source/hirsel.hcfg"
        ;;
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
        names=(rt-build nm objcopy ar cc hirsel archive)
        if [[ $1 == stage ]]; then names+=(ln host-cli install git tar patch cat cp); fi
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
            linux-arm64) out=$PWD/.build/arm64; compiler=aarch64-linux-gnu-gcc; section=aarch64-linux-gnu-objcopy; names+=(section ld clang) ;;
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
cp native/driver/*.hirsel mod/rows.hirsel host/tests/tape_fixture.hirsel "$out/driver/"
manifest=hirsel
if [[ $step == serving || $step == places || $step == targets ]]; then manifest=serving; fi
cp "native/driver/$manifest.hcfg.in" "$out/driver/hirsel.hcfg"
cp -R ../ci/{tooling,projection} "$out/"
cp ../distribution/{hirsel.hcfg,*.hirsel} "$out/distribution/"
cp ../distribution/programs/generation.hirsel "$out/distribution/programs/"
echo 'pkg_v1.Workspace(members:["driver","tooling","projection","distribution"])' >"$out/hirsel.hcfg"
{
    echo 'exec_v1.Policy(profiles: ['
    for name in "${names[@]}"; do
        args='[[Rest]]'
        env=
        case $name in
            build-runtime) binary=bash; args='[[Lit("'"$PWD"'/../../runtime/build.sh"),Rest]]'; env=',("HIRSEL",Fixed("'"$H"'")),("LC_ALL",Fixed("C"))' ;;
            objdump) binary=llvm-objdump ;;
            rt-build) binary=$tool ;;
            nm|objcopy) binary=llvm-$name$suffix ;;
            archive) binary=llvm-ar$suffix ;;
            ld) if [[ $platform == linux-arm64 ]]; then binary=aarch64-linux-gnu-ld; else binary=ld; fi ;;
            host-cli) binary=${HIRSEL:-$HOME/.hirsel/bin/hirsel}; env=$caller ;;
            pins) binary="env"; args='[[Lit("-i"),Lit("--"),Lit("./pins")]]' ;;
            cc) binary=$compiler ;;
            section) binary=$section ;;
            cross) binary=aarch64-linux-gnu-gcc ;;
            hirsel) binary=$H ;;
            qemu) binary=${QEMU_AARCH64:-qemu-aarch64-static} ;;
            density-host) binary=$density_host ;;
            live-host) binary="env"; args='[[Lit("--"),Lit("./pack-host"),Rest],[Lit("--"),Lit("../pack-host"),Rest]]'; env=',("XDG_CACHE_HOME",Caller),("XDG_STATE_HOME",Caller)' ;;
            nc) args='[[Lit("-N"),Lit("-U"),Lit("places.sock")]]'; binary=nc
                if [[ $step == serving ]]; then args='[[Lit("-N"),Lit("-U"),Lit("module.sock")],[Lit("-N"),Lit("-U"),Lit("'"${extra[0]}"'")]]'; fi ;;
            fuser) args='[[Lit(".")]]'; binary="fuser" ;;
            listener) binary="env"; args='[[Lit("--"),Lit("./listener"),Rest]]' ;;
            fixtures) binary="env"; args='[[Lit("--"),Lit("./fixtures")],[Lit("--"),Lit("./process"),Rest]]' ;;
            host) binary=$PWD/.build/pack-host-static
                if [[ $step == serving ]]; then env=',("PACK_HOST_SOCKET",Caller)'; fi ;;
            fixture) binary="env"; args='[[Lit("-i"),Lit("--"),Lit("./frames")],[Lit("-i"),Lit("--"),Lit("./probe")]]' ;;
            *) binary=$name ;;
        esac
        image=$(realpath -e "$(command -v "$binary")")
        if [[ $name == host-cli || $name == host || $name == density-host || $name == rt-build || $name == qemu ]]; then
            dir=$out/images/$name
            mkdir -p "$dir"
            if [[ $name == host-cli ]]; then
                for path in "${image%/*}"/*; do
                    if [[ $path != "$image" ]]; then ln -sfn "$path" "$dir/"; fi
                done
            fi
            install -m 500 "$image" "$dir/${image##*/}"
            image=$dir/${image##*/}
        fi
        [[ $image != *[\"\\]* && $work != *[\"\\]* && $HOME != *[\"\\]* ]] || exit 1
        printf '("%s", Profile(image: "%s", sha256: "%s", argv0: "%s", args: %s, env: [("PATH",Fixed("/usr/bin:/bin")),("HOME",Fixed("%s"))%s], dirs: [("pack", "%s")])),\n' \
            "$name" "$image" "$(sha256sum "$image" | cut -d' ' -f1)" "$image" "$args" "$HOME" "$env" "$work"
    done
    echo '])'
} >"$out/native.hcfg"
(
    cd "$out"
    "$H" lock --offline
    if [[ $step == kernel ]]; then "$H" test driver --all -j 2; fi
    policy="native.hcfg $(IFS=,; echo "${names[*]}")"
    printf '%s\n' "$policy" >profiles
    "$H" build driver --dir "$work" --grant Tasks --grant Stdin --grant Stdout --grant Stderr --grant "Exec=$policy" -o native-build
    ./native-build "--hirsel-exec=$policy" "$step" "$platform" "$OLDPWD" "$HOME" "${extra[@]}"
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
(cd "$out" && ./native-build "--hirsel-exec=$(<profiles)" ordinary "$platform" "$OLDPWD" "$HOME")

if [[ $1 == stage ]]; then
    stub=
    frameworks=
    if [[ $platform == darwin-arm64 ]]; then
        stub=$(realpath -e "${LIBSYSTEM_TBD:?supply arm64 libSystem.tbd}")
        frameworks=$(realpath -e "${DARWIN_FRAMEWORKS:?Apple framework search directory}")
    fi
    (cd "$out" && ./native-build "--hirsel-exec=$(<profiles)" stage "$platform" "$OLDPWD" "$HOME" \
        "$(sha256sum "$H" | cut -d' ' -f1)" "${DARWIN_HEADERS:-$HOME/.local/share/zig-0.15.2/lib/libc/include/any-macos-any}" "$stub" "$frameworks")
fi
