# Sourced from the checkout root. Resolves HIRSEL and RT_BUILD when the runner did not supply them:
# the CLI comes from the pinned seed (Linux x86-64 only) and rt-build is built from this checkout.
if [[ -z ${HIRSEL:-} ]]; then
    [[ $(uname -s)-$(uname -m) == Linux-x86_64 ]] || { echo "set HIRSEL: no pinned seed for this host" >&2; exit 1; }
    HIRSEL=$(tools/compiler-cycle native)
fi
HIRSEL=$(realpath "$HIRSEL")
if [[ -z ${RT_BUILD:-} ]]; then
    mkdir -p target/hirsel-ci/builder
    (cd compiler && "$HIRSEL" build hirsel-runtime-build --frozen -o rt-build)
    mv -f compiler/rt-build target/hirsel-ci/builder/rt-build
    RT_BUILD=$PWD/target/hirsel-ci/builder/rt-build
fi
export HIRSEL RT_BUILD
