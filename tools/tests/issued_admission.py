"""Exercise the private launcher against the full publication verifier, offline.

Run python3 -B -m tools.tests.issued_admission HIRSEL [test flags].
The Direct consumer of the reached result is in issued_launch.py --direct.
"""
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from tools.tests.issued_launch import OWNER, ROOT, stage


LOCK_PACKAGES = (
    "hirsel.ai/source@1",
    "local/hirsel_code_admission@0",
    "local/hirsel_native_archive@0",
    "local/hirsel_read_source@0",
    "std@1",
)


def _admitted_lock():
    source = (ROOT / "compiler/hirsel.lock").read_text()
    rows = []
    for pkg in LOCK_PACKAGES:
        match = re.search(
            rf'^        \("{re.escape(pkg)}", LockRow\(\n(?:.*?\n)*?        \)\),$',
            source,
            flags=re.MULTILINE,
        )
        assert match is not None, f"missing {pkg} in compiler/hirsel.lock"
        rows.append(match.group(0))
    return (
        "// hirsel.lock: written by hirsel; do not edit.\n"
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        + "\n".join(rows)
        + "\n    ],\n)\n"
    )


def stage_admission(work):
    members = ("hirsel-code-admission", "hirsel-native-archive", "hirsel-read-source", "hirsel-source")
    for name in members:
        shutil.copytree(ROOT / "compiler" / name, work / name)
    package = work / members[0]
    host = work / "host"
    host.mkdir()
    stage(host)
    sources, tests = (host / "hirsel.hcfg").read_text().split("tests: Some(")

    def rows(section, extra):
        paths = [host / name for name in re.findall(r'\("([^"]+\.hirsel)", "net_host"\)', section)]
        paths.extend(OWNER / name for name in extra)
        for path in paths:
            shutil.copyfile(path, package / ("net-" + path.name))
            yield f'("net-{path.name}", "net_host"),'

    manifest = package / "hirsel.hcfg"
    source, test = manifest.read_text().split("tests: Some(")
    primary = rows(sources, ("u18_reached.hirsel", "u18_admission.hirsel"))
    laws = rows(tests, ("u18_admission_laws.hirsel",))
    source = source.replace("sources: [", "sources: [\n" + "\n".join(primary), 1)
    test = test.replace("sources: [", "sources: [\n" + "\n".join(laws), 1)
    manifest.write_text(source + "tests: Some(" + test)
    paths = ", ".join(f'"{name}"' for name in members)
    (work / "hirsel.hcfg").write_text(f"pkg_v1.Workspace(members: [{paths}])\n")
    (work / "hirsel.lock").write_text(_admitted_lock())
    return package


if __name__ == "__main__":
    raw = sys.argv[1]
    hirsel = str(Path(raw).resolve()) if ("/" in raw or Path(raw).exists()) else raw
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        package = stage_admission(work)
        subprocess.run([hirsel, "test", "--all", package.name, *sys.argv[2:], "--rerun",
                        "--fixture", f"wasm_laws={ROOT / 'core/programs/wasm_laws'}",
                        "--exact", "local/hirsel_code_admission@0/net_host/admission_checks_the_issued_root_before_activation"],
                       cwd=work, check=True)
