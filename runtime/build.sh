#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
suite=build
if [[ ${1:-} == --launcher ]]; then suite=launcher; shift; fi
if [[ ${1:-} == --prof ]]; then suite=prof; shift; fi
index=1
if [[ ${1:-} == --private-faults ]]; then index=2; fi
tool=$(realpath "${!index:?pass rt-build}")
cli=${KIT:-$(dirname "$tool")}/hirsel
if [[ -n ${HIRSEL:-} ]]; then
    cli=$(command -v "$HIRSEL")
elif [[ ! -x $cli ]]; then
    cli=$HOME/.cache/hirsel/self-host/hirsel
fi
cli=$(realpath -e "$cli")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=obj <"$here/tests/native/host.hirsel" >"$work/host.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_test_main "$work/host.o" -o "$work/host"
cp -R "$here/tests"/{hirsel.hdata,hirsel.lock,driver} "$work/"
(cd "$work" && "$cli" build driver --frozen -o run --grant Stdin --grant Stdout --grant Stderr --grant 'Env=HIRSEL,HIRSEL_LIBRARIES,HOME,LLD_DIR,LD64_LLD,LD64,QEMU_LD_PREFIX') >&2
"$work/host" "$work/run" "$suite" "$here" "$@"
