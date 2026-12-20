#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(realpath "$here/../..")
src=$(realpath -m "${1:?pass a fresh workspace directory}")
compiler=${2:?pass installed compiler identity}
checker=${3:?pass installed checker identity}
engine=$(realpath "${4:?pass the Hirsel precompiler source directory}")
installation=
if [[ -n ${5:-} ]]; then installation=$(realpath "$5"); fi
[[ $compiler =~ ^[0-9a-f]{64}$ && $checker =~ ^[0-9a-f]{64}$ ]]
mkdir "$src"
cd "$root"
cp -R compiler/{hirsel-source,hirsel-read-source,hirsel-native-archive,hirsel-code-admission} core/programs/{store,claim_rule} "$src/"
echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-read-source", "hirsel-native-archive", "hirsel-code-admission", "store", "claim_rule", "retain"])' >"$src/hirsel.hcfg"
cd "$src"
mkdir retain
cp "$here/hirsel.hcfg.in" retain/hirsel.hcfg
cp "$here/main.hirsel" retain/
sed -n '/^pub fn retain(/,$p' "$root/core/programs/platform/store-tool-publication.hirsel" >retain/retain.hirsel
cp "$here/rows.hirsel" store/
sed -i '/("store-publication.hirsel"/a\        ("rows.hirsel", "store"),
    /^    dependencies: \[/a\        ("admission", Path(package: "local/hirsel_code_admission", major: 0, path: "../hirsel-code-admission", authority: [Stdin, Stderr, Args])),
' store/hirsel.hcfg
cp "$here/tests/request.hirsel" hirsel-code-admission/tests/
cp "$here"/{request,record}.hirsel hirsel-code-admission/
printf 'const INSTALLED_COMPILER: String = "%s"\nconst INSTALLED_CHECKER: String = "%s"\n' "$compiler" "$checker" >hirsel-code-admission/installation.hirsel
sed -i '/("publication.hirsel"/a\        ("request.hirsel", "publication"),\n        ("installation.hirsel", "publication"),\n        ("record.hirsel", "publication"),
    /("tests\/publication.hirsel"/a\            ("tests/request.hirsel", "publication"),
' hirsel-code-admission/hirsel.hcfg
cp "$engine"/{module,code,operators}.hirsel hirsel-code-admission/
cp "$here/engine.hirsel" hirsel-code-admission/
sed -i '/("publication.hirsel"/a\        ("module.hirsel", "target_engine"),\n        ("code.hirsel", "target_engine"),\n        ("operators.hirsel", "target_engine"),\n        ("engine.hirsel", "target_engine"),
' hirsel-code-admission/hirsel.hcfg
if [[ -z $installation ]]; then
    cat "$here/empty.hirsel" >>hirsel-code-admission/installation.hirsel
else
    prepared=$(realpath -e "$installation/core-packages/prepared")
    cp "$here/installed.hirsel" hirsel-code-admission/
    driver=$(mktemp -d)
    trap 'rm -rf -- "$driver"' EXIT
    cp -R "$here/driver" "$driver/"
    (cd "$driver" && "${HIRSEL:-hirsel}" build driver --frozen --dir . --grant "ReadOnlyDir=$installation" \
        --grant Stdin --grant Stdout --grant Stderr --grant Args -o register)
    "$driver/register" register "$prepared"
fi
