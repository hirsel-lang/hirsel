#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
registration=hirsel-code-admission/installation.hirsel
cp "$here/record.hirsel" hirsel-code-admission/
sed -i '/("publication.hirsel"/a\        ("record.hirsel", "publication"),
' hirsel-code-admission/hirsel.hcfg
if [[ -z $1 ]]; then
    cat >>"$registration" <<'HIRSEL'
fn installed_record(_: String, _: String, _: u64, _: u64) -> Result[Bytes, compiler.PreparedIndexError] waits {
    Error(PreparedDigest)
}
HIRSEL
    exit 0
fi
root=$(realpath "$1")
realpath -e "$root/core-packages/prepared" >prepared-root
echo 'fn registered_image(target: String, pin: String) -> Option[String] {' >>"$registration"
jq -r '.prepared | to_entries[] | .key as $target | .value[] |
    [$target, (.record|@json), (.image|@json)] | @tsv' "$root/hirsel-core-toolchain.json" >registered.tsv
while read -r target record image; do
    [[ $target =~ ^[a-z0-9_-]+$ ]]
    pin=$(jq -rn --argjson row "$record" '$row[]' | awk '{ printf "%02x", $1 }')
    hash=$(jq -rn --argjson row "$image" '$row[]' | awk '{ printf "%02x", $1 }')
    [[ $pin =~ ^[0-9a-f]{64}$ && $hash =~ ^[0-9a-f]{64}$ ]]
    printf '    if target == "%s" && pin == "%s" { return Some("%s") }\n' "$target" "$pin" "$hash" >>"$registration"
done <registered.tsv
printf '    None\n}\n' >>"$registration"
cat "$here/installed.hirsel" >>"$registration"
sed -i 's/authority: \[Stdin, Stderr, Args\]/authority: [Stdin, Stderr, Args, Dir]/' retain/hirsel.hcfg store/hirsel.hcfg
sed -i '/^    from: Dir,/a\    indexes: Dir,
    s/receive_launch(argv/receive_launch(indexes, argv/' retain/main.hirsel
sed -i '/^    argv: Args,/i\    indexes: Dir,
    s/prepared_index: installed_record,/prepared_index: scoped fn(target: String, pin: String, used: u64, cap: u64) -> Result[Bytes, compiler.PreparedIndexError] waits { installed_record(indexes, target, pin, used, cap) },/' hirsel-code-admission/request.hirsel
