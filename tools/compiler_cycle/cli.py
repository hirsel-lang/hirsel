"""CLI entry point for tools/compiler-cycle."""

from __future__ import annotations

import sys

from .errors import Refused

USAGE = (
    "usage:\n"
    "  tools/compiler-cycle native           stage this checkout's CLI from the pinned seed; print HIRSEL_BIN\n"
    "  tools/compiler-cycle config-exporter  stage the native config exporter; print HIRSEL_CONFIG_EXPORTER"
)


def main(argv: list[str] | None = None) -> int:
    args_list = list(sys.argv[1:] if argv is None else argv)
    if args_list in (["native"], ["config-exporter"]):
        from . import cache, seed

        try:
            print(seed.fetch_seed_cli() if args_list[0] == "native" else cache.stage_config_export(out_rel="target/hirsel-config-export")["exporter"])
        except (Refused, OSError, ValueError) as exc:
            print(f"compiler-cycle: refused: {exc}", file=sys.stderr)
            return 2
        return 0
    print(USAGE, file=sys.stdout if args_list in ([], ["-h"], ["--help"]) else sys.stderr)
    return 0 if args_list in (["-h"], ["--help"]) else 2
