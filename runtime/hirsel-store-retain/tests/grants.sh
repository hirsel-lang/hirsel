#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
kit=$(realpath -e "${1:?pass the prepared host kit}")
work=$(realpath -m "${2:?pass a fresh test directory}")
mkdir "$work"
cd "$work"
mkdir -p project/retain db prepared
printf '%s\n' "$work/prepared" >project/prepared-root
printf 'record' >prepared/index
echo 'pkg_v1.Workspace(members: ["retain"])' >project/hirsel.hcfg
cat >project/retain/hirsel.hcfg <<'HCFG'
pkg_v1.Package(
    name: "local/retain_grants",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
)
HCFG
cat >project/retain/main.hirsel <<'HIRSEL'
pub fn main(
    from: Dir, indexes: Dir, c: Clock, r: Random, tasks: Tasks,
    input: Stdin, out: Stdout, err: Stderr, argv: Args,
) -> Result[(), Exit] waits {
    let mut record: Bytes = []
    std.file.read(indexes, mut record, "index") ?=> |_| Exit(status: 1)
    if let Ok(()) = std.file.write(indexes, "unexpected", record) { return Error(Exit(status: 2)) }
    std.file.write(from, "received", record) ?=> |_| Exit(status: 3)
    Ok(())
}
HIRSEL
"$here/../build.sh" "$kit" project linux-x86_64 image "$kit/toolchain/tasks-shell"
"$here/linkage.sh" image
for fd in closed regular; do
    status=0
    if [[ $fd == closed ]]; then
        image/hirsel-store-retain 8<&- || status=$?
    else
        image/hirsel-store-retain 8<prepared/index || status=$?
    fi
    [[ $status == 103 && ! -e received && ! -e db/received && ! -e prepared/unexpected ]]
done
image/hirsel-store-retain 8<db
cmp db/received prepared/index
[[ ! -e received && ! -e prepared/unexpected ]]
