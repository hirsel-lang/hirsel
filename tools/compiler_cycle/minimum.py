"""Compare the checker findings to the frozen literal cases' own expectations."""

from __future__ import annotations

import re

from .errors import Refused


def expectations(source: bytes) -> list[list]:
    """The compared fields belong to the same diagnostic as its rule and site."""
    rows = {}
    for line in source.decode().splitlines():
        if not line.startswith("// expect:"):
            continue
        match = re.fullmatch(r"// expect: (refuse|compared) (\S+) at (\d+):(\d+)(?: \| (.+) \| (.+))?", line)
        if not match:
            raise Refused(f"bad literal expectation: {line}")
        key = (match[2], int(match[3]), int(match[4]))
        if match[1] == "refuse" and key not in rows and match[5] is None:
            rows[key] = [None, None]
        elif match[1] == "compared" and rows.get(key) == [None, None] and match[5] is not None:
            rows[key] = [match[5], match[6]]
        else:
            raise Refused(f"unmatched or duplicate literal expectation: {line}")
    if not rows:
        raise Refused("no literal expectations")
    return [[*key, *pair] for key, pair in rows.items()]


def compare(subject: bytes, control: bytes, observed: dict) -> dict:
    expected = {"range": expectations(subject), "operands": expectations(control)}
    # Keep the new finding intact for a separate, exact comparison with
    # the predicted mutation. Never derive observed values from source text.
    new = [row for row in observed["range"] if row[1] == 11]
    if len(new) > 1:
        raise Refused("duplicate minimum diagnostic")
    for name in expected:
        rows = [r for r in observed[name] if not (name == "range" and r[1] == 11)]
        if rows != expected[name]:
            raise Refused(f"literal-{name} diagnostics: expected {expected[name]!r}, got {rows!r}")
    return {"minimum": new[0] if new else None, **observed}


def findings(source: bytes, session) -> list[list]:
    """Check the whole file first. The checker stops at its first refusal.
    Blank only that independent one-line function, preserving every other byte.
    """
    lines = source.splitlines(keepends=True)
    remaining = {i for i, line in enumerate(lines, 1) if line.startswith(b"fn ")}
    if not remaining or any(not lines[i - 1].endswith(b"}\n") for i in remaining):
        raise Refused("expected one literal function per line")
    rows = []
    while remaining:
        reply = session.request("check", b"".join(lines))
        meta, body = reply["meta"], reply["body"]
        if reply["status"] == 0:
            if "finding" in meta or "error" in meta or body != f"accepted: {len(remaining)} functions\n":
                raise Refused(f"inconsistent literal acceptance: {body!r}")
            break
        finding = meta.get("finding")
        if reply["status"] != 65 or not isinstance(finding, dict) or not {
            "rule", "at", "declared", "required"
        }.issubset(finding):
            raise Refused(f"missing literal finding: {body!r}")
        at = finding["at"]
        if (not isinstance(at, str) or not re.fullmatch(r"[1-9]\d*:[1-9]\d*", at)
                or not body.startswith(f"{at}: ") or body != f"{meta.get('error')}\n"):
            raise Refused(f"inconsistent literal location: {at!r}, {body!r}")
        line, col = map(int, at.split(":"))
        if line not in remaining:
            raise Refused(f"unexpected literal refusal at {at}")
        rows.append([finding["rule"], line, col, finding["declared"], finding["required"]])
        remaining.remove(line)
        lines[line - 1] = b" " * (len(lines[line - 1]) - 1) + b"\n"
    return rows
