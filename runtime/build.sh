#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
if [[ ${1:-} == --private-faults ]]; then
    shift
    exec bash "$(dirname "$0")/private-faults/build.sh" "$@"
fi
tool=$(realpath "${1:?pass rt-build}")
mkdir -p "${2:?pass output directory}"
out=$(realpath "$2")
cd "$(dirname "$0")"
work=$(mktemp -d "$out/.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
source ./inputs.sh
if [[ ${3:-} == embed || ${3:-} == embed-gate ]]; then
    source ./ios-embed.sh
    apple_embed "$tool" "$out" "$work" "${@:3}"
    exit 0
fi
awk '$3=="kernel+core-rt" {print $1}' hirsel-rt-kernel/symbols.tsv >"$work/kernel"
test "$(wc -l <"$work/kernel")" = 306
for group in "C function" Data; do
    sed -n "/^| $group owner /,/^$/p" hirsel-core-rt/README.md |
        grep -oE "\`[a-z_][a-z_0-9]*\`" | tr -d '`' | sort >"$work/$group"
done
test "$(wc -l <"$work/C function")" = 94
test "$(wc -l <"$work/Data")" = 6
shift 2
slot=
: >"$work/omitted"
if [[ ${1:-} == --slot ]]; then
    slot=$2
    shift 2
    case "$slot" in
        runtime|recording-runtime|prof-runtime|prof-recording-runtime|observed-runtime|observed-recording-runtime|embed-runtime) ;;
        *) echo "unknown runtime slot: $slot" >&2; exit 64 ;;
    esac
    omit=(hirsel-core-rt/bare/embed_gate.hirsel)
    if [[ $slot != embed-runtime ]]; then
        omit+=(hirsel-core-rt/bare/{embed,embed_inputs,embed_launch,embed_text}.hirsel)
    fi
    if [[ $slot != *recording-runtime ]]; then omit+=(hirsel-core-rt/bare/recording.hirsel); fi
    if [[ $slot != prof-* ]]; then omit+=(hirsel-core-rt/bare/profiling.hirsel); fi
    if [[ $slot != observed-* ]]; then omit+=(hirsel-rt-kernel/observed/charge.hirsel); fi
    sed -nE 's/^(@private_kernel +)?pub (fn|const) ([a-zA-Z0-9_]+)[(:].*/\3/p' "${omit[@]}" | sort >"$work/omitted"
