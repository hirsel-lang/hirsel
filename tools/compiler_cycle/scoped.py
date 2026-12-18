"""Private compiler-cycle package requests and independent demand witnesses."""

from __future__ import annotations

from dataclasses import dataclass, replace
import json
import re

from tools.lib.hashutil import sha256_bytes

from .errors import Refused


@dataclass(frozen=True)
class Revision:
    label: str
    packages: dict[str, str]
    bindings: dict[str, dict[str, str]]
    units: dict[str, str]
    root: str = "app.entry.main"
    lost: str = "-"

    def request(self):
        args = ["--scope", self.root, self.lost]
        for package, root in self.packages.items():
            args.extend(("--package", package, root))
        for package, aliases in self.bindings.items():
            for alias, target in aliases.items():
                args.extend(("--bind", package, alias, target))
        payload = bytearray()
        for unit, text in self.units.items():
            data = text.encode()
            args.extend(("--unit", *unit.split("."), str(len(data))))
            payload.extend(data)
        return bytes(payload), tuple(args)

    def edit(self, label, unit, before, after):
        if self.units[unit].count(before) != 1:
            raise Refused(f"{label}: expected exactly one occurrence of {before!r}")
        return replace(self, label=label, units={**self.units, unit: self.units[unit].replace(before, after)})


def revisions(case: str, fixture: bytes):
    a = Revision("cold", **json.loads(fixture))
    yield a
    yield replace(a, label="repeat")
    if case == "e3":
        yield replace(a, label="root", root="app.entry.spare")
        yield replace(a, label="root_back")
        yield a.edit("body", "app.entry", "via.relay() + via.relay()", "lib.value() + lib.value()")
        yield replace(a, label="body_back")
        signature = a.edit("signature", "left.leaf", "value() -> i64 { 7 }", "value(n: i64) -> i64 { n }")
        yield signature.edit("signature", "bridge.api", "lib.value()", "lib.value(8)")
        yield replace(a, label="signature_back")
        yield replace(a, label="retarget", bindings={**a.bindings, "bridge": {"lib": "right"}})
        yield replace(a, label="missing_alias", bindings={**a.bindings, "bridge": {}})
        yield replace(a, label="alias_back")
        yield replace(a, label="lost", lost="left.leaf.value")
        yield replace(a, label="recover")
        yield replace(a, label="unreachable_loss", lost="right.leaf.value")
        yield replace(a, label="restore")
    elif case == "e5":
        b = a.edit("header", "values.number", "-> i32", "-> u32")
        yield b
        yield replace(a, label="restore")
        for rev in (replace(a, label="start"), b, replace(a, label="restore")):
            yield replace(rev, label="fixed_" + rev.label, root="other.fixed.five")
    else:
        raise Refused(f"unknown scoped case {case}")


# Both pinned programs use direct qualified calls. Resolve each call in its
# caller's package and visit arguments before their enclosing call. Never read a
# compiler edge, member, or previous closure to construct this one.
FUNCTION = re.compile(r"^(?:pub )?fn (\w+)(\[T: integer\])?\([^)]*\) -> (\w+) \{", re.M)
CALL = re.compile(r"(\w+)\.(\w+)\(")
FIXED = {"i32": "F11", "u32": "F8", "u8": "F6"}


@dataclass(frozen=True)
class Walk:
    names: dict[int, str]
    edges: dict[int, list[int]]
    pending: list[int]
    missing: int | None = None
    refusal: str | None = None


