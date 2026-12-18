"""Build and cache the checked Hirsel native image/debug reader outside Buck."""

import argparse
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

from .cache import cache_root
from .development import open_development
from .errors import Refused
from .producer import fresh_layout
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
STD_UNITS = (
    ("std.bits", "core/std/bits.hirsel"),
    ("std.int", "core/std/int.hirsel"),
    ("std.char", "core/std/char.hirsel"),
    ("std.list", "core/std/list.hirsel"),
    ("std.string", "core/std/string-find.hirsel"),
    ("std.string", "core/std/string-unicode.hirsel"),
    ("std.string", "core/std/string.hirsel"),
    ("std.cursor", "core/std/cursor.hirsel"),
    ("std.crc32", "core/std/crc32.hirsel"),
    ("std.sha256", "core/std/sha256.hirsel"),
    ("std.flate", "core/std/flate-fast.hirsel"),
    ("std.flate", "core/std/flate.hirsel"),
    ("std.zstd_encode", "core/std/zstd_encode-literals.hirsel"),
    ("std.zstd_encode", "core/std/zstd_encode-parse.hirsel"),
    ("std.zstd_encode", "core/std/zstd_encode.hirsel"),
    ("std.zstd", "core/std/zstd-header.hirsel"),
    ("std.zstd", "core/std/zstd-tables.hirsel"),
    ("std.zstd", "core/std/zstd-frame.hirsel"),
    ("std.zstd", "core/std/zstd-encoder.hirsel"),
    ("std.zstd", "core/std/zstd.hirsel"),
    ("std.path_pattern", "core/std/path_pattern.hirsel"),
    ("std.path", "core/std/path.hirsel"),
    ("std.dir", "core/std/dir.hirsel"),
    ("std.file", "core/std/file.hirsel"),
    ("std.io", "core/std/io.hirsel"),
)
PROF_IMAGE_UNITS = (
    ("zlib_inflate", "tools/prof-image/zlib_inflate.hirsel"),
    ("bytes_io", "tools/prof-image/bytes_io.hirsel"),
    ("demangle", "tools/prof-image/demangle.hirsel"),
    ("object", "tools/prof-image/object.hirsel"),
    ("dwarf_line", "tools/prof-image/dwarf_line.hirsel"),
    ("dwarf_info", "tools/prof-image/dwarf_info.hirsel"),
    ("cfi", "tools/prof-image/cfi.hirsel"),
    ("image", "tools/prof-image/image.hirsel"),
    ("panic_trace", "tools/prof-image/panic_trace.hirsel"),
    ("record", "tools/prof-image/record.hirsel"),
    ("procfs", "tools/prof-image/procfs.hirsel"),
    ("perf_policy", "tools/prof-image/perf_policy.hirsel"),
    ("hprof_format", "tools/prof-image/hprof_format.hirsel"),
    ("prof_import", "tools/prof-image/prof_import.hirsel"),
    ("prof_export", "tools/prof-image/prof_export.hirsel"),
    ("prof_query_joins", "tools/prof-image/prof_query_joins.hirsel"),
    ("prof_query", "tools/prof-image/prof_query.hirsel"),
    ("main", "tools/prof-image/main.hirsel"),
)
GRANT_FLAGS = ("--grant", "ReadOnlyDir=.")


def read_units(root: Path = ROOT) -> list[tuple[str, bytes]]:
    return [(module, (root / rel).read_bytes()) for module, rel in (*STD_UNITS, *PROF_IMAGE_UNITS)]


def input_digest(producer_sha256: str, units: list[tuple[str, bytes]]) -> str:
    h = hashlib.sha256()
    h.update(b"hirsel.prof-image.v1\0")
    h.update(producer_sha256.encode("ascii"))
    for flag in GRANT_FLAGS:
        h.update(b"\0")
        h.update(flag.encode("utf-8"))
    for module, text in units:
        h.update(b"\0")
        h.update(module.encode("utf-8"))
        h.update(b":")
        h.update(sha256_bytes(text).encode("ascii"))
    return h.hexdigest()


def cached_path(key: str) -> Path:
    return cache_root() / "prof-image" / key / "prof-image"


