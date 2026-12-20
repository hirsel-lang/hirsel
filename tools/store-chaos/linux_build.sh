#!/usr/bin/env bash
set -euo pipefail

build_disk_fixture() {
  local output=$1 target=$2 compiler=$3 runtime=$4
  mkdir -p "$output"
  python3 - "$output" "$target" "$compiler" "$runtime" <<'PY'
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, 'core/tools')
from store_tests import ROOT, inputs, native_fixture
sys.path.insert(0, 'tools/store-chaos')
from build import build_oracle

output, target, compiler, runtime = sys.argv[1:]
build_oracle(compiler, Path(output), target)
corpus = inputs(ROOT, compiler=compiler)
corpus['packages'][-1]['sources'].append(dict(
    file=str(ROOT / 'tools/store-chaos/fixture.hirsel'), modules=['store'], signatures=False))
with tempfile.TemporaryDirectory(dir=output) as tmp:
    work = Path(tmp).resolve()
    package = native_fixture(compiler, work / 'fixture', corpus, 'store@1/store/chaos_main', [])
    command = [compiler, 'build', package, '--backend', 'direct', '--target', target,
               '--runtime', Path(runtime).resolve(strict=True), '--dir', '.',
               '--set', 'build.root_limit=1073741824', '--set', 'build.workers=1', '-o', 'chaos']
    for grant in ('Clock', 'Random', 'Tasks', 'Stdout', 'Stdin'):
        command.extend(['--grant', grant])
    subprocess.run(command, cwd=work, check=True)
    (work / 'chaos').replace(Path(output) / 'fixture')
PY
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  cd "$(dirname "$0")/../.."
  output=$1
  arch=${2:-$(uname -m)}
  compiler=$(realpath -- "${HIRSEL_BIN:-$(command -v hirsel)}")
  kit=$(dirname "$compiler")
  if [[ -z ${HIRSEL_DISK_FAULT_RUNTIME:-} ]]; then
    source tools/store-chaos/private_faults.sh
    target=linux-$arch
    private_fault_runtimes "$compiler" "$output/private" "${target/aarch64/arm64}"
  fi
  build_disk_fixture "$output" "$arch-unknown-linux-gnu" "$compiler" "$HIRSEL_DISK_FAULT_RUNTIME"
  mkdir "$output/verifier"
  cp -L "$compiler" "$output/verifier/hirsel"
  cp -RL "$kit"/{toolchain,lib,libexec,runtime} "$output/verifier/"
  cp tools/store-chaos/{fault_disk,linux_guest,linux_devices,recover,ring}.py "$output/"
fi