def cold_walk(rev: Revision) -> Walk:
    functions = {}
    for unit, text in rev.units.items():
        headers = list(FUNCTION.finditer(text))
        if not headers or headers[0].start() != 0:
            raise Refused(f"unrecognized fixture unit {unit}")
        for i, match in enumerate(headers):
            name = f"{unit}.{match[1]}"
            end = headers[i + 1].start() if i + 1 < len(headers) else len(text)
            functions[name] = (match, text[match.end():end])
    ids = {name: i for i, name in enumerate(functions)}
    edges = {}
    for name, (decl, body) in functions.items():
        if decl[2]:
            continue  # Template slots are not executable declarations.
        package, module, _ = name.split(".")
        calls = []
        stack = []
        for token in re.finditer(r"\w+\.\w+\(|\)", body):
            if token[0] != ")":
                stack.append(token)
                continue
            if not stack:
                raise Refused(f"unsupported fixture call in {name}")
            call = stack.pop()
            alias, callee = CALL.fullmatch(call[0]).groups()
            if alias == "int":  # integer conversions are intrinsic
                continue
            owner = rev.bindings.get(package, {}).get(alias)
            if owner is None:
                unit = f"{package}.{module}"
                at = decl.end() + call.start() + len(alias) + 1
                prefix = rev.units[unit][:at]
                line = prefix.count("\n") + 1
                col = len(prefix.rsplit("\n", 1)[-1]) + 1
                return Walk({}, {}, [], refusal=f"{unit}:{line}:{col}: unknown function")
            target = f"{owner}.{rev.packages[owner]}.{callee}"
            if functions[target][0][2]:
                # id's argument is either a suffixed literal or the preceding
                # nested call. Derive the concrete instance from that source.
                arg = body[call.end():token.start()]
                literal = re.fullmatch(r"\d+(u8)", arg)
                ty = literal[1] if literal else functions[calls[-1]][0][3]
                target += f"[{FIXED[ty]}]"
                ids.setdefault(target, len(ids))
                edges[ids[target]] = []
            calls.append(target)
        if stack:
            raise Refused(f"unterminated fixture call in {name}")
        edges[ids[name]] = [ids[callee] for callee in calls]

    names = {i: name for name, i in ids.items() if i in edges}
    pending = [ids[rev.root]]
    for i in pending:
        if names[i] == rev.lost:
            return Walk(names, edges, pending, missing=i)
        for target in edges[i]:
            if target not in pending:
                pending.append(target)
    return Walk(names, edges, pending)


def require(ok: bool, rev: Revision, message: str):
    if not ok:
        raise Refused(f"{rev.label}: {message}")


def verify_refusal(rev, walk, reply, retained):
    meta = reply["meta"]
    if walk.refusal:
        status, message = 65, walk.refusal
    else:
        status, message = 70, "demanded body unavailable"
        require(meta.get("missing") == walk.missing and meta.get("pending") == walk.pending,
                rev, "wrong withheld body or demand queue")
    require(reply["status"] == status and reply["body"] == message + "\n"
            and meta.get("error") == message and "reach" not in meta and meta.get("retained") == retained,
            rev, f"expected retained-state refusal {status} {message!r}")


def verify_reach(rev: Revision, walk: Walk, meta: dict, image: bytes) -> dict:
    reach = meta["reach"]
    decls, members = reach["declarations"], reach["members"]
    require(reach["root"] == walk.pending[0] and [m["id"] for m in members] == walk.pending,
            rev, "wrong root or demand closure")
    names = {d["id"]: d["name"] for d in decls}
    require(len(decls) == len(walk.names) and names == walk.names,
            rev, "wrong checked declarations")
    checked = []
    units = list(rev.units)
    for d, cause in zip(decls, meta["causes"], strict=True):
        name = d["name"]
        unit = name.rsplit(".", 1)[0]
        package, path = unit.split(".")
        require(d["unit"] == units.index(unit) and reach["units"][d["unit"]] == {
            "package": package, "path": [path], "root": rev.packages[package],
        }, rev, f"wrong owner for {name}")
        require(d["available"] is (name != rev.lost) and d["specialized"] is ("[" in name)
                and cause["name"] == name and d["checked"] is cause["checked"]
                and d["checked"] is (cause["cause"] != "unchanged"), rev, f"wrong disposition for {name}")
        if d["checked"]:
            checked.append(name)
    require((meta["checked"], meta["reused"]) == (len(checked), len(decls) - len(checked)),
            rev, "inconsistent checker inventory")

    # The static fixtures have no data segment. Independently hash the linked
    # bytes after the ELF64 header and three program headers (native.elf).
    linked = image[64 + 3 * 56:]
    digest = sha256_bytes(linked)
    require(linked and "".join(f"{word:08x}" for word in reach["link"]) == digest,
            rev, "linked image differs from emitted bytes")
    compiled, replayed = [], []
    end = members[0]["start"]
    require(end > 0 and end % 64 == 0, rev, "invalid entry extent")
    for row in members:
        i = row["id"]
        name = names[i]
        unit, fn = name.rsplit(".", 1)
        require(row["edges"] == walk.edges[i], rev, f"wrong ordered edges of {name}")
        require(row["definition"] == {"unit": unit, "name": name if "[" in name else fn},
                rev, f"wrong member identity for {name}")
        require(row["start"] == end and row["cells"] > 0, rev, f"wrong member placement for {name}")
        end += 64 * row["cells"]
        require(type(row["reused"]) is bool and type(row["replayed"]) is bool
                and (not row["replayed"] or row["reused"]), rev, "invalid demand disposition")
        if not row["reused"]:
            compiled.append(name)
        if row["replayed"]:
            replayed.append(name)
    require(end == len(linked) and meta["compile"] == {
        "compiled": len(compiled), "reused": len(members) - len(compiled), "generated": 1,
    }, rev, "inconsistent member inventory")
    layout = meta["layout"]
    require(layout["rewritten"] + layout["kept"] == len(members) + 1, rev, "inconsistent link inventory")
    return {
        "closure": [names[m["id"]] for m in members], "checked": checked,
        "compiled": compiled, "replayed": replayed, "link_sha256": digest,
        "layout": layout, "relink": meta["relink"],
    }