def build(root: Path = ROOT) -> tuple[Path, str]:
    """Ensure the checked Hirsel prof-image executable is built and cached."""
    with tempfile.TemporaryDirectory(prefix="hirsel-prof-image-") as tmp:
        work = Path(tmp)
        producer = open_development(work)
        producer_sha = producer["record"]["producer_sha256"]
        units = read_units(root)
        key = input_digest(producer_sha, units)
        cached = cached_path(key)
        sha_file = cached.with_suffix(".sha256")
        if cached.is_file() and not cached.is_symlink() and sha_file.is_file():
            expected = sha_file.read_text(encoding="ascii").strip()
            if len(expected) == 64 and sha256_file(cached) == expected:
                return cached, expected
        dest = work / "prof-image"
        result = fresh_layout(
            producer["path"],
            producer["kit"],
            units,
            dest,
            expected_sha256=producer_sha,
            flags=GRANT_FLAGS,
        )
        if result["rc"]:
            raise Refused(f"prof-image layout failed ({result['rc']}): {result['stderr']}")
        if units != read_units(root):
            raise Refused("prof-image sources changed during layout")
        image = dest.read_bytes()
        digest = result["candidate_sha256"]
        if sha256_bytes(image) != digest:
            raise Refused("prof-image bytes changed after layout")
        atomic_write_bytes(cached, image, mode=0o555)
        atomic_write_bytes(sha_file, (digest + "\n").encode("ascii"), mode=0o444)
        return cached, digest


def run_laws(root: Path = ROOT) -> str:
    """Compile and execute tools/prof-image/tests/image_laws.hirsel via the dev producer."""
    units = [(m, (root / p).read_bytes()) for m, p in (*STD_UNITS, *PROF_IMAGE_UNITS) if m != "main"]
    laws_src = (root / "tools/prof-image/tests/image_laws.hirsel").read_text(encoding="utf-8")
    laws_pub = laws_src.replace("@test\nfn ", "pub fn ")
    runner = (
        "pub fn main(out: Stdout) -> Result[(), Exit] waits {\n"
        "    image_laws.macho_uuid_slide_and_compact_unwind_work()\n"
        "    image_laws.runtime_classification_and_demangling_match_rust_oracle()\n"
        "    image_laws.unwind_after_frame_record_and_short_copy_match_rust_oracle()\n"
        "    image_laws.unwind_cfi_failure_probe_root_and_frame_record_match_rust_oracle()\n"
        "    image_laws.compact_unwind_compressed_page_and_aarch64_ra_sign_state_work()\n"
        "    image_laws.procfs_maps_kallsyms_slab_and_crc32_match_rust_oracle()\n"
        "    image_laws.perf_policy_events_attr_decode_sorter_and_ring_plan_match_rust_oracle()\n"
        "    image_laws.hprof_framed_v1_codec_and_refusals_work()\n"
        "    image_laws.hirsobs5_import_and_all_14_queries_match_rust_oracle()\n"
        "    image_laws.timeline_redaction_and_pprof_protobuf_match_rust_oracle()\n"
        "    stdout.write(out, \"PASS all prof-image laws (macho, runtime_names, unwind, compact, aarch64_ra_sign, procfs, perf_policy, hprof-v1, hirsobs5, 14-queries, timeline, pprof)\\n\") ?=> |_| Exit(status: 74)\n"
        "    Ok(())\n"
        "}\n"
    ).encode("utf-8")
    units.extend([("image_laws", laws_pub.encode("utf-8")), ("main", runner)])
    with tempfile.TemporaryDirectory(prefix="hirsel-prof-laws-") as tmp:
        work = Path(tmp)
        producer = open_development(work)
        dest = work / "prof-image-laws"
        result = fresh_layout(
            producer["path"],
            producer["kit"],
            units,
            dest,
            expected_sha256=producer["record"]["producer_sha256"],
        )
        if result["rc"]:
            raise Refused(f"prof-image laws layout failed ({result['rc']}): {result['stderr']}")
        run = subprocess.run([str(dest)], cwd=root, capture_output=True, text=True)
        if run.returncode != 0:
            raise Refused(run.stderr.strip() or f"prof-image laws exited {run.returncode}")
        return run.stdout


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="run real-image self-tests and laws after building")
    args = parser.parse_args()
    path, digest = build(ROOT)
    print(f"{path} {digest}")
    if args.check:
        run = subprocess.run(
            [str(path), "self-test", "crates/hirsel-prof/testdata"],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if run.returncode != 0:
            raise Refused(run.stderr.strip() or f"self-test exited {run.returncode}")
        print(run.stdout, end="")
        print(run_laws(ROOT), end="")
        parity = subprocess.run(
            [sys.executable, "-B", str(ROOT / "tools/tests/prof_export_pprof.py")],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if parity.returncode != 0:
            raise Refused(parity.stderr.strip() or f"prof_export_pprof exited {parity.returncode}")
        print(parity.stdout, end="")


if __name__ == "__main__":
    try:
        main()
    except (OSError, Refused) as exc:
        sys.exit(f"prof-image: {exc}")
