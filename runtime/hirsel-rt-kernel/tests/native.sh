#!/usr/bin/env bash
# Run from the repository root. All outputs live under the supplied scratch dir.
set -euo pipefail
export LC_ALL=C
rt=$(realpath "${1:?rt-build executable}")
direct=$(realpath "${2:?hirsel-compiler executable}")
d=$(realpath "${3:?output directory}")
k=runtime/hirsel-rt-kernel
cli=${4:-hirsel}
kernel=$d/libhirsel_rt_linux_x86_64.a
test -s "$kernel"
expect() {
    local rc=0
    "$d/$1" > "$d/$1.stdout" 2> "$d/$1.stderr" || rc=$?
    if [[ $rc != "$2" ]]; then cat "$d/$1.stderr" >&2; echo "$1 exited $rc, expected $2" >&2; exit 1; fi
    echo "$1 exit $rc"
}
"$rt" --runtime-build --emit=obj < "$k/tests/bare.hirsel" > "$d/bare.o"
for entry in kernel_laws overflow_law; do
    cc -nostartfiles -Wl,-e,hirsel_core_$entry -z noexecstack "$d/bare.o" "$kernel" -pthread -o "$d/$entry"
done
expect kernel_laws 0
expect overflow_law 73
src=$k/tests/programs/example.hirsel
"$direct" native-object main:$(wc -c < "$src") < "$src" > "$d/direct.o"
cc -z noexecstack "$d/direct.o" "$kernel" -pthread -o "$d/direct"
expect direct 37
(
    cd runtime
    source ./inputs.sh
    runtime_inputs linux-x86_64 ordinary
    "$rt" --runtime-build --emit=archive --target=linux-x86_64 "${inputs[@]}" >"$d/ordinary.a"
)
mkdir -p "$d/probe"
cp "$k/tests/programs/hirsel.hcfg" "$d/probe/"
build() {
    local name=$1 rc=$2 runtime=$d/ordinary.a
    shift 2
    if [[ $name == stream-* ]]; then
        local check=$1
        shift
        cat "core/front/cases/$name.hirsel" > "$d/probe/main.hirsel"
        printf '\npub fn main() -> Result[(), Exit] { if %s { Error(Exit(status: %s)) } else { fail("stream") } }\n' \
            "$check" "$rc" >> "$d/probe/main.hirsel"
    else
        cp "$k/tests/programs/$name.hirsel" "$d/probe/main.hirsel"
    fi
    "$cli" build "$d/probe" --backend "$backend" --cc /usr/bin/cc --runtime "$runtime" "$@" -o "$d/$backend-$name"
    nm "$d/$backend-$name" > "$d/$backend-$name.nm"
    grep -q ' T hirsel_core_count_overflow$' "$d/$backend-$name.nm"
    if grep -Eq 'rust_eh_personality|__rust_(alloc|dealloc)|_RN.*hirsel_core_rt' "$d/$backend-$name.nm"; then exit 1; fi
    expect "$backend-$name" "$rc"
}
for backend in llvm cranelift; do
    build stream-text-fit 63 'go(10) == 2 && go(7) == 2 && go(6) == 99'
    build stream-indexed-span 64 'go(35) == 3203302 && go(34) == 99'
    build stream-fixed-span 65 'plain(18) == 7309 && plain(17) == 99 && records(15) == 32350 && records(14) == 99'
    build stream-completed 66 'go() == 333004'
    build stream-finish-trim 67 'go(1) == 508 && go(0) == 590'
    build stream-text-temp 68 'lit(50) == 3 && owned(50) == 3 && owned(3) == 99 && owned(0) == 99'
    build example 37
    build code 70
    build failed 71 --grant Tasks
    build panic 101
    diff -u <(printf '%s\n' 'Fail("uncaught") at local/probe@0/main.hirsel:2:5') "$d/$backend-panic.stderr"
    build error 1
    diff -u <(printf '%s\n' 'error: Rejected("bad\nline", [-12, 34], true)') "$d/$backend-error.stderr"
    build list 42
    build map 65
    build task 49 --grant Tasks
    build unit 49 --grant Tasks
    build channel 45 --grant Tasks
    build clock 47 --grant Clock
    build virtual 57 --grant Tasks
    build inbox 58 --grant Tasks
    build shared 60 --grant Tasks
    build latest 61
    build cross 62 --grant Tasks
    build random 59
    build steps 69 --grant Tasks
    build output 0 --grant Stdout
    diff -u <(printf 'kernel linked\n') "$d/$backend-output.stdout"
done
