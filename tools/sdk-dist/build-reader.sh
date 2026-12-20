#!/usr/bin/env bash
# Build the same pure reader for both bootstrap binaries and the fault worker.
set -euo pipefail
target=${1:?expected target triple or --emitter}
out=$(realpath -m "${2:?expected output path}")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
hirsel=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
build_emitter() (
    mkdir "$work/compiler"
    cp -RL compiler/{hirsel-compiler,hirsel-source,hirsel-unicode-text} "$work/compiler/"
    cp -f tools/sdk-dist/reader-emit.hirsel "$work/compiler/hirsel-compiler/main.hirsel"
    cd "$work/compiler"
    echo 'pkg_v1.Workspace(members: ["hirsel-compiler", "hirsel-source", "hirsel-unicode-text"])' >hirsel.hcfg
    sed -i '/^    tests:/,/^    program:/{ /^    program:/!d; }' hirsel-compiler/hirsel.hcfg
    "$hirsel" lock . --offline
    "$hirsel" build hirsel-compiler --frozen --backend direct --no-debug-bundle -o emit
    mv emit "$1"
)
if [[ $target == --emitter ]]; then
    build_emitter "$out"
    exit
fi
if [[ -z ${READER_EMITTER:-} ]]; then
    READER_EMITTER=$work/emit
    build_emitter "$READER_EMITTER"
fi
mkdir "$work/reader"
cp -RL core/net_client compiler/hirsel-unicode-text "$work/"
cp tools/sdk-dist/reader.hcfg "$work/reader/hirsel.hcfg"
cp tools/distribution/{host,regular}.hirsel tools/sdk-dist/{reader,reader-component,launcher}.hirsel \
    compiler/hirsel-cli-args/{ed25519_core,types,flags,tool_flags,commands,operate_commands,profile_commands,package_commands,parse,render}.hirsel \
    compiler/hirsel-guest-eval/{docs_library,environment_plan}.hirsel \
    tools/self-hosting/hirsel_install_{catalog,statements,provenance}.hirsel "$work/reader/"
case $target in
    x86_64-unknown-linux-gnu) cpu=linux-x86_64 ;;
    aarch64-unknown-linux-gnu) cpu=linux-arm64 ;;
    aarch64-apple-darwin) cpu=darwin-arm64 ;;
    *) echo "unsupported reader target: $target" >&2; exit 64 ;;
esac
"${RT_BUILD:?expected hirsel-runtime-build}" --runtime-build --emit=archive --target="$cpu" \
    <tools/sdk-dist/reader-host.hirsel >"$work/libhirsel_distribution.a"
cd "$work"
echo 'pkg_v1.Workspace(members: ["reader", "net_client", "hirsel-unicode-text"])' >hirsel.hcfg
"$hirsel" lock . --offline
# Frame the frozen workspace and the same std capture the driver uses.
LC_ALL=C perl -e '
    sub contents { open my $f, "<", $_[0] or die "$_[0]: $!"; local $/; return scalar <$f> }
    my $std = shift;
    print pack("Q<", -s $std), contents($std);
    for my $p (sort @ARGV) {
        my $file = contents($p);
        print pack("V/a*V/a*", $p, $file);
        next unless $p =~ m{^([^/]+)/hirsel.hcfg$};
        my $dir = $1;
        my ($sources) = $file =~ /sources:\s*\[([^\]]*)\]/s or die "missing sources: $p";
        for my $name ($sources =~ /\(\s*"([^"]+\.hirsel)"/g) {
            print pack("V/a*V/a*", "$dir/$name", contents("$dir/$name"));
        }
    }
' "$(dirname "$hirsel")/toolchain/std@1.capture" hirsel.hcfg hirsel.lock */hirsel.hcfg |
    "$READER_EMITTER" "$target" >component.o
"${LLVM_SYS_231_PREFIX:-/usr}/bin/llvm-ar" rcsD libhirsel_distribution.a component.o
mv libhirsel_distribution.a "$out"
