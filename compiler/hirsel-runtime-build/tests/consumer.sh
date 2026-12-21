#!/usr/bin/env bash
# Run with a built hirsel-runtime-build and the ordinary pinned Hirsel checker.
set -euo pipefail
tool=$(realpath "$1")
checker=$(realpath "$2")
here=$(cd "$(dirname "$0")" && pwd)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
cd "$scratch"
cat >hirsel.hdata <<'EOF_CFG'
pkg_v1.Package(
    name: "local/ordinary",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("ordinary.hirsel", "ordinary")],
    dependencies: [],
)
EOF_CFG
echo 'pub fn f(p: u64) -> u64 noalloc { p }' >ordinary.hirsel
"$checker" check .
cp "$here/fixture.hirsel" runtime.hirsel
cp runtime.hirsel ordinary.hirsel
if "$checker" check . >log 2>&1; then exit 1; fi
grep -F 'a private kernel body is outside the source subset' log
if "$tool" --emit=obj <runtime.hirsel >bad.o 2>log; then exit 1; fi
test ! -s bad.o
grep -F -- '--runtime-build' log

refuse_ordinary() {
    echo "pub fn f(p: u64, x: u64, y: u64) noalloc { $1 }" >ordinary.hirsel
    if "$checker" check . >log 2>&1; then
        echo "ordinary package accepted $1" >&2
        exit 1
    fi
    grep -Fq 'unknown function' log || { cat log >&2; exit 1; }
}

emit_case() {
    printf '\n@private_kernel\npub fn hirsel_core_%s(%s) %s noalloc { %s }\n' "$1" "$2" "$3" "$4" >>runtime.hirsel
    refuse_ordinary "$4"
}

for width in 8 16 32 64; do
    emit_case "set$width" 'p: u64, x: u64' '' "rt.store$width(p,x)"
    emit_case "get$width" 'p: u64' '-> u64' "rt.load$width(p)"
    emit_case "store$width" 'p: u64, x: u64' '' "rt.atomic_store$width(p,x,SeqCst)"
    emit_case "load$width" 'p: u64' '-> u64' "rt.atomic_load$width(p,Acquire)"
    emit_case "cas$width" 'p: u64, x: u64, y: u64' '-> u64' "rt.atomic_cas$width(p,x,y,AcqRel)"
    emit_case "swap$width" 'p: u64, x: u64' '-> u64' "rt.atomic_exchange$width(p,x,Release)"
    for op in add sub and or xor; do
        emit_case "$op$width" 'p: u64, x: u64' '-> u64' "rt.atomic_fetch_$op$width(p,x,Relaxed)"
    done
done
for expr in 'rt.syscall(39)' 'rt.copy(p,x,y)' 'rt.zero(p,x)' 'rt.fence(SeqCst)' 'c.f(x)' 'c_void.f(x)'; do
    refuse_ordinary "$expr"
done
"$tool" --runtime-build --emit=obj <runtime.hirsel >runtime.o
"$tool" --runtime-build --emit=archive <runtime.hirsel >runtime.a
ar p runtime.a runtime.o >extracted.o
cmp runtime.o extracted.o
nm -g --defined-only runtime.o >symbols
test "$(grep -c ' T hirsel_core_' symbols)" = 50
nm -u runtime.o | awk '{print $NF}' >imports
printf 'observe\nweighted\n' | cmp - imports
objdump -dr runtime.o >disassembly
for instruction in 'lock cmpxchg' 'lock xadd' 'syscall' 'mfence' 'R_X86_64_PLT32'; do
    grep -Fq "$instruction" disassembly
done
for input in runtime.o runtime.a; do
    cc -std=c11 -O2 -Wall -Wextra -Werror -pthread "$here/caller.c" "$input" -o caller
    ./caller
done
echo '50 symbols, 50 ordinary refusals, both C links and executions passed'

for expr in 'rt.wipe(p,x)' 'rt.zero_volatile(p,x)' 'rt.stack_alloc(16,8)' \
    'rt.errno()' 'rt.sys_errno(x)' 'rt.tls_get()' 'rt.tls_set(x)' 'rt.switch_stack(p,x)' \
    'rt.len(p)' 'rt.ptr(p)' 'rt.span(p,x)' 'rt.mut_span(p,x)' 'rt.borrow(p,x)' \
    'rt.borrow_mut(p,x)' 'rt.size_of(p)' 'rt.align_of(p)' 'rt.offset_of(p,x)' \
    'rt.i32(x)' 'c.fail_call(x)'; do
    refuse_ordinary "$expr"
