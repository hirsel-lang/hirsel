#!/usr/bin/env bash
# Build the same Direct package for the three shells with the candidate compiler.
set -euo pipefail
compiler=$(realpath "${1:?hirsel-compiler executable}")
shells=$(realpath "${2:?root of TARGET/toolchain/empty-shell files}")
cli=$(realpath "${3:?staged Hirsel CLI}")
std=$(dirname "$cli")/toolchain/std@1.capture
work=$(realpath -m "${4:?new workload directory}")
mkdir "$work"
cp "$(dirname "$0")/alloc.hirsel" "$work/main.hirsel"
cd "$work"
cat >hirsel.hdata <<'PACKAGE'
pkg_v1.Package(
    name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(grants: Some([Stdout]))),
)
PACKAGE
"$cli" lock .
perl -e 'for my $p (@ARGV) {
    open my $f, "<", $p or die "$p: $!";
    local $/;
    print pack("V/a*V/a*", $p, scalar <$f>)
}' hirsel.hdata hirsel.lock main.hirsel >capture
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    shell=$shells/$target/toolchain/empty-shell
    cat "$shell" "$std" capture | "$compiler" standalone \
        --package . "$(sha256sum capture | cut -d' ' -f1)" \
        --std "$(stat -c%s "$std")" "$(sha256sum "$std" | cut -d' ' -f1)" \
        --shell "$(stat -c%s "$shell")" --descriptor "$(cat "$shell.descriptor")" >"$target"
    if [[ $target == linux-* ]]; then chmod +x "$target"; fi
    file "$target"
done
