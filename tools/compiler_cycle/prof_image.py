"""Build and cache the checked Hirsel native image/debug reader via NativeBuildCache (no Buck)."""

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

from .build_cache import BuildResult, ComponentSpec, NativeBuildCache
from .development import open_development
from .errors import Refused
from .producer import fresh_layout

ROOT = Path(__file__).resolve().parents[2]
STD_UNITS = (
    ("std.bits", "core/std/bits.hirsel"),
    ("std.int", "core/std/int.hirsel"),
    ("std.float", "core/std/float-ieee.hirsel"),
    ("std.float", "core/std/float-math.hirsel"),
    ("std.float", "core/std/float.hirsel"),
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
    ("zlib_inflate", "core/hosts/prof_image/zlib_inflate.hirsel"),
    ("bytes_io", "core/hosts/prof_image/bytes_io.hirsel"),
    ("demangle", "core/hosts/prof_image/demangle.hirsel"),
    ("object", "core/hosts/prof_image/object.hirsel"),
    ("dwarf_line", "core/hosts/prof_image/dwarf_line.hirsel"),
    ("dwarf_info", "core/hosts/prof_image/dwarf_info.hirsel"),
    ("cfi", "core/hosts/prof_image/cfi.hirsel"),
    ("image", "core/hosts/prof_image/image.hirsel"),
    ("panic_trace", "core/hosts/prof_image/panic_trace.hirsel"),
    ("record", "core/hosts/prof_image/record.hirsel"),
    ("procfs", "core/hosts/prof_image/procfs.hirsel"),
    ("perf_policy", "core/hosts/prof_image/perf_policy.hirsel"),
    ("hprof_format", "core/hosts/prof_image/hprof_format.hirsel"),
    ("prof_import", "core/hosts/prof_image/prof_import.hirsel"),
    ("prof_viewer_template", "core/hosts/prof_image/prof_viewer_template.hirsel"),
    ("prof_export", "core/hosts/prof_image/prof_export.hirsel"),
    ("prof_export", "core/hosts/prof_image/prof_export-timeline.hirsel"),
    ("prof_post_release", "core/hosts/prof_image/prof_post_release.hirsel"),
    ("prof_query_joins", "core/hosts/prof_image/prof_query_joins.hirsel"),
    ("prof_query_joins", "core/hosts/prof_image/prof_query_joins-units.hirsel"),
    ("prof_query", "core/hosts/prof_image/prof_query.hirsel"),
    ("prof_query", "core/hosts/prof_image/prof_query-annotate.hirsel"),
    ("prof_rolling", "core/hosts/prof_image/prof_rolling.hirsel"),
    ("prof_rolling", "core/hosts/prof_image/prof_rolling-cpu.hirsel"),
    ("main", "core/hosts/prof_image/main.hirsel"),
)
GRANT_FLAGS = ("--grant", "ReadOnlyDir=.")


def component_spec(root: Path = ROOT) -> ComponentSpec:
    return ComponentSpec(
        name="prof-image",
        units=tuple((module, root / rel) for module, rel in (*STD_UNITS, *PROF_IMAGE_UNITS)),
        flags=GRANT_FLAGS,
    )


def build(
    root: Path = ROOT,
    *,
    materialize: Path | None = None,
    cache: NativeBuildCache | None = None,
) -> BuildResult:
    """Build and cache the checked Hirsel prof-image executable via NativeBuildCache."""
    spec = component_spec(root)
    if cache is not None:
        return cache.build_component(spec, materialize=materialize, mode=0o555)
    with NativeBuildCache.open() as opened:
        return opened.build_component(spec, materialize=materialize, mode=0o555)


def run_laws(root: Path = ROOT) -> str:
    """Compile and execute core/hosts/prof_image/image_laws.hirsel via the dev producer."""
    units = [(m, (root / p).read_bytes()) for m, p in (*STD_UNITS, *PROF_IMAGE_UNITS) if m != "main"]
    laws_src = (root / "core/hosts/prof_image/image_laws.hirsel").read_text(encoding="utf-8")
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
    parser.add_argument("--output", type=Path, help="materialize the verified executable at this path")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="hirsel-prof-image-") as tmp:
        dest = args.output if args.output is not None else (Path(tmp) / "prof-image" if args.check else None)
        result = build(ROOT, materialize=dest)
        print(f"{result.digest} hit={int(result.hit)} scope={result.scope} key={result.key}")
        if args.check:
            assert dest is not None
            run = subprocess.run(
                [str(dest), "self-test", "crates/hirsel-prof/testdata"],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            if run.returncode != 0:
                raise Refused(run.stderr.strip() or f"self-test exited {run.returncode}")
            print(run.stdout, end="")
            print(run_laws(ROOT), end="")
            parity = subprocess.run(
                [sys.executable, "-B", str(ROOT / "tools/tests/prof_export_pprof.py"), "--binary", str(dest)],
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
