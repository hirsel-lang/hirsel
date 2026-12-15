#!/bin/sh
set -eu

package=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
destination="$package/languages/hirsel"

case "${1:-}" in
    '') mode=cp ;;
    --check) mode=cmp ;;
    *) echo "Usage: $0 [--check]" >&2; exit 2 ;;
esac

# Zed builds the grammars at the revisions pinned in extension.toml, so the staged
# queries must come from that revision, not from the working tree.
pin() {
    awk -v section="[grammars.$1]" -v key="$2" '
        /^\[/ { inside = ($0 == section) }
        inside && index($0, key " = \"") == 1 { n++; value = $0 }
        END {
            if (n != 1) exit 1
            sub("^" key " = \"", "", value)
            if (value !~ /"$/) exit 1
            print substr(value, 1, length(value) - 1)
        }' "$package/extension.toml"
}
fail() {
    echo "extension.toml: $1" >&2
    exit 1
}
rev=$(pin hirsel rev) || fail "[grammars.hirsel] needs exactly one rev"
data_rev=$(pin hirsel_data rev) || fail "[grammars.hirsel_data] needs exactly one rev"
repository=$(pin hirsel repository) || fail "[grammars.hirsel] needs exactly one repository"
data_repository=$(pin hirsel_data repository) || fail "[grammars.hirsel_data] needs exactly one repository"
printf '%s\n' "$rev" | grep -qx '[0-9a-f]\{40\}' || fail "[grammars.hirsel] rev is not a full commit"
[ "$data_rev" = "$rev" ] || fail "both grammars must pin the same rev"
[ "$data_repository" = "$repository" ] || fail "both grammars must pin the same repository"
if ! git -C "$package" cat-file -e "$rev^{commit}" 2>/dev/null; then
    git -C "$package" -c credential.helper= fetch --quiet --no-tags --depth=1 "$repository" "$rev"
fi
pinned=$(mktemp -d)
trap 'rm -rf "$pinned"' EXIT
trap 'exit 1' HUP INT TERM
for query in queries/highlights.scm queries/injections.scm data/queries/hirsel_data/highlights.scm; do
    mkdir -p "$pinned/$(dirname -- "$query")"
    git -C "$package" show "$rev:editors/tree-sitter-hirsel/$query" > "$pinned/$query"
done

"$mode" "$pinned/queries/highlights.scm" "$destination/highlights.scm"
"$mode" "$pinned/data/queries/hirsel_data/highlights.scm" "$package/languages/hirsel-data/highlights.scm"
# Zed requires an injection.content capture when an injections query exists.
if grep -q '^[[:space:]]*[^;[:space:]]' "$pinned/queries/injections.scm"; then
    "$mode" "$pinned/queries/injections.scm" "$destination/injections.scm"
elif [ "$mode" = cp ]; then
    rm -f "$destination/injections.scm"
elif [ -e "$destination/injections.scm" ]; then
    echo "Zed must omit the empty Hirsel injections query." >&2
    exit 1
fi
