"""Oracles for a two-field construction with a fallible second initializer."""

from __future__ import annotations

import re

from .errors import Refused


def graph_expectation(omit_own: bool) -> dict:
    # Each successful store consumes its address. a3 is different: it is
    # read only by cleanup. That use flows back through i5 to the first call
    # even with the recording join omitted at the second call.
    cleanup = [] if omit_own else ["a3"]
    return {
        "rc": 0,
        "after": {
            "0": ["v0", "v1", "a0"],
            "1": ["v0", "v1", "a0", "a1"],
            "2": ["v0", "v1", "a0", "a1", "a2"],
            "3": ["v0", "v1", "a0", "a1", "a2", "a3"],
            "4": ["v0", "v1", "v2", "a0", "a1", "a2", "a3"],
            "5": ["v0", "v1", "a1", "a2", "a3"],
            "6": ["v0", "v3", "a1", "a2", *cleanup],
            "7": ["v0", "a2"],
            "8": ["v0"],
            "9": [],
        },
        # Graph v1 has neither the leading slot-live instruction nor slot
        # storage. The two capture sites are numbered 4 and 6, not 5 and 7.
        "frame_size": 64,
        "homes": {"v0": 16, "v1": 24, "a0": 32, "a1": 40, "a2": 48, "a3": 56},
        "sites": {"4": ["v0", "v1", "a0", "a1", "a2", "a3"], "6": ["v0", "a1", "a2", *cleanup]},
        "resume": {"4": ["a0", "a1", "a2", "a3"], "6": ["a1", "a2", *cleanup]},
        "resume_refused": [],
    }


def construction_calls(graphs: list[tuple[str, str]]) -> tuple[str, str, int, int, str]:
    """Locate duo by its two calls to the raising make, never by site number."""
    raising = {name for name, body in graphs if "\n  raise unwrap" in body}
    for name, body in graphs:
        instructions = [line for line in body.splitlines() if line.startswith("  ")
                        and not re.match(r"  (?:return|jump|branch|switch|propagate|unreachable|raise)\b", line)]
        calls = [(i, m[1], m[2]) for i, line in enumerate(instructions)
                 if (m := re.search(r"\bcall (f\d+) \(.*\)(?: fail (b\d+))?$", line)) and m[1] in raising]
        if len(calls) != 2 or calls[0][1] != calls[1][1]:
            continue
        first, second = calls
        if not second[2]:
            raise Refused("second initializer has no failure edge")
        return name, body, first[0], second[0], second[2]
    raise Refused("no pair of calls to the same raising initializer")


def cleanup_names(graph: str, target: str) -> set[str]:
    """Names read before definition on the failure path, including helper arguments."""
    blocks = dict(re.findall(r"^(b\d+)(?:\([^)]*\))?:\n((?:  .*\n)+)", graph, re.M))
    seen, defined, uses = set(), set(), set()
    drops = 0
    while target in blocks and target not in seen:
        seen.add(target)
        for line in blocks[target].splitlines():
            if line == "  propagate":
                if drops == 1 and uses:
                    return uses
                raise Refused(f"second initializer cleanup reads {sorted(uses)} with {drops} drops")
            if jump := re.fullmatch(r"  jump (b\d+)", line):
                target = jump[1]
                break
            if re.search(r"\b(?:drop a\d+|call f\d+ \()", line):
                drops += 1
            lhs, _, rhs = line.rpartition(" = ")
            if line.startswith("  address "):
                addr = line.split()[1]
                lhs = addr
                base = re.search(rf"^addr {addr} = (.*)$", graph, re.M)
                if not base:
                    raise Refused(f"missing cleanup address {addr}")
                rhs = base[1]
            uses.update(set(re.findall(r"\b[av]\d+\b", rhs)) - defined)
            defined.update(re.findall(r"\b[av]\d+\b", lhs))
    raise Refused("initializer cleanup does not propagate")


def check_source_edit(before: dict, after: dict) -> None:
    """Only the failure-only name at the second call can leave a live set."""
    if before["graph_sha256"] != after["graph_sha256"]:
        raise Refused("the liveness edit changed the lowered construction")
    site = str(before["second"])
    name = before["cleanup_name"]
    for field in ("after", "sites"):
        expected = {**before["report"][field]}
        if name not in expected[site]:
            raise Refused(f"missing baseline cleanup name {name} at {site}")
        expected[site] = [n for n in expected[site] if n != name]
        if after["report"][field] != expected:
            raise Refused(f"unexpected construction {field} delta at {site}")
