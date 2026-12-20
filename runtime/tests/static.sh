static_checks() {
    local arch cc prefix dir name lib pin
    local -a runner flags
    flags=(-std=c11 -O2 -Wall -Wextra -Werror -static -pthread -Wl,-z,noexecstack -Iinclude)
    for arch in x86_64 arm64; do
        runner=()
        prefix=
        if [[ $arch == arm64 ]]; then
            runner=(qemu-aarch64-static -cpu max)
            prefix=aarch64-linux-gnu-
        fi
        cc=${prefix}gcc
        dir=$work/$arch
        mkdir "$dir"
        lib=$out/libhirsel_rt_linux_$arch.a
        echo "Linux $arch"
        for name in grants network workers pool wrap_vectors; do
            local link=$lib
            if [[ $name == wrap_vectors ]]; then
                link=$dir/vectors.o
                ar p "$lib" runtime.o > "$link"
                "${prefix}objcopy" --globalize-symbol=wrap_block --globalize-symbol=wrap_hmac \
                    --globalize-symbol=wrap_tag --globalize-symbol=wrap_payload --globalize-symbol=erase_secret "$link"
            fi
            "$cc" "${flags[@]}" "tests/$name.c" "$link" -o "$out/$name.$arch"
            test -z "$(nm -u "$out/$name.$arch")"
            readelf -lW "$out/$name.$arch" >"$dir/segments"
            if grep -w INTERP "$dir/segments"; then return 1; fi
            nm "$out/$name.$arch" >"$dir/symbols"
            if grep -E ' ((OPEN|LIBRE)?SSL_|EVP_|CRYPTO_)' "$dir/symbols"; then return 1; fi
            mkdir "$dir/$name"
            (cd "$dir/$name" && "${runner[@]}" "$out/$name.$arch")
        done
        (cd "$dir/pool" && sha256sum pool.htb >pin)
    done
    for arch in x86_64 arm64; do
        runner=()
        dir=$work/arm64
        if [[ $arch == arm64 ]]; then
            runner=(qemu-aarch64-static -cpu max)
            dir=$work/x86_64
        fi
        echo "Cross replay on $arch"
        (cd "$dir/pool" && read -r pin _ <pin && "${runner[@]}" "$out/pool.$arch" "$pin" && sha256sum -c pin)
    done
    cp "$work/x86_64/workers"/workers.{htb,trace} "$work/"
    cp "$work/arm64/pool"/pool.{htb,state,arrivals} "$work/"
    cp "$work"/{workers.htb,workers.trace,pool.htb,pool.state,pool.arrivals} "$out/"
    if [[ -n $direct ]]; then
        gcc -static -pthread -Wl,-z,noexecstack "$direct" "$out/libhirsel_rt_linux_x86_64.a" -o "$out/direct"
        test -z "$(nm -u "$out/direct")"
        (cd "$work/x86_64/grants" && DEMO=allowed "$out/direct")
        local status=0
        mkdir "$work/no-key"
        (cd "$work/no-key" && DEMO=allowed "$out/direct") || status=$?
        test "$status" = 103
        echo "Direct static ELF exited 0 with a private demo.key"
    fi
}
