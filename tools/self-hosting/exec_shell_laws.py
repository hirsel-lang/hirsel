"""Check both //tools/target-shell:exec-shells images without executing either.

Run with COMPILER HOST_SHELL HOST_PIN X86_SHELL X86_PIN ARM_SHELL ARM_PIN.
Use a Direct compiler and registered live host shell to build the driver.
The two Exec shells are data. Supply independent TargetShell pins in hex.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from registered_shell import standalone
from tools.compiler_cycle.seed import package_units


HERE = Path(__file__).resolve().parent
COMPILER = HERE.parents[1] / "compiler"
ABIS = (
    "d45152b0b72059b94796dbe08e22967b900a9c691c8bdd67c59b7f78c03ebe4c",
    "f24f7d110eb58723cf75c6786cb1f7b9711efae4cc073c546276d0d087ea02e4",
)


def build(compiler, kit, work):
    src = COMPILER / "hirsel-compiler"
    helpers = (src / "tests/standalone_laws.hirsel").read_bytes()
    members = helpers[helpers.index(b"fn st_x86_member"):helpers.index(b"fn st_check_source")]
    # The flat entry belongs to the last unit. Keep the private placement
    # helpers and the law in that same unit with the standalone module.
    units = []
    module = []
    for path, name in package_units(src):
        if path == src / "main.hirsel":
            continue
        if name == "standalone":
            module.append(path.read_bytes())
        else:
            units.append((name, path.read_bytes()))
    module.extend([members, Path(__file__).with_suffix(".hirsel").read_bytes()])
    units.append(("standalone", b"\n".join(module)))
    return standalone(compiler, kit, units, [], work / "check")


def main(compiler, host, host_pin, x86, x86_pin, arm, arm_pin):
    with tempfile.TemporaryDirectory() as tmp:
        law = build(compiler, (Path(host).read_bytes(), host_pin), Path(tmp))
        for index, (path, pin) in enumerate(((x86, x86_pin), (arm, arm_pin))):
            header = bytes([index]) + bytes.fromhex(ABIS[index]) + bytes.fromhex(pin)
            if len(header) != 65:
                raise ValueError("expected a SHA-256 descriptor")
            result = subprocess.run([law], input=header + Path(path).read_bytes(),
                                    stdout=subprocess.PIPE, check=True)
            if result.stdout != b"ok\n":
                raise ValueError("missing shell law receipt")
            print("passed", path, pin, flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
