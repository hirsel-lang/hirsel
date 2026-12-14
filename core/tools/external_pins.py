from dataclasses import dataclass
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "core/tools"))
from pinned_workspace import REALTIME, repositories, stage  # noqa: E402

COHORTS = {"realtime": REALTIME}


class PinError(Exception):
    pass


@dataclass(frozen=True)
class Member:
    pinset: str
    alias: str
    package: str
    root: str
    url: str
    rev: str
    dir: str

    @property
    def label(self):
        return f"{self.pinset}/{self.alias}"


def pinned_members(compiler, cohorts=COHORTS):
    found = []
    for pinset, directory in sorted(cohorts.items()):
        for (url, rev, _), sources in repositories(directory, compiler).items():
            for alias, source in sources.items():
                found.append(Member(pinset, alias, source["package"].split("@")[0], source["root"],
                                    url, rev, source["member"]))
    return found


def run(command, **options):
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, errors="replace", **options)
    if result.returncode:
        shown = " ".join(str(part) for part in command)
        raise PinError(f"{shown} exited {result.returncode}:\n{result.stdout.strip()}")
    return result.stdout


def materialize(compiler, members, scratch, package_store, env, cohorts=COHORTS):
    sources = {}
    if not package_store.exists():
        shutil.copytree(ROOT / "core/vendor", package_store)
    for pinset in sorted({member.pinset for member in members}):
        run([compiler, "fetch", cohorts[pinset], "--locked", "--libraries", ROOT / "core",
             "--package-store", package_store], env=env)
        sources[pinset] = stage(cohorts[pinset], scratch / pinset, compiler, fetch=True,
                                env=env, package_store=package_store)
    located = []
    for member in members:
        source = sources[member.pinset][member.alias if member.dir == "." else member.dir]
        if source["root"] != member.root or source["manifest"]["name"] != member.package:
            raise PinError(f"{member.label}: staged package differs from the selected pin")
        located.append((member, source["directory"]))
    return located
