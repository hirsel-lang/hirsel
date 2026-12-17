"""Check both //tools/target-shell:exec-shells images without executing either.

Run with HIRSEL X86_SHELL X86_DESCRIPTOR ARM_SHELL ARM_DESCRIPTOR. Descriptors
are the hex TargetShell pins from Runtime for these particular builds.
"""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
COMPILER = HERE.parents[1] / "compiler"
ABIS = (
    "def08a5d15ff9646600341cc1052709c52784eb87a08a7ce4e60fbe110dba637",
    "2f97ab44f72aa9c3d0364fb789aff5e243f1bd86d256bed5f43c3656b6cb24c5",
)


def build(driver, work):
    # Attach a test entry to the standalone module so placement stays private.
    src = COMPILER / "hirsel-compiler"
    pkg = work / src.name
    pkg.mkdir()
    (work / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["hirsel-compiler", "hirsel-source"])\n')
    shutil.copytree(COMPILER / "hirsel-source", work / "hirsel-source")
    for path in src.glob("*.hirsel"):
        shutil.copyfile(path, pkg / path.name)
    manifest = (src / "hirsel.hcfg").read_text().split("    tests:", 1)[0]
    manifest = manifest.replace('("main.hirsel", "main")', '("main.hirsel", "standalone")')
    (pkg / "hirsel.hcfg").write_text(manifest + '''    tests: None,
    program: Some(Program(module: Some("standalone"), grants: Some([Stdin, Stdout, Stderr]))),
)
''')
    helpers = (src / "tests/standalone_laws.hirsel").read_text()
    members = helpers[helpers.index("fn st_x86_member"):helpers.index("fn st_check_source")]
    (pkg / "main.hirsel").write_text(members + Path(__file__).with_suffix(".hirsel").read_text())
    law = work / "check"
    subprocess.run([driver, "build", pkg, "--backend", "cranelift", "-o", law], check=True)
    return law


def main(driver, x86, x86_pin, arm, arm_pin):
    with tempfile.TemporaryDirectory() as tmp:
        law = build(driver, Path(tmp))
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
