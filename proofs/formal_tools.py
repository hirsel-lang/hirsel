"""Pinned external tools for Store and Runner model checks, Fleet election and the Fleet Veil proof.

The tools live outside the repository, under FORMAL_TOOLS (default
~/.local/opt/fleet-formal) and VEIL_DIR (default /tmp/ref-veil). A runner
refuses a tool whose bytes or revision differ from its pin here.

    python3 proofs/formal_tools.py --fetch [tlc] [veil]
        install each named tool (default tlc): the TLC jar from the pinned TLA+ VS Code extension
        on Open VSX and the CommunityModules jar from its release into FORMAL_TOOLS, Veil cloned
        into VEIL_DIR
"""

import functools
import hashlib
import io
import os
from pathlib import Path
import subprocess
import sys
import time
import urllib.request
import zipfile

TOOLS = Path(os.environ.get("FORMAL_TOOLS", Path.home() / ".local" / "opt" / "fleet-formal"))
VEIL_DIR = Path(os.environ.get("VEIL_DIR", "/tmp/ref-veil"))

# tla2tools.jar built from tlaplus/tlaplus 5073dc59fc5b1e90558b178f034f910a0d1aab2d (its X-Git-Revision).
# Upstream re-publishes its v1.8.0 release asset in place, so these exact bytes come from the
# extension/tools/tla2tools.jar of tlaplus.vscode-ide 2026.12.31944 on Open VSX, an archive pinned by size and sha256.
TLC = ("tla2tools-1.8.0.jar", "05d7411488abe0abaa2a9f6c8cbb2a1cfa5003e25775b3b8e4c80999bb32f63e")
TLC_ARCHIVE = ("https://open-vsx.org/api/tlaplus/vscode-ide/2026.12.31944/file/tlaplus.vscode-ide-2026.12.31944.vsix",
               18583255, "815687776582ef36657d17b93bde5d5ac7975e28c7b867cc036f6815e9fa9702")
# tlaplus/CommunityModules release 202611191749, its CommunityModules-deps.jar asset.
COMMUNITY = ("CommunityModules-deps.jar", "5ca48222f7d137accbbae1e632ccfee14d786a2ad16ee31fe27fc540ee2dd8ba")
COMMUNITY_URL = "https://github.com/tlaplus/CommunityModules/releases/download/202611191749/CommunityModules-deps.jar"
# The most any download may send; the pinned archive and jars are far smaller.
DOWNLOAD_LIMIT = 64 << 20
VEIL = "b1128cc5e0df337443b268e3c78dd2aaabf2706e"
VEIL_REPO = "https://github.com/verse-lab/veil"


class Checks:
    """Which of a runner's checks run: every one, one module's (--module, a cell of proofs/cells.py), or
    none while --list prints each as `check<TAB>module<TAB>name`. A selection that runs nothing fails."""

    def __init__(self):
        self.module, self.listing, self.ran = None, False, 0

    @classmethod
    def from_args(cls, parser):
        parser.add_argument("--module", help="run only this module's checks (a proofs/cells.py cell)")
        parser.add_argument("--list", action="store_true", help="print every check and its module; run none")
        return cls()

    def configure(self, args):
        self.module, self.listing = args.module, args.list

    def want(self, module, name):
        if self.listing:
            print(f"check\t{module}\t{name}", flush=True)
            return False
        if self.module is not None and module != self.module:
            return False
        self.ran += 1
        return True

    def finish(self, failures, started):
        """Print the summary line and return the exit status."""
        if self.listing:
            return 0
        if not self.ran:
            failures.append(f"no check selected (--module {self.module})")
        print(f"== {'FAILED: ' + ', '.join(failures) if failures else 'all checks passed'} "
              f"({time.monotonic() - started:.0f}s)", flush=True)
        return 1 if failures else 0


def pinned_file(name, sha256):
    path = TOOLS / name
    if not path.is_file():
        raise SystemExit(f"Missing {path}; install the pinned {name} (sha256 {sha256})")
    actual = hashlib.sha256(path.read_bytes()).hexdigest()
    if actual != sha256:
        raise SystemExit(f"{path} has sha256 {actual}; the pin is {sha256}")
    return path


def download(url):
    with urllib.request.urlopen(url, timeout=120) as response:
        data = response.read(DOWNLOAD_LIMIT + 1)
    if len(data) > DOWNLOAD_LIMIT:
        raise SystemExit(f"{url} sends more than {DOWNLOAD_LIMIT} bytes")
    return data


def tlc_jar():
    """The TLC jar read in memory from the pinned extension archive, once its size and sha256 match."""
    url, size, sha256 = TLC_ARCHIVE
    data = download(url)
    actual = hashlib.sha256(data).hexdigest()
    if (len(data), actual) != (size, sha256):
        raise SystemExit(f"{url} has {len(data)} bytes with sha256 {actual}; the pin is {size} bytes with sha256 {sha256}")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        return archive.read("extension/tools/tla2tools.jar")


SOURCES = {TLC: tlc_jar, COMMUNITY: lambda: download(COMMUNITY_URL)}


def fetch_tlc():
    """Download each pinned jar FORMAL_TOOLS lacks from its source and check its bytes."""
    TOOLS.mkdir(parents=True, exist_ok=True)
    for (name, sha256), read in SOURCES.items():
        path = TOOLS / name
        if not path.is_file():
            data = read()
            actual = hashlib.sha256(data).hexdigest()
            if actual != sha256:
                raise SystemExit(f"the downloaded {name} has sha256 {actual}; the pin is {sha256}")
            partial = path.with_name(name + ".partial")
            partial.write_bytes(data)
            partial.rename(path)
        print(pinned_file(name, sha256))


@functools.cache
def tlc_classpath():
    return os.pathsep.join(str(pinned_file(*pin).resolve()) for pin in (TLC, COMMUNITY))


def veil():
    if not VEIL_DIR.is_dir():
        raise SystemExit(f"Missing Veil checkout at {VEIL_DIR}; clone verse-lab/veil at {VEIL} there or set VEIL_DIR")
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=VEIL_DIR, capture_output=True,
                          text=True).stdout.strip()
    if head != VEIL:
        raise SystemExit(f"Veil at {VEIL_DIR} is {head or 'not a git checkout'}; the pin is {VEIL}")
    return VEIL_DIR


def fetch_veil():
    """Clone Veil at its pinned commit into VEIL_DIR; veil() then checks the revision."""
    if not VEIL_DIR.is_dir():
        subprocess.run(["git", "clone", "--filter=blob:none", "--no-checkout", VEIL_REPO, str(VEIL_DIR)], check=True)
        subprocess.run(["git", "checkout", "--detach", VEIL], cwd=VEIL_DIR, check=True)
    print(veil())


FETCH = {"tlc": fetch_tlc, "veil": fetch_veil}

if __name__ == "__main__":
    if sys.argv[1:2] != ["--fetch"] or not set(sys.argv[2:]) <= set(FETCH):
        raise SystemExit(f"usage: formal_tools.py --fetch [{'] ['.join(FETCH)}]")
    for tool in sys.argv[2:] or ["tlc"]:
        FETCH[tool]()
