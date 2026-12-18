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


def _operands(line: str, bases: dict[str, str]) -> tuple[set[str], set[str]]:
    lhs, _, rhs = line.rpartition(" = ")
    if line.startswith("address "):
        addr = line.split()[1]
        if addr not in bases:
            raise Refused(f"missing cleanup address {addr}")
        lhs, rhs = addr, bases[addr]
    return set(re.findall(r"\b[av]\d+\b", rhs)), set(re.findall(r"\b[av]\d+\b", lhs))


def cleanup_names(graph: str, target: str) -> set[str]:
    """Names read before definition on the failure path, including helper arguments."""
    blocks = dict(re.findall(r"^(b\d+)(?:\([^)]*\))?:\n((?:  .*\n)+)", graph, re.M))
    bases = dict(re.findall(r"^addr (a\d+) = (.*)$", graph, re.M))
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
            read, written = _operands(line.strip(), bases)
            uses.update(read - defined)
            defined.update(written)
    raise Refused("initializer cleanup does not propagate")


def source_rows(graph: str, omit_own: bool) -> tuple[dict, dict]:
    """Forward use-before-definition walk for the constructor's straight-line
    initialization and propagation blocks. Include later failures in both arms.
    """
    bases = dict(re.findall(r"^addr (a\d+) = (.*)$", graph, re.M))
    blocks = {}
    lines = []
    insts = []
    for line in graph.splitlines():
        if match := re.match(r"^(b\d+)(?:\(.*\))?:$", line):
            blocks[match[1]] = len(lines)
        elif line.startswith("  "):
            op = line.strip()
            if op.startswith(("switch ", "branch ", "raise ", "unreachable")):
                raise Refused(f"unexpected constructor control flow: {op}")
            if not op.startswith(("jump ", "return", "propagate")):
                insts.append(len(lines))
            lines.append(op)
    operands = [_operands(line, bases) for line in lines]
    targets = {}
    for i, line in enumerate(lines):
        if m := re.search(r"(?:jump|fail) (b\d+)$", line):
            if m[1] not in blocks:
                raise Refused(f"missing constructor block {m[1]}")
            targets[i] = blocks[m[1]]

    def live(start):
        todo = [(start + 1, frozenset())]
        if not omit_own and start in targets:
            todo.append((targets[start], frozenset()))
        seen, names = set(), set()
        while todo:
            i, defined = todo.pop()
            if (i, defined) in seen:
                continue
            if i >= len(lines) or len(seen) > 1024:
                raise Refused("invalid constructor path")
            seen.add((i, defined))
            read, written = operands[i]
            names.update(read - defined)
            if i in targets:
                todo.append((targets[i], defined))
            if not lines[i].startswith(("jump ", "return", "propagate")):
                todo.append((i + 1, defined | written))
        return sorted(names, key=lambda n: (n[0] == "a", int(n[1:])))

    after, sites = {}, {}
    for k, i in enumerate(insts):
        names = after[str(k)] = live(i)
        if re.search(r"\bcall |^step\b", lines[i]):
            sites[str(k)] = [n for n in names if n not in operands[i][1]]
    return after, sites


def check_source(witness: dict, omit_own: bool) -> None:
    report = witness["report"]
    check_capture(report, witness["first"], witness["second"])
    graph = witness["graph"]
    names = cleanup_names(graph, witness["failure"])
    if len(names) != 1:
        raise Refused(f"expected one cleanup input, got {sorted(names)}")
    name = witness["cleanup_name"] = next(iter(names))
    site = str(witness["second"])
    full = source_rows(graph, False)
    edited = source_rows(graph, True)
    for field, base, edit in zip(("after", "sites"), full, edited):
        expected = dict(base)
        expected[site] = [n for n in base[site] if n != name]
        if name not in base[site] or name in edit[site]:
            raise Refused(f"{name} is not failure-only at i{site} in {field}")
        if edit != expected or report[field] != (edit if omit_own else base):
            raise Refused(f"unexpected construction {field} at i{site}")


def check_capture(report: dict, first: int, second: int) -> None:
    """The constructor's stack addresses are direct, with no chained bases."""
    sites = report["sites"]
    if str(first) not in sites or str(second) not in sites:
        raise Refused("missing constructor capture site")
    homes = sorted({n for names in sites.values() for n in names}, key=lambda n: (n[0] == "a", int(n[1:])))
    if report["homes"] != {n: 16 + 8 * i for i, n in enumerate(homes)} or report["frame_size"] != 16 + 8 * len(homes):
        raise Refused("inconsistent constructor frame or homes")
    expected = {i: [n for n in names if n.startswith("a")] for i, names in sites.items()}
    if report["resume_refused"] or report["resume"] != expected:
        raise Refused("inconsistent constructor resume plan")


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
