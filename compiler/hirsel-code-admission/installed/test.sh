#!/usr/bin/env bash
# Exercise the receiver-only sources against a real, image-pinned helper.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/../../.." && pwd)
image=$(realpath "${1:?pass the hirsel-precompile binary}")
hirsel=$(realpath "${2:?pass the hirsel test driver}")
shift 2
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp -R "$root"/compiler/{hirsel-code-admission,hirsel-native-archive,hirsel-read-source,hirsel-source} .
cat > hirsel.hdata <<'END'
pkg_v1.Workspace(members: ["hirsel-code-admission", "hirsel-native-archive", "hirsel-read-source", "hirsel-source"])
END
awk '
    NR <= 3 || /^    \],$/ || /^\)$/ { print; next }
    /^        \("(hirsel[.]ai\/source@1|local\/hirsel_code_admission@0|local\/hirsel_native_archive@0|local\/hirsel_read_source@0|std@1)",/ { row=1 }
    row { print }
    /^        \)\),$/ { row=0 }
' "$root/compiler/hirsel.lock" > hirsel.lock
cat > engine.hdata <<END
exec_v1.Policy(profiles: [
    ("hirsel-precompile", Profile(
        image: "$image",
        sha256: "$(sha256sum "$image" | cut -d' ' -f1)",
        argv0: "hirsel-precompile",
        args: [[]],
        env: [("HIRSEL_MEMORY_LIMIT", Caller)],
        dirs: [("installation", "$work")],
    )),
])
END
sed -i '
    /("publication.hirsel", "publication"),/a\
        ("installed/receiver.hirsel", "publication"),\
        ("installed/engine.hirsel", "publication"),
    /("tests\/publication.hirsel", "publication"),/a\
            ("installed/laws.hirsel", "publication"),
    s/root_limit: Some(16777216)/root_limit: Some(268435456)/
    s/grants: \[Tasks/grants: [Tasks, Compiler, Stdin, Exec(policy: "engine.hdata", profiles: ["hirsel-precompile"])/
' hirsel-code-admission/hirsel.hdata
"$hirsel" test hirsel-code-admission --all --grant Compiler --grant Stdin --grant Tasks \
    --exact local/hirsel_code_admission@0/publication/publication_installed_entry \
    --exact local/hirsel_code_admission@0/publication/publication_installation_is_not_caller_data \
    --exact local/hirsel_code_admission@0/publication/publication_bound_index \
    --exact local/hirsel_code_admission@0/publication/publication_engine_real \
    --exact local/hirsel_code_admission@0/publication/publication_engine_cancel \
    --grant "Exec=engine.hdata hirsel-precompile" -j 2 --test-timeout 300 --rerun "$@"