def verify_link(rev, row, members, previous):
    # Fixed target, plan and plain entry. A change to member count or
    # ordered origins is exactly the full-link condition for these fixtures.
    origins = [m["id"] for m in members]
    if previous is None:
        reason = "initial"
    elif len(previous) != len(origins):
        reason = "member_count_changed"
    elif previous != origins:
        reason = "member_origin_changed"
    else:
        reason = "same_member_origins"
    expected = "repaired" if origins == previous else "full"
    require(row["relink"] == expected, rev, f"{reason} requires {expected} layout")
    if expected == "full":
        require(row["layout"]["kept"] == 0, rev, "full link reported kept windows")
    row["link_evidence"] = reason
    return origins


def driver_result(rows: dict) -> dict:
    cold = rows["cold"]
    for label, row in rows.items():
        if "refusal" in row:
            continue
        answer = {"root": 7, "signature": 16}.get(label, 14)
        if row["rc"] != answer:
            raise Refused(f"{label}: expected {answer}, got {row['rc']}")
        if label not in ("root", "body", "signature") and row["program_sha256"] != cold["program_sha256"]:
            raise Refused(f"{label}: did not reproduce the original ELF")
        if label in ("body", "body_back") and row["checked"] != ["app.entry.main"]:
            raise Refused(f"{label}: expected exactly one changed body")
        if label in ("signature", "signature_back") and set(row["checked"]) != {
            "left.leaf.value", "bridge.api.relay",
        }:
            raise Refused(f"{label}: incorrect signature invalidation")
        if label in ("retarget", "alias_back") and row["checked"] != ["bridge.api.relay"]:
            raise Refused(f"{label}: incorrect binding invalidation")
        if label in ("repeat", "recover"):
            if row["checked"] or row["compiled"] or row["replayed"] != rows["repeat"]["replayed"]:
                raise Refused(f"{label}: failed to preserve the same checked and compiled members")
            if row["relink"] != "repaired" or row["layout"]["rewritten"] != 0:
                raise Refused(f"{label}: unexpected rewrite")
        elif row["replayed"]:
            raise Refused(f"{label}: replay across a changed resolution, body, root or availability")
    if rows["retarget"]["closure"] == cold["closure"]:
        raise Refused("same bytes masked a stale callee")
    return {"repeat_replayed": rows["repeat"]["replayed"], "revisions": rows}


def partition(names, changed):
    affected = sorted(names & changed)
    unrelated = sorted(names - changed)
    return {"affected": affected, "unrelated": unrelated, "counts": [len(affected), len(unrelated)]}


