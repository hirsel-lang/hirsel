#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
src=$(realpath "${1:?pass a fresh staged workspace for the test client}")
cp "$here/consumer.hirsel" "$src/retain/main.hirsel"
cp "$here/fixture.hirsel" "$src/hirsel-code-admission/"
sed -n '/^fn chain_source_rows(/,/^}/p' "$src/hirsel-code-admission/tests/streaming_chain.hirsel" >>"$src/hirsel-code-admission/fixture.hirsel"
sed -i '/("publication.hirsel"/a\        ("fixture.hirsel", "publication"),\n        ("tests/streaming_codec.hirsel", "publication"),
    /^    tests: Some(/,/^    )),/d' "$src/hirsel-code-admission/hirsel.hcfg"
cat >>"$src/store/rows.hirsel" <<'HIRSEL'

pub fn no_publications(db: Db) -> bool {
    match publication_table(db) {
        Error(Missing(_)) => true,
        _ => false,
    }
}
HIRSEL
