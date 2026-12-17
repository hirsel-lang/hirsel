"""Archive the single sealed release codec object for a host target."""
from pathlib import Path
import subprocess
import sys
import tempfile


def build(bootstrap, sources, llvm_ar, output, target, work):
    with tempfile.TemporaryDirectory(dir=work, prefix="release-zstd-") as directory:
        member = Path(directory) / "hirsel_release_zstd_v1.o"
        subprocess.run([bootstrap, sources, target, member, member.parent / "cas"], check=True)
        archive_format = "darwin" if target == "aarch64-apple-darwin" else "gnu"
        subprocess.run([llvm_ar, "rcsD", f"--format={archive_format}", output, member], check=True)


if __name__ == "__main__":
    build(*sys.argv[1:])