def ripple_result(rows: dict) -> dict:
    cold, repeat = rows["cold"], rows["repeat"]
    if repeat["replayed"] != cold["closure"] or repeat["program_sha256"] != cold["program_sha256"]:
        raise Refused("unchanged ripple program did not replay")
    for label in ("header", "restore"):
        changed = rows[label]
        fixed = rows["fixed_" + label]
        instance = "common.identity.id[F8]" if label == "header" else "common.identity.id[F11]"
        if set(changed["checked"]) != {"values.number.get", "bridge.api.relay", instance}:
            raise Refused(f"{label}: wrong set of checked bodies or specializations")
        if set(changed["compiled"]) != {"values.number.get", instance}:
            raise Refused(f"{label}: wrong set of compiled members")
        if changed["relink"] != "repaired" or changed["layout"] != {"rewritten": 1, "kept": 6}:
            raise Refused(f"{label}: expected one changed link window")
        if (changed["link_sha256"] == cold["link_sha256"]) != (label == "restore"):
            raise Refused(f"{label}: incorrect affected link identity")
        if (fixed["checked"] != changed["checked"] or fixed["compiled"]
                or fixed["relink"] != "repaired" or fixed["layout"] != {"rewritten": 0, "kept": 3}
                or fixed["link_sha256"] != rows["fixed_start"]["link_sha256"]):
            raise Refused(f"{label}: unrelated link changed or rebuilt")
    header = rows["header"]
    all_names = set(header["closure"])
    affected = set(header["checked"])
    units = {name.rsplit(".", 1)[0] for name in all_names}
    affected_units = {name.rsplit(".", 1)[0] for name in affected}
    # Each link is an actual, separately requested root in this same session.
    links = {rows[k]["closure"][0] for k in ("cold", "fixed_start")}
    changed_links = {rows[k]["closure"][0] for k in ("header", "fixed_header") if rows[k]["layout"]["rewritten"]}
    return {
        "answers": [r["rc"] for r in rows.values()],
        "bodies": partition({name for name in all_names if "[" not in name}, affected),
        "specializations": partition({name for name in all_names if "[" in name}, affected),
        "units": partition(units, affected_units),
        "members": partition(all_names, set(header["compiled"])),
        "links": partition(links, changed_links),
        "revisions": rows,
    }


def exercise(case: str, fixture: bytes, session, launch) -> dict:
    rows = {}
    retained = None
    origins = None
    for rev in revisions(case, fixture):
        walk = cold_walk(rev)
        reply = session.request("native", *rev.request())
        try:
            if walk.refusal or walk.missing is not None:
                verify_refusal(rev, walk, reply, retained)
                rows[rev.label] = {"refusal": reply["body"], "pending": walk.pending}
                continue
            if reply["status"] != 0:
                raise Refused(f"{rev.label}: native compilation refused: {reply['body']!r}")
            row = verify_reach(rev, walk, reply["meta"], reply["body"])
            origins = verify_link(rev, row, reply["meta"]["reach"]["members"], origins)
            retained = reply["meta"]["retained"]
            result = launch(rev.label, reply["body"], session.requests[-1]["body_sha256"])
            require(not result["stdout"] and not result["stderr"], rev, "unexpected program output")
            rows[rev.label] = {**row, **result}
        except (KeyError, TypeError, IndexError, ValueError) as exc:
            raise Refused(f"{rev.label}: invalid native observation: {exc}") from exc
    return driver_result(rows) if case == "e3" else ripple_result(rows)


def verify_edit(case: str, base: dict, edited: dict):
    checked = edited["build"]["checked_bodies"]
    if len(checked) != edited["build"]["work"]["checked"]:
        raise Refused("inconsistent compiler body inventory")
    before = base["observed"]["revisions"]
    after = edited["observed"]["revisions"]
    if case == "e3":
        if checked != ["native.reachable_member"]:
            raise Refused(f"expected only the discovery gate to be rechecked, got {checked}")
        for label, row in before.items():
            other = after[label]
            if {**row, "replayed": []} != {**other, "replayed": []}:
                raise Refused(f"{label}: rediscovery changed the program, closure or member reuse")
    else:
        if not any(n.startswith("source.syntax.") for n in checked) or "lower.binary_inst" not in checked:
            raise Refused(f"public operator change did not invalidate its consumers: {checked}")
        for label, row in before.items():
            unchanged = row["program_sha256"] == after[label]["program_sha256"]
            if unchanged != label.startswith("fixed_"):
                raise Refused(f"{label}: wrong ripple from public operator change")
