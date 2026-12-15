#!/usr/bin/env python3
"""Check x86-64 release archives, including unresolved calls and embedded marker names.

Pass the x86_64 outputs of hirsel-core-rt-{,record-,prof-,prof-record-,
observed-,observed-record-,embed-}archives in that order, built with
--target-platforms //tools/buck2:release.
"""

import argparse
from pathlib import Path
import re
import subprocess
import sys


RUNTIME = re.compile(
    r"hirsel_(?:core_prof_|rt_prof_|rt_provider_issue_parked|rt_provider_os_owns)"
    r"|hirsel_(?:core_rt|rt_kernel|rt_host|rt_contained|pack)::(?:\w+::)*"
    r"(?:prof(?:_\w+)?|mem_prof|mem_sampler)::"
    r"|hirsel_rt_kernel::(?:code::frames|fiber::profile_stack_top|tasks::\w+::prof_)"
)
MARKERS = {"hirsel_core_prof_" + name for name in ("count", "link", "mark", "unit_state")}
SIGNATURES = (
    b"hirsel_core_prof_", b"HIRSOBS5", b"HIRSEL_PROFILE", b"hirsel-sampler", b"hirsel-profile",
    b"HIRSEL_OBSERVER_RECORDER_BYTES", b"HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS",
)


def check(path, mode):
    prof = mode.startswith("prof")
    observed = mode.startswith("observed")
    symbols = subprocess.check_output(["nm", "-C", str(path)], text=True)
    defined = set(re.findall(r"^[0-9a-fA-F]+ [TRDB] (\w+)$", symbols, re.MULTILINE))
    required = {"hirsel_core_launch_word", "hirsel_rt_provider_issue"}
    if prof:
        required |= MARKERS | {"hirsel_core_prof_runtime", "hirsel_rt_prof_sampler"}
    errors = [f"missing {name}" for name in sorted(required - defined)]
    for symbol, enabled in (
        ("hirsel_core_os_run_recording", mode.endswith("record")),
        ("hirsel_core_observe_charge", observed),
        ("hirsel_embed_v4_start", mode == "embed"),
    ):
        if (symbol in defined) != enabled:
            errors.append(f"unexpected presence or absence of {symbol}")
    data = path.read_bytes()
    if (b"budget_scopes_lost" in data) != observed:
        errors.append("unexpected presence or absence of charged scope report")
    if not observed:
        errors.extend(sorted({line.strip() for line in symbols.splitlines()
                              if "hirsel_rt_kernel::peak::" in line}))
    for signature in SIGNATURES:
        if (signature in data) != prof:
            errors.append(f"unexpected presence or absence of {signature!r}")
    if prof:
        if "hirsel_rt_kernel::prof::Writer" not in symbols:
            errors.append("missing writer in positive control")
    else:
        errors.extend(sorted({line.strip() for line in symbols.splitlines() if RUNTIME.search(line)}))
        if not observed and "hirsel_rt_kernel::task_heap::executing::HeapObservation" in symbols:
            errors.append("unexpected task heap observer")
    print(f"{path}  {len(errors)} violation(s)")
    for error in errors:
        print(f"  {error}")
    return len(errors)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for mode in ("plain", "record", "prof", "prof_record", "observed", "observed_record", "embed"):
        parser.add_argument(mode, type=Path)
    args = parser.parse_args()
    violations = sum(check(path, mode) for mode, path in vars(args).items())
    return int(violations != 0)


if __name__ == "__main__":
    sys.exit(main())