done
cp -R "$here/package" .
if "$tool" --emit=archive package >bad.a 2>log; then exit 1; fi
test ! -s bad.a
grep -Fq -- '--runtime-build' log
if "$tool" --runtime-build --emit=archive package ordinary.hirsel >bad.a 2>log; then exit 1; fi
test ! -s bad.a
grep -Fq 'invalid or duplicate runtime function' log
"$tool" --runtime-build --emit=archive ./package/ >abi.a
"$tool" --runtime-build --emit=archive package/native/{entry,matrix,types}.hirsel >files.a
cmp abi.a files.a
nm --print-armap abi.a >abi.symbols
grep -Fq 'hirsel_core_cross in runtime.o' abi.symbols
grep -Fq ' t apply' abi.symbols
if grep -Fq 'apply in runtime.o' abi.symbols; then exit 1; fi
objdump -dr abi.a >abi.disassembly
for instruction in 'call   *%r11' 'R_X86_64_TPOFF32' 'rep stos'; do
    grep -Fq "$instruction" abi.disassembly
done
cc -std=c11 -O2 -Wall -Wextra -Werror -pthread "$here/abi.c" abi.a -o abi
./abi
echo 'package and file archives agree, runtime-only calls refused, SysV ABI execution passed'

# Constant sizes copy and clear exactly their bytes, whichever instructions carry them.
sizes='1 2 3 4 5 7 8 13 16 23 31 32 40 63 64 65 79 100 127 128 137 144 200 255 256 257 300'
{
    echo '#include <assert.h>'
    echo '#include <stdint.h>'
    echo '#include <string.h>'
    echo 'typedef uint64_t word;'
    echo 'static unsigned char a[512], b[512], want[512];'
    echo 'static void fresh(void) { for (int i = 0; i < 512; ++i) { a[i] = want[i] = i * 7 + 1; b[i] = i * 5 + 3; } }'
} >fixed.c
echo 'int main(void) {' >fixed.main
for n in $sizes; do
    cat <<EOF_FIXED
@private_kernel
pub fn hirsel_core_copy$n(to: u64, from: u64) noalloc { rt.copy(to, from, $n) }
@private_kernel
pub fn hirsel_core_zero$n(p: u64) noalloc { rt.zero(p, $n) }
@private_kernel
pub fn hirsel_core_wipe$n(p: u64) noalloc { rt.wipe(p, $n) }
@private_kernel
pub fn hirsel_core_bytes$n(x: u8, i: u64) -> u8 noalloc {
    let xs = [x; $n]
    let ys = xs
    ys[i]
}
@private_kernel
pub fn hirsel_core_halves$n(x: u32, i: u64) -> u32 noalloc {
    let xs = [x; $n]
    xs[i]
}
EOF_FIXED
    cat >>fixed.c <<EOF_FIXED
extern void hirsel_core_copy$n(word, word);
extern void hirsel_core_zero$n(word);
extern void hirsel_core_wipe$n(word);
extern unsigned char hirsel_core_bytes$n(unsigned char, word);
extern uint32_t hirsel_core_halves$n(uint32_t, word);
EOF_FIXED
    cat >>fixed.main <<EOF_FIXED
    fresh(); memcpy(want + 9, b + 3, $n);
    hirsel_core_copy$n((word)(a + 9), (word)(b + 3)); assert(!memcmp(a, want, 512));
    fresh(); memset(want + 9, 0, $n);
    hirsel_core_zero$n((word)(a + 9)); assert(!memcmp(a, want, 512));
    fresh(); memset(want + 9, 0, $n);
    hirsel_core_wipe$n((word)(a + 9)); assert(!memcmp(a, want, 512));
    for (word i = 0; i < $n; ++i) {
        assert(hirsel_core_bytes$n(0xa5, i) == 0xa5);
        assert(hirsel_core_halves$n(0x89abcdefu, i) == 0x89abcdefu);
    }
EOF_FIXED
done >fixed.hirsel
echo '}' >>fixed.main
cat fixed.main >>fixed.c
"$tool" --runtime-build --emit=archive <fixed.hirsel >fixed.a
cc -std=c11 -O2 -Wall -Wextra -Werror fixed.c fixed.a -o fixed
./fixed
echo 'constant-size copies and clears execution passed'

"$tool" --runtime-build --emit=archive <"$here/unwind.hirsel" >unwind.a
readelf --debug-dump=frames unwind.a >frames
test "$(grep -c ' FDE ' frames)" = 3
grep -Fq 'DW_CFA_restore: r6 (rbp)' frames
cc -std=c11 -O2 -fomit-frame-pointer -Wall -Wextra -Werror "$here/unwind.c" unwind.a -o unwind
./unwind
