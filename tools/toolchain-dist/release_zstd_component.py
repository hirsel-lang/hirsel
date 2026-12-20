"""Archive the single sealed release codec object for a host target."""
from pathlib import Path
import subprocess
import sys
import tempfile


def build(compiler, sources, llvm_ar, output, target, work):
    with tempfile.TemporaryDirectory(dir=work, prefix="release-zstd-") as directory:
        member = Path(directory) / "hirsel_release_zstd_v1.o"
        sources = Path(sources)
        subprocess.run([compiler, "--emit-closed-component", sources / "compiler/hirsel-release-zstd",
                        "--emit", "module", "--backend", "llvm", "--target", target,
                        "--source-core", "--source-std", "--libraries", sources / "core",
                        "--store", member.parent / "cas", "-o", member], check=True)
        archive_format = "darwin" if target == "aarch64-apple-darwin" else "gnu"
        subprocess.run([llvm_ar, "rcsD", f"--format={archive_format}", output, member], check=True)


if __name__ == "__main__":
    build(*sys.argv[1:])
