#!/usr/bin/env bash
# Synthetic three-host release and transactional installer qualification.
set -euo pipefail
umask 077
cli=$(realpath "${1:?expected hirsel-sdk-dist}")
release=$(dirname "$cli")/hirsel-release
signer=$(dirname "$cli")/hirsel-candidate
fetch=$(dirname "$cli")/hirsel-install-mirror
candidate=$(realpath "$(dirname "$0")/candidate.c")
work=${2:-$(mktemp -d)}
runtimes=${3:+$(realpath "$3")}
cd "$work"
test -z "$(ls -A)"
cleanup() {
    rm -f keys/record.der wrong/record.der
    if [[ -z $1 ]]; then rm -rf "$work"; fi
}
trap 'cleanup "${2:-}"' EXIT
host=x86_64-unknown-linux-gnu
targets=("$host" aarch64-unknown-linux-gnu aarch64-apple-darwin)
run() { "$cli" dist "$@"; }
refuse() {
    local why=$1 rc=0
    shift
    run "$@" >refused.out 2>refused.err || rc=$?
    if [[ $rc != 1 ]] || ! grep -Fq "$why" refused.err; then
        cat refused.out refused.err >&2
        echo "expected refusal: $why" >&2
        exit 1
    fi
}
hash() { sha256sum "$1" | cut -d' ' -f1; }
assemble() {
    local target=$1 base=$tag-$1 name=hirsel-$tag-$1.tar.gz
    local suffix llvm=lib/libLLVM.so.1 interp runtime path
    case $target in
        x86_64-*) suffix=linux_x86_64; interp=/lib64/ld-linux-x86-64.so.2 ;;
        aarch64-unknown-*) suffix=linux_arm64; interp=/lib/ld-linux-aarch64.so.1 ;;
        aarch64-apple-*) suffix=darwin_arm64; interp=; llvm=lib/libLLVM.1.dylib ;;
    esac
    if [[ -n $runtimes ]]; then cp "$runtimes/libhirsel_rt_$suffix.a" runtime.a
    else printf %s "$target" >runtime.a; fi
    runtime=lib/$(hash runtime.a)/libhirsel_rt_$suffix.a
    mkdir "$base"
    jq -cn --arg h "$target" --arg lib "$llvm" --arg rt "$runtime" --arg interp "$interp" '
      {version:1,target:$h,roles:{
        assembly:(["bin/ld.lld","bin/llvm-ar","hirsel","hirsel-core-toolchain.json",$lib,$rt,
          "link.json","link/kit/"+$h+"/stub","runtime/helper"]|sort),
        certificates:["libexec/hirsel/certs_host"],
        platform:["core-packages/platform-1.hpkg","hirsel","libexec/hirsel/pin_reader"],
        fleet:["core-packages/claim_rule-1.hpkg","core-packages/fleet_kernel-1.hpkg",
          "libexec/hirsel/fleet_ask","libexec/hirsel/fleet_control","libexec/hirsel/fleet_link"],
        ingress:["core-packages/runner-1.hpkg","hirsel"],
        "serving-pack":["libexec/hirsel/pack_host"],
        storage:["core-packages/claim_rule-1.hpkg","core-packages/runner-1.hpkg","core-packages/store-1.hpkg",
          "libexec/hirsel/bucket_tool","libexec/hirsel/store_desk","libexec/hirsel/store_retain","libexec/hirsel/store_tool"]},
        linux_floor:(if $interp == "" then null else {glibc:"2.28",interpreter:$interp,
          shared_libraries:["libc.so.6","libdl.so.2","libgcc_s.so.1","libm.so.6","libpthread.so.0",
            "librt.so.1","libstdc++.so.6","libz.so.1"]} end)}' >"$base/hirsel-host.json"
    while read -r path; do
        mkdir -p "$base/$(dirname "$path")"
        printf %s "$path" >"$base/$path"
        case $path in bin/*|libexec/*|runtime/helper|hirsel) chmod 700 "$base/$path" ;; esac
    done < <(jq -r '.roles[][]' "$base/hirsel-host.json")
    cp candidate "$base/hirsel"
    cp runtime.a "$base/$runtime"
    ln -s ../hirsel "$base/bin/alias"
    jq -cn --arg commit "$commit" --arg sha "$(hash candidate)" \
        '{commit:$commit,hirsel_sha256:$sha,generation_lease:1}' >"$base/hirsel-build.json"
    jq -cn --arg host "$target" --arg path "$runtime" \
        '{version:1,links:{($host):"link.json"},exec_helpers:{($host):"runtime/helper"},
          runtimes:[{target:$host,path:$path}]}' >"$base/hirsel-core-toolchain.json"
    if [[ $i == 1 && $target == "$host" ]]; then
        mv "$base/hirsel-host.json" inventory
        jq --arg rt "$runtime" '.roles.assembly -= [$rt]' inventory >"$base/hirsel-host.json"
        refuse 'unlisted host runtime' verify-host "$target" "$base" "$commit"
        refuse 'unlisted host runtime' assemble "$target" "$base" "$commit" "$name"
        test ! -e "$name"
        mv inventory "$base/hirsel-host.json"
        run verify-host "$target" "$base" "$commit" | grep -Fx verified
    fi
    run assemble "$target" "$base" "$commit" "$name"
    cp "$name" original.tar.gz
    refuse 'already exists' assemble "$target" "$base" "$commit" "$name"
    cmp "$name" original.tar.gz
}
approval() {
    jq -cn --arg commit "$commit" --arg tag "$tag" \
      '{configuration:"linux-pgo+darwin",commit:$commit,scope:"all hosts",owner:"Verification",
        result:"approved",holds:"cleared",tag:$tag,decided_at:30,expires_at:50,rows:{}}' >approval.json
    for row in focused safety integration migrations performance independent; do
        jq --arg row "$row" --arg hash "$(printf %s "$row"|sha256sum|cut -d' ' -f1)" \
          '.rows[$row]={configuration,commit,scope,expected:2,executed:2,result:"passed",
            finished_at:20,expires_at:60,evidence_sha256:$hash}' approval.json >tmp
        mv tmp approval.json
    done
    local action=(approve approval.json "$tag" "$commit")
    run "${action[@]}" 35 | grep -Fx approved
    refuse approval "${action[@]}" 50
    refuse approval approve approval.json "$tag" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa 35
    jq '.rows.safety.executed=0' approval.json >tmp && mv tmp approval.json
    refuse 'incomplete safety' "${action[@]}" 35
    jq 'del(.rows.safety)' approval.json >tmp && mv tmp approval.json
    refuse 'six qualification' "${action[@]}" 35
}
selected() {
    test "$(readlink home/current)" = "${dir[$1]#home/}"
    home/current/hirsel --version | grep -Fx "hirsel 1.0.$1"
}
mkdir -m700 home
anchor=$(run test-keys keys stable)
run test-keys wrong stable >/dev/null
printf %s "$anchor" | xxd -r -p >root.bin
for i in 1 2 3 4; do
    tag=v1.0.$i
    commit=$(printf "%040d" 0 | tr 0 "$i")
    version=$i
    if [[ $i == 4 ]]; then version=1; fi
    clang-21 -Wall -Wextra -Werror "-DVERSION=\"1.0.$version\"" "$candidate" -o candidate
    for platform in "${targets[@]}"; do assemble "$platform"; done
    name=hirsel-$tag-$host.tar.gz
    sha[i]=$(hash "$name")
    mirror=catalog-$tag
    tail_args=("$tag" "$commit" 1766000000 "$mirror")
    if [[ $i == 1 ]]; then
        refuse 'unauthorized record' publish "$anchor" keys/keys.json wrong/record.der "${tail_args[@]}"
        test ! -e "$mirror"
        approval
    fi
    run publish "$anchor" keys/keys.json keys/record.der "${tail_args[@]}"
    record=$mirror/tags/$tag.json
    jq -r .payload "$record" | base64 -d >payload
    id[i]=$(hash payload)
    "$release" inspect-record "$PWD/root.bin" "$PWD/keys/keys.json" "$tag" "$PWD/$record" |
        jq -e --arg sha "${id[i]}" '.record_sha256==$sha' >/dev/null
    check=(verify-release "$anchor" "$mirror" "$tag" "$commit")
    run "${check[@]}" | grep -Fx "verified ${id[i]}"
    for platform in "${targets[@]}"; do
        run verify-catalog "$anchor" "$mirror" "$tag" "$platform" | grep -Fx "verified ${id[i]}"
    done
    args=("$anchor" "$mirror" "$tag" "$host")
    if [[ $i == 1 ]]; then
        mkdir staged
        cp payload staged/candidate.json
        (cd staged && "$signer" "$tag") | grep -Fx "${id[i]}"
        cmp staged/grants.json staged/catalog/keys.json
        cmp "staged/catalog/tags/$tag.json" "staged/catalog/records/${id[i]}.json"
        "$release" verify-record "$PWD/staged/root.pub" "$PWD/staged/grants.json" \
            "$tag" "${id[i]}" "$PWD/staged/catalog/tags/$tag.json" | cmp - payload
        if (cd staged && "$signer" "$tag") 2>error; then exit 1; fi
        grep -q 'cannot create candidate catalog' error
        mkdir refused
        jq '.schema = 2' payload >refused/candidate.json
        if (cd refused && "$signer" "$tag") 2>error; then exit 1; fi
        grep -q 'only schema 3 can be signed' error
        test ! -e refused/catalog
        test ! -e refused/root.pub
        cp "$record" original.json
        jq -cj --arg sig "$(head -c 64 /dev/zero | base64 -w0)" '.signature=$sig' original.json >"$record"
        refuse 'invalid release record' "${check[@]}"
        mv original.json "$record"
        mv "$mirror/SHA256SUMS" sums
        printf changed >"$mirror/SHA256SUMS"
        refuse 'checksum inventory' "${check[@]}"
        test "$(hash sums)" = "$(jq -r .sums_sha256 payload)"
        mv sums "$mirror/SHA256SUMS"
        while read -r path digest size; do
            test "$(hash "$path")" = "$digest"
            test "$(stat -c%s "$path")" = "$size"
            cp "$path" saved
            printf '\0' | dd of="$path" conv=notrunc status=none
            refuse 'archive differs' "${check[@]}"
            mv saved "$path"
        done < <(jq -r '.hosts[]|[.name,.sha256,.size]|@tsv' payload)
    fi
    refuse 'invalid release authorization' install "$(printf %064d 0)" "${args[@]:1}" home "$name"
    if [[ $i == 1 ]]; then
        head -c -1 "$name" >tampered
        printf '\1' >>tampered
        refuse 'archive differs from signed release' install "${args[@]}" home tampered
        test ! -e home/.install
        ln -s home redirect
        refuse 'cannot open manager' install "${args[@]}" redirect "$name"
        test ! -e home/.install
    fi
    parent=home/toolchains/$tag/$host
    dir[i]=$parent/${sha[i]}
    if [[ $i == 4 ]]; then
        refuse 'candidate version mismatch' install "${args[@]}" home "$name"
        test ! -e home/.install/staging-generation
        test ! -e "${dir[i]}"
        test ! -e "$parent/staging-generation"
        break
    fi
    if [[ $i == 1 ]]; then
        mkdir assets
        mirror_install=("${HIRSEL:-hirsel}" launcher run "$fetch" -- "${args[@]}" home)
        mirror_refusal() {
            local rc=0
            "${mirror_install[@]}" "$2" >refused.out 2>refused.err || rc=$?
            if [[ $rc != 1 ]] || ! grep -Fq "$1" refused.err; then
                cat refused.out refused.err >&2
                echo "expected mirror refusal: $1 (status $rc)" >&2
                exit 1
            fi
            test ! -e "${dir[i]}"
            test ! -e home/.install/default.json
        }
        mirror_refusal 'invalid HTTPS mirror' 'https://other@github.com/bytes'
        test ! -e home/.install
        mirror_refusal 'missing release archive' assets
        cp tampered "assets/$name"
        mirror_refusal 'checksum mismatch' assets
        cp "$name" "assets/$name"
        partial=home/.install/partial-${sha[i]}-$(stat -c%s "$name")
        test ! -e "$partial"
        head -c 384 "$name" >prefix
        ln -s "$PWD/prefix" "$partial"
        mirror_refusal 'partial' assets
        rm "$partial"
        ln prefix "$partial"
        (flock -x 9; mirror_refusal 'busy' assets) 9<"$partial"
        "${mirror_install[@]}" assets | grep -Fx "installed ${id[i]}"
        test ! -e "$partial"
        test "$(stat -c%s prefix)" = 384
        cmp -n 384 prefix "$name"
    else
        run install "${args[@]}" home "$name" | grep -Fx "installed ${id[i]}"
    fi
    alias_path[i]=${dir[i]}/bin/alias
    test "$(readlink "${alias_path[i]}")" = ../hirsel
    test "$(stat -Lc%a "${alias_path[i]}")" = 500
    "${alias_path[i]}" "$tag" | grep -Fx "$tag"
    run install "${args[@]}" home "$name" | grep -Fx "installed ${id[i]}"
    if [[ $i == 3 ]]; then
        lookup=(resolve-tagged "$anchor" catalog-v1.0.1 1.0.1 "$host" home 1766000000)
        tagged=catalog-v1.0.1/tags/v1.0.1.json
        cached=home/.install/record-${id[1]}.json
        mv "$tagged" original.json
        run "${lookup[@]}" | grep -Fx "v1.0.1 ${id[1]}"
        mv original.json "$tagged"
        refuse 'expected a version core' resolve-tagged "$anchor" "$mirror" 1.0.1-pre "$host" home 1766000000
        cp "$cached" saved.json
        cp "$record" "$cached"
        refuse "integrity_failure: cached release record ${id[1]} changed" "${lookup[@]}"
        mv saved.json "$cached"
        activate=(activate "$anchor" catalog-v1.0.1 v1.0.1 "$host" home -)
        echo occupied >home/current
        refuse 'occupied manager path' "${activate[@]}"
        test ! -e home/.install/default.json
        grep -Fx occupied home/current
        rm home/current
        run "${activate[@]}" | grep -Fx "activated ${id[1]}"
        selected 1
        rm home/current
        run "${activate[@]}" | grep -Fx "already active ${id[1]}"
        selected 1
    fi
done
manager() {
    local verb=$1 tag=v1.0.$2
    shift 2
    run "$verb" "$anchor" "catalog-$tag" "$tag" "$host" home "$@"
}
heads() { jq -e --arg a "${id[$1]}" --arg b "${id[$2]:-}" \
    '.=={record:$a,previous:(if $b=="" then null else $b end)}' home/.install/default.json >/dev/null; }
heads 1 0
refuse 'default changed' activate "$anchor" catalog-v1.0.2 v1.0.2 "$host" home "${id[3]}"
selected 1
test ! -L home/.current-next
manager activate 2 "${id[1]}" | grep -Fx "activated ${id[2]}"
selected 2
rollback=(rollback "$anchor" catalog-v1.0.1 v1.0.1 "$host" home "${id[2]}")
ln -sfn ../runtime/helper "${alias_path[1]}"
refuse 'inventory changed' "${rollback[@]}"
heads 2 1
ln -sfn ../hirsel "${alias_path[1]}"
chmod 400 "${alias_path[1]}"
refuse 'invalid hirsel' "${rollback[@]}"
chmod 700 "${alias_path[1]}"
refuse 'changed executable permissions' "${rollback[@]}"
heads 2 1
selected 2
chmod 500 "${alias_path[1]}"
run "${rollback[@]}" | grep -Fx "activated ${id[1]}"
heads 1 2
selected 1
manager gc 1 | grep -Fx 'retained default'
manager gc 2 | grep -Fx 'retained previous'
lease=home/.install/lease-${sha[3]}
test -e "$lease"
flock -s "$lease" "$cli" dist gc "$anchor" catalog-v1.0.3 v1.0.3 "$host" home | grep -Fx 'retained leased'
test -d "${dir[3]}"
manager gc 3 | grep -Fx "collected ${id[3]}"
test ! -e "${dir[3]}"
test -d "${dir[1]}"
test -d "${dir[2]}"
