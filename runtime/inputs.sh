desktop_targets() {
    sdk=$1
    targets=(linux-x86_64)
    if [[ -n $sdk ]]; then
        sdk=$(realpath "$sdk")
        targets+=(linux-arm64 darwin-arm64)
    fi
}

# Run from the runtime directory. The ordinary CLI excludes profiling.
runtime_inputs() {
    local target=$1 mode=$2
    inputs=(hirsel-rt-host/native/*.hirsel hirsel-rt-reactor/native/*.hirsel
            hirsel-rt-contained/bare/*.hirsel
            hirsel-exec-helper/*.hirsel)
    if [[ $mode == ordinary || $mode == sdk ]]; then
        inputs+=(hirsel-prof-native/pages.hirsel)
    else
        inputs+=(hirsel-prof-native/*.hirsel)
    fi
    if [[ $target == darwin-* ]]; then
        inputs=(hirsel-rt-host-darwin/native/*.hirsel
                hirsel-rt-reactor/native/{shared,socket}.hirsel hirsel-rt-reactor/darwin/*.hirsel
                hirsel-exec-helper/{requests,wire}.hirsel hirsel-exec-helper/darwin/*.hirsel
                hirsel-rt-contained/darwin/*.hirsel
                hirsel-prof-native/observation.hirsel hirsel-prof-native/darwin/*.hirsel)
    fi
    inputs+=(hirsel-rt-kernel/{bare,scheduled,host}/*.hirsel
             hirsel-rt-tls/reactor.hirsel hirsel-rt-tls/bare/*.hirsel hirsel-rt-tls/native/*.hirsel
             hirsel-rt-tls/pq/keccak.hirsel hirsel-rt-tls/mldsa/*.hirsel
             hirsel-rt-kernel/platform/"${target#*-}".hirsel
             hirsel-{rt-kernel,core-rt}/platform/"${target%-*}".hirsel)
    inputs+=(hirsel-rt-sim/bare/*.hirsel)
    local file
    for file in hirsel-core-rt/bare/*.hirsel; do
        if [[ $mode == ordinary && ${file##*/} == profiling.hirsel ]]; then continue; fi
        # SDK tools enter through the foreign grant provider, without tape recording.
        if [[ $mode == sdk && ${file##*/} =~ ^(profiling|recording)\.hirsel$ ]]; then continue; fi
        inputs+=("$file")
    done
}
