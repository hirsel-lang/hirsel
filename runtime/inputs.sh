# shellcheck shell=bash
desktop_targets() {
    sdk=$1
    targets=(linux-x86_64)
    if [[ -n $sdk ]]; then
        sdk=$(realpath "$sdk")
        targets+=(linux-arm64 darwin-arm64)
    fi
}

# LLVM 21 predates the arm64e.x1 platform spelling in the pinned Zig SDK.
llvm21_sdk() {
    sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$1" >"$2"
    test "$(sha256sum "$2" | cut -d' ' -f1)" = 910a756d049a6a6b5750c7301e1d5a5925aa051ed6718dd44af1e8592500ca91
}

# Build the Darwin Sim shell, its descriptor and runtime archive into a new directory $4
# below the checkout with CLI $1, LLVM 21 SDK stub $2 and rt-build $3.
darwin_sim() {
    local cli sdk rt out=$4
    cli=$(realpath "$1") sdk=$(realpath "$2") rt=$(realpath "$3")
    mkdir "$out"
    "$rt" --runtime-build --emit=obj runtime/hirsel-native-tests/launcher.hirsel >"$out/launcher.o"
    cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$out/launcher.o" -o "$out/launch"
    "$cli" build runtime/hirsel-native-tests --frozen -o "$out/driver"
    "$out/launch" "$out/driver" "$out" darwin "$sdk" "$rt" "$cli"
}

# Run from the runtime directory. The ordinary CLI excludes profiling.
runtime_inputs() {
    local target=$1 mode=$2
    if [[ $mode == embed || $mode == embed-gate ]]; then
        inputs=(hirsel-rt-host-darwin/native/{descriptors,paths,socket,sockets,threads}.hirsel
                hirsel-rt-host-darwin/embed/*.hirsel)
    elif [[ $target == darwin-* ]]; then
        inputs=(hirsel-rt-host-darwin/native/*.hirsel
                hirsel-rt-reactor/native/{shared,socket}.hirsel hirsel-rt-reactor/darwin/*.hirsel
                hirsel-exec-helper/{requests,wire}.hirsel hirsel-exec-helper/darwin/*.hirsel
                hirsel-rt-contained/darwin/*.hirsel
                hirsel-prof-native/observation.hirsel hirsel-prof-native/darwin/*.hirsel
                hirsel-rt-kernel/platform/darwin_desktop.hirsel)
    else
        inputs=(hirsel-rt-host/native/*.hirsel hirsel-rt-reactor/native/*.hirsel
                hirsel-rt-contained/bare/*.hirsel
                hirsel-exec-helper/*.hirsel)
        if [[ $mode == ordinary || $mode == sdk ]]; then
            inputs+=(hirsel-prof-native/pages.hirsel)
        else
            inputs+=(hirsel-prof-native/*.hirsel)
        fi
    fi
    inputs+=(hirsel-rt-kernel/{bare,scheduled,host}/*.hirsel)
    if [[ $mode != embed* ]]; then
        inputs+=(hirsel-rt-kernel/observed/charge.hirsel hirsel-rt-tls/reactor.hirsel)
    fi
    inputs+=(hirsel-rt-tls/bare/*.hirsel hirsel-rt-tls/native/*.hirsel
             hirsel-rt-tls/pq/keccak.hirsel hirsel-rt-tls/mldsa/*.hirsel
             hirsel-rt-kernel/platform/"${target#*-}".hirsel
             hirsel-{rt-kernel,core-rt}/platform/"${target%-*}".hirsel)
    inputs+=(hirsel-rt-sim/bare/*.hirsel)
    if [[ $mode != embed* ]]; then
        inputs+=(hirsel-exec-loader/*.hirsel hirsel-exec-loader/"${target%-*}"/*.hirsel)
    fi
    local file
    for file in hirsel-core-rt/bare/*.hirsel; do
        if [[ $mode == ordinary && ${file##*/} == profiling.hirsel ]]; then continue; fi
        if [[ $mode == embed && ${file##*/} == embed_gate.hirsel ]]; then continue; fi
        if [[ $mode == embed* && ${file##*/} == dir_stream.hirsel ]]; then continue; fi
        if [[ ( $mode == sdk || $mode == embed* ) && ${file##*/} =~ ^(profiling|recording)\.hirsel$ ]]; then continue; fi
        inputs+=("$file")
    done
}

# Linux host roles. Keep the order identical to prepared_run.serving_helpers:
# that order also indexes the digests embedded in a staged serving CLI.
serving_programs=(platform_main supervisor fleet_control fleet_ask fleet_link fleet_redeem
                  fleet_dev fleet_sim fleet_janitor local_bucket
                  store_desk store_tool store_control store_retain fleet_pair fleet_join
                  store_seal store_open)
serving_helpers=(host-run host-units "${serving_programs[@]}")
linux_helpers=("${serving_helpers[@]}" executor-supervisor)
