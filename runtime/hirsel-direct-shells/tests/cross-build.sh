#!/usr/bin/env bash
# Exercise the installed Linux CLI without executing either arm64 product.
set -euo pipefail
export LC_ALL=C
unset HIRSEL_BOOTSTRAP
cli=$(realpath "${1:?prepared Linux x86_64 CLI with staged Darwin target}")
arm=$(realpath "${2:?Linux aarch64 Sim shell}")
network=$(realpath "${3:?Darwin network.shell from the same darwin.sh build}")
mac=$(dirname "$cli")/toolchain/targets/aarch64-apple-darwin/tasks-shell
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cat >hirsel.hcfg <<'PKG'
pkg_v1.Package(
    name: "local/cross",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    program: Some(Program(module: Some("main"), function: Some("main"))),
)
PKG
echo 'pub fn main(t: Tasks) -> Result[(), Exit] waits { let _ = t; Ok(()) }' >main.hirsel
"$cli" lock . --offline
build=("$cli" build . --frozen --backend direct --grant Tasks)
"${build[@]}" --target x86_64-unknown-linux-gnu -o host
"${build[@]}" --target aarch64-unknown-linux-gnu --runtime "$arm" -o linux
"${build[@]}" --target aarch64-unknown-linux-gnu -o linux-staged
cmp linux linux-staged
"${build[@]}" --target aarch64-apple-darwin -o darwin
"${build[@]}" --target aarch64-apple-darwin --runtime "$mac" -o explicit
cmp darwin explicit
for image in host linux darwin; do
    test -x "$image"
    llvm-readobj --file-headers "$image" > "$image.header"
done
grep -F 'Machine: EM_X86_64' host.header
grep -F 'Format: elf64-littleaarch64' linux.header
grep -F 'Machine: EM_AARCH64' linux.header
grep -F 'Type: SharedObject' linux.header
grep -F 'Magic: Magic64 (0xFEEDFACF)' darwin.header
grep -F 'CpuType: Arm64' darwin.header
grep -F 'FileType: Executable' darwin.header
if "${build[@]}" --target aarch64-apple-darwin --runtime "$arm" -o refused 2>why; then exit 1; fi
grep -F 'target shell for aarch64-unknown-linux-gnu does not match --target aarch64-apple-darwin' why
test ! -e refused
if "${build[@]}" --target aarch64-apple-darwin --runtime "$network" -o refused 2>why; then exit 1; fi
grep -F 'target shell descriptor mismatch for aarch64-apple-darwin' why
test ! -e refused
echo 'pub fn main() -> Result[(), Exit] { Ok(()) }' >main.hirsel
"$cli" build . --target aarch64-apple-darwin -o plain
llvm-readobj --file-headers plain >plain.header
grep -F 'FileType: Executable' plain.header