fi
if (( !$# )); then set -- linux-x86_64 linux-arm64 darwin-arm64; fi
for target; do
    runtime_inputs "$target" recording
    if [[ -n $slot ]]; then
        printf '%s\n' "${inputs[@]}" | grep -Fxv -f <(printf '%s\n' "${omit[@]}") >"$work/inputs"
        mapfile -t inputs <"$work/inputs"
    fi
    names="nm"
    prefix=
    if [[ $target == darwin-* ]]; then
        names="llvm-nm"
        prefix=_
    fi
    base=libhirsel_rt_${target//-/_}
    lib=$work/$base.a
    "$tool" --runtime-build --emit=archive --target="$target" "${inputs[@]}" >"$lib"
    "$names" -g --defined-only "$lib" >"$work/definitions"
    awk 'NF==3 {print $3}' "$work/definitions" | sort >"$work/$base.exports"
    awk '$2=="T" {print $3}' "$work/definitions" | sed "s/^${prefix}//" | sort >"$work/functions"
    awk '$2~/^[RDS]$/ {print $3}' "$work/definitions" | sed "s/^${prefix}//" | sort >"$work/objects"
    comm -23 "$work/C function" "$work/functions" | comm -23 - "$work/omitted" >"$work/gaps"
    comm -23 "$work/Data" "$work/objects" | comm -23 - "$work/omitted" >>"$work/gaps"
    if test -s "$work/gaps"; then cat "$work/gaps" >&2; exit 1; fi
    test -s "$work/$base.exports"
    # Check the consumer declarations independently from the bare source list.
    awk -v darwin="$prefix" '/^#ifdef __APPLE__/ { apple=1 }
        /^#endif/ { apple=0 }
        /^[a-z0-9_]+ hirsel_(core|embed)_/ && (!apple || darwin) {
            sub(/\(.*/, "", $2); print darwin $2
        }' include/hirsel_rt.h | sort >"$work/abi"
    comm -23 "$work/abi" "$work/$base.exports" | comm -23 - <(sed "s/^/$prefix/" "$work/omitted") >"$work/missing"
    if test -s "$work/missing"; then cat "$work/missing" >&2; exit 1; fi
    uniq -d "$work/$base.exports" >"$work/duplicates"
    if test -s "$work/duplicates"; then cat "$work/duplicates" >&2; exit 1; fi
    sed -nE "s/^(@private_kernel +)?pub (fn|const) ([a-zA-Z0-9_]+)[(:].*/${prefix}\\3/p" "${inputs[@]}" |
        sort | cmp "$work/$base.exports" -
    "$names" --print-armap "$lib" | awk '$2=="in" && $3=="runtime.o" {print $1}' |
        sort | cmp "$work/$base.exports" -
    if [[ $target == linux-* ]]; then
        readelf -WhSr "$lib" >"$work/elf"
        grep -wq '.eh_frame' "$work/elf"
        grep -wq '.rela.eh_frame' "$work/elf"
        grep -wq '.rela.data' "$work/elf"
        if [[ $target == linux-arm64 ]]; then
            grep -q AArch64 "$work/elf"
            section=.text
            triple=aarch64-linux-gnu
            cmp "$work/libhirsel_rt_linux_x86_64.exports" "$work/$base.exports"
        else
            grep -q 'X86-64' "$work/elf"
            objdump -dr "$lib" >"$work/dis"
            grep -wq syscall "$work/dis"
        fi
        nm -u "$lib" >"$work/imports"
        awk '$1=="U" {print $2}' "$work/imports" | sort >"$work/system"
        diff -u <(printf '%s\n' __errno_location close closedir fdopendir freeifaddrs getenv getifaddrs getpid open pthread_create \
            pthread_getspecific pthread_join pthread_key_create pthread_setspecific readdir_r unsetenv write) "$work/system"
    else
        section=__TEXT,__text
        triple=arm64-apple-macos
        llvm-readobj --sections --relocations "$lib" >"$work/macho"
        grep -q 'Format: Mach-O arm64' "$work/macho"
        grep -wq __eh_frame "$work/macho"
        llvm-nm -u "$lib" >"$work/imports"
        if grep -E 'hirsel_' "$work/imports"; then exit 1; fi
        for symbol in kevent64 posix_spawn setrlimit waitpid thread_get_state mach_continuous_time backtrace; do
            grep -qw "_$symbol" "$work/imports"
        done
        # Every function, including local helpers, needs an FDE relocation.
        llvm-nm -an "$lib" | awk '$2~/^[tT]$/ {print $3}' | sort >"$work/text"
        awk '$1=="Section" {frames=($2=="__eh_frame")}
            frames && $5=="ARM64_RELOC_SUBTRACTOR" {subtractor=$1; next}
            frames && $5=="ARM64_RELOC_UNSIGNED" && $1==subtractor {print $7}' "$work/macho" |
            sort | cmp "$work/text" -
    fi
    if [[ $target == *arm64 ]]; then
        llvm-objcopy --dump-section="$section=$work/code" "$lib" "$work/inspect.tmp"
        llvm-objdump -d --disassemble-zeroes --triple="$triple" --mattr=+lse "$lib" >"$work/dis" 2>"$work/diagnostics"
        test "$((4 * $(grep -Ec '^[[:space:]]*[0-9a-f]+:' "$work/dis")))" = "$(wc -c <"$work/code")"
        if test -s "$work/diagnostics"; then cat "$work/diagnostics" >&2; exit 1; fi
        if [[ $target == linux-* ]]; then grep -wq svc "$work/dis"; fi
        if grep -q '<unknown>' "$work/dis"; then exit 1; fi
        grep -iwq fpcr "$work/dis"
    fi
    sed "s/^${prefix}//" "$work/$base.exports" >"$work/plain"
    comm -23 "$work/kernel" "$work/omitted" >"$work/required"
    comm -23 "$work/required" "$work/plain" >"$work/gaps"
    comm -12 "$work/omitted" "$work/plain" >>"$work/gaps"
    if test -s "$work/gaps"; then cat "$work/gaps" >&2; exit 1; fi
    pq=$work/libhirsel_pq_${target//-/_}.a
    "$tool" --runtime-build --emit=archive --target="$target" hirsel-rt-tls/pq >"$pq"
    "$names" -g --defined-only "$pq" | awk '$2=="T" {print $3}' | sed "s/^${prefix}//" | sort >"$work/pq"
    sed -nE 's/^(void|uint64_t) (hirsel_core_[a-z0-9_]+)\(.*/\2/p' hirsel-rt-tls/native/pq.h |
        sort | cmp "$work/pq" -
    test "$(wc -l <"$work/pq")" = 10
    test -z "$(comm -12 "$work/plain" "$work/pq")"
    "$names" -u "$pq" | awk '$1=="U" {print; exit 1}'
    echo "$target $(wc -l <"$work/$base.exports") unique exports, $(wc -l <"$work/required") required kernel and core ABI names, 0 duplicates, 0 internal imports"
done
for target; do
    base=libhirsel_rt_${target//-/_}
    bash hirsel-native-host/build.sh "$tool" "$target" "$work/$base.a" "$work/$base.exports"
done
mv "$work"/*.a "$work"/*.exports "$out/"
