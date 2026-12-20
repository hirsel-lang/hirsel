#!/usr/bin/env bash
set -euo pipefail
cli=$(realpath "${1:?pass prepared CLI}")
out=$(realpath "${2:?pass directory with host fixtures}")
cd "$(dirname "$0")/.."
mkdir -p "$out/bind" "$out/hello"
cp tests/hirsel.hcfg.in "$out/bind/hirsel.hcfg"
cp tests/{bind.hirsel,laws.hirsel} "$out/bind"
sed '/^fn es_sort_sym_keys/,$d' ../../tools/self-hosting/prepared_launcher_bind.hirsel >"$out/bind/binder.hirsel"
cd "$out"
"$cli" lock bind
"$cli" --version
"$cli" --help >help
grep '^Usage: hirsel' help
"$cli" test bind --all --filter /main/ --fixture "host=$out/host" --rerun -j 2 --test-timeout 300 | tee laws.log
grep -Fxq "test result: 5 passed, 0 failed, 0 timed out, 0 cached, 0 not run" laws.log
cat >hello/hirsel.hcfg <<'PKG'
pkg_v1.Package(
    name: "local/launcher_hello",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("hello.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), grants: Some([Stdout]))),
)
PKG
cat >hello/hello.hirsel <<'PROGRAM'
pub fn main(out: Stdout) -> Result[(), Exit] waits {
    stdout.write(out, "launcher ready\n") ?=> |_| Exit(status: 74)
    Ok(())
}
PROGRAM
"$cli" fmt --check hello/hello.hirsel
"$cli" lock hello
"$cli" check hello
"$cli" build hello -o greeting
./greeting | grep -Fx 'launcher ready'
"$cli" run hello | grep -Fx 'launcher ready'
