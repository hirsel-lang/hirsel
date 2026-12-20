#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
d=$1
policy=$d/exec.hcfg
request="$policy git,hirsel,rt-build"
git_image=$(realpath "$(command -v git)")
hirsel_image=$(realpath "${HIRSEL:?set HIRSEL to the native CLI}")
builder=$(realpath "${RT_BUILD:?set RT_BUILD to the native runtime compiler}")
for path in "$git_image" "$hirsel_image" "$builder" "$PWD" "$HOME" "$HIRSEL_CACHE_DIR" "$d"; do
    [[ $path =~ ^/[a-zA-Z0-9_./+-]+$ && ${#path} -lt 4096 ]] || exit 2
done
# Emit the same closed profiles for the compiler and the embedded Exec loader.
constant() {
    local name=$1
    local -a words
    mapfile -t words < <(od -An -v -tx8 -w8 | awk '{print "0x" $1}')
    local IFS=,
    echo "const ci_$name: Inline[u64,${#words[@]}] = [${words[*]}]"
}
literal() {
    printf '%s\0' "$2" | constant "$1"
    echo "const ci_${1}_len: u64 = ${#2}"
}
literal cwd "$PWD"
literal path "$policy"
literal request "$request"
literal approval "--hirsel-exec=$request"
literal home "HOME=$HOME"
literal search 'PATH=/usr/bin:/bin'
literal cache "HIRSEL_CACHE_DIR=$HIRSEL_CACHE_DIR"
echo 'exec_v1.Policy(profiles: [' >"$policy"
profile() {
    local id=$1 name=$2 image=$3 argv0=$4 digest env='[]' forms='' checks='' verb
    shift 4
    digest=$(sha256sum "$image" | cut -d' ' -f1)
    literal "$id" "$name"
    literal "${id}_image" "$image"
    literal "${id}_zero" "$argv0"
    { head -c 56 /dev/zero; printf '%s' "$digest" | xxd -r -p; } | constant "${id}_pin"
    for verb in "$@"; do
        token=${id}_${verb//-/_}
        literal "$token" "$verb"
        forms+="${forms:+,}[Lit(\"$verb\"),Rest]"
        checks+="${checks:+ || }ci_matches(first, rt.global(ci_$token), ${#verb})"
    done
    if [[ $id == hirsel ]]; then
        env="[(\"HOME\",Fixed(\"$HOME\")),(\"PATH\",Fixed(\"/usr/bin:/bin\")),(\"HIRSEL_CACHE_DIR\",Fixed(\"$HIRSEL_CACHE_DIR\"))]"
    fi
    echo " (\"$name\", Profile(image: \"$image\", sha256: \"$digest\", argv0: \"$argv0\", args: [$forms], env: $env, dirs: [(\"repo\",\"$PWD\")]))," >>"$policy"
    {
        echo "    if ci_matches(program, rt.global(ci_$id), ${#name}) && ($checks) {"
        echo "        rt.store64(s + 24, rt.global(ci_${id}_pin))"
        echo "        rt.store64(s + 32, rt.global(ci_${id}_image))"
        echo "        rt.store64(argv, rt.global(ci_${id}_zero))"
        if [[ $id == hirsel ]]; then
            echo '        rt.store64(env, rt.global(ci_home))'
            echo '        rt.store64(env + 8, rt.global(ci_search))'
            echo '        rt.store64(env + 16, rt.global(ci_cache))'
        fi
        echo '        allowed = true'
        echo '    }'
    } >>"$d/profiles"
}
: >"$d/profiles"
profile git git "$git_image" git ls-files diff log cat-file
profile hirsel hirsel "$hirsel_image" "$hirsel_image" check test fmt lock
profile builder rt-build "$builder" "$builder" --runtime-build
echo '])' >>"$policy"
constant policy <"$policy"
echo "const ci_policy_len: u64 = $(stat -c %s "$policy")"
echo '@private_kernel'
echo 'fn ci_profile(s: u64, program: u64, first: u64, argv: u64, env: u64) -> bool noalloc {'
echo '    let mut allowed = false'
cat "$d/profiles"
echo '    allowed'
echo '}'
