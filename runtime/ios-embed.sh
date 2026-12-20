# shellcheck shell=bash
# Sourced by build.sh. The three Apple arm64 slices share the Darwin ABI.
# rt-build emits a macOS object. Locate the platform field by traversing the
# load commands, checking the input architecture, file type and deployment floor.
apple_platform_offset() {
    llvm-objdump --macho --private-headers "$1" | awk '
        $1=="MH_MAGIC_64" && $2=="ARM64" && $5=="OBJECT" { offset=32; end=32+$7 }
        $1=="cmd" { build=($2=="LC_BUILD_VERSION"); if (build) { n++; at=offset+8 } }
        $1=="cmdsize" { offset+=$2 }
        build && $1=="platform" { mac=($2=="macos") }
        build && $1=="minos" { floor=($2=="26.0") }
        END { if (!mac || !floor || n!=1 || !end || offset!=end) exit 1; print at }'
}

apple_embed() {
    local tool=$1 out=$2 work=$3 mode=$4
    shift 4
    if (( !$# )); then set -- aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim; fi
    local triple platform byte offset lib
    local -a inputs=()
    runtime_inputs darwin-arm64 "$mode"
    "$tool" --runtime-build --target=darwin-arm64 --emit=obj "${inputs[@]}" >"$work/apple.o"
    offset=$(apple_platform_offset "$work/apple.o")

    # The mobile libSystem kit adds these pthread and socket entries in
    # tools/buck2/native-toolchain/link_kit.py (IOS_RUNTIME_EXPORTS).
    {
        grep '^_' ../tools/native-toolchain/ios/libSystem.symbols
        printf '%s\n' _pthread_{getspecific,key_create,key_delete,setspecific} _recvfrom
    } | sort -u >"$work/allowed"
    llvm-nm -uj "$work/apple.o" | sort >"$work/imports"
    comm -23 "$work/imports" "$work/allowed" >"$work/forbidden"
    if [[ -s $work/forbidden ]]; then cat "$work/forbidden" >&2; return 1; fi

    grep -oE '(__hirsel_default_embed|hirsel_embed_[a-z0-9_]+)' include/hirsel_rt.h |
        awk -v mode="$mode" 'mode=="embed-gate" || !/^hirsel_embed_gate_/ {print "_" $0}' |
        sort >"$work/required"
    llvm-nm -gj --defined-only "$work/apple.o" | sort >"$work/exports"
    grep -E '^_(__hirsel_default_embed|hirsel_embed_)' "$work/exports" | diff -u "$work/required" -
    for triple; do
        case "$triple" in
            aarch64-apple-darwin) platform=macos; byte='\001' ;;
            aarch64-apple-ios) platform=ios; byte='\002' ;;
            aarch64-apple-ios-sim) platform=iossimulator; byte='\007' ;;
            *) echo "Unsupported Apple embed target: $triple" >&2; return 1 ;;
        esac
        cp "$work/apple.o" "$work/runtime.o"
        printf '%b' "$byte" | dd of="$work/runtime.o" bs=1 seek="$offset" conv=notrunc status=none
        lib=$work/libhirsel_core_rt.a
        llvm-ar --format=darwin rcsD "$lib" "$work/runtime.o"
        llvm-readobj --file-headers --macho-version-min "$lib" | awk -v platform="$platform" '
            /Format: Mach-O arm64/ { arm++ }
            /FileType: Relocatable/ { obj++ }
            /Cmd: LC_BUILD_VERSION/ { cmd++ }
            $1=="Platform:" && $2==platform { target++ }
            $1=="Version:" && $2=="26.0" { floor++ }
            END { exit !(arm==1 && obj==1 && cmd==1 && target==1 && floor==1) }'
        llvm-nm --print-armap "$lib" | awk '$2=="in" && $3=="runtime.o" {print $1}' |
            sort | cmp "$work/exports" -
        mkdir -p "$out/$triple"
        mv "$lib" "$out/$triple/"
        echo "$triple $mode arm64 $platform 26.0, $(wc -l <"$work/required") embed exports"
    done
}
