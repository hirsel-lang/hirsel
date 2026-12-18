"""Content identity for a hypothetical change trigger. Nothing here authorizes a run."""

from datetime import datetime
from hashlib import sha256
from pathlib import PurePosixPath

from perf_board import nightly, render, wire

SCHEMA = "hirsel.perf-select/1"
KITS = {"arena": "langarena", "awfy": "awfy", "core-std": "core-std", "frames": "frames",
        "cross-place": "cross-place"}
OWNERS = {
    "arena": ("core/langarena/", "bench/awfy/arena.py"),
    "awfy": tuple("bench/awfy/" + name + "/" for name in ("hirsel", "pool-ports", "fixtures", "goose")),
    "core-std": ("bench/core-std/", "bench/structures/"),
    "frames": ("bench/awfy/pair_frames.py", "bench/http/controls.py", "core/tools/client_corpus.py", "core/tools/frame_timing.py",
               "core/programs/runner/", "crates/hirsel-client/src/", "crates/hirsel-sdk/client/"),
    "cross-place": ("bench/cross-place/",),
}
PLATFORM = "//tools/buck2:release"


def digest(tag, value):
    return sha256(wire.canonical([SCHEMA, tag, value])).hexdigest()


def group(row):
    prefix = nightly.family(wire.identifier(row))
    if prefix == "pool":
        return "awfy"
    wire.require(prefix in KITS, f"unknown workload {row}")
    return prefix


def partition(files):
    """Exclusive roots are versioned. New unowned inputs conservatively invalidate every kit."""
    owned = {name: [] for name in (*KITS, "global")}
    seen = set()
    for path, mode, content in files:
        relative = PurePosixPath(path)
        wire.require(relative.parts and not relative.is_absolute() and ".." not in relative.parts and relative.as_posix() == path
                     and path not in seen and mode in ("100644", "100755", "120000"), "invalid source manifest")
        seen.add(path)
        owners = [name for name, roots in OWNERS.items()
                  if any(path.startswith(root) if root.endswith("/") else path == root for root in roots)]
        wire.require(len(owners) <= 1, f"ambiguous dependency {path}")
        owned[owners[0] if owners else "global"].append([path, mode, wire.digest(content, path)])
    wire.require(bool(seen), "empty source manifest")
    return {name: digest("files", sorted(entries)) for name, entries in owned.items()}


def metric_specs(contracts):
    specs = []
    for row, contract in contracts.items():
        for metric, kind in nightly.row_metrics(row).items():
            unit = ("ns" if metric.endswith("_ns") else "ratio" if row.startswith("core-std/") else
                    "seconds" if metric == "wall" else "bytes" if metric == "peak_rss" else "count")
            specs.append([wire.digest(contract, "physical contract"), metric, kind, unit, "lower",
                          "median-difference" if kind == nightly.COUNT else "median-log-ratio", nightly.PAIR_SCHEMA])
    return specs


def inputs(pins, build, staged, contracts, policy, failures, host, external, ladders):
    """Fingerprints stay diagnostic until all provenance and origin checks succeed."""
    wire.object_fields(pins, set(KITS.values()))
    wire.require({group(row) for row in contracts} == set(KITS), "incomplete family inventory")
    for sources in (build, staged):
        wire.object_fields(sources, {*KITS, "global"})
        for value in sources.values():
            wire.digest(value, "source set")
    ownership = digest("ownership", OWNERS)
    shared = digest("shared", [ownership, build["global"], staged["global"], PLATFORM, external])
    inventory = [[KITS[group(row)], row, group(row)] for row in contracts]
    bounds = [nightly.PAIR_COUNT, nightly.QUALIFY_COUNT, nightly.PARTIAL_SUPPORT, nightly.INSTRUCTION_PERCENT,
              nightly.DRIFT_NIGHTS, nightly.LEASE_SECONDS, render.VALID_FOR.total_seconds(), ladders]
    rules = digest("rules", [nightly.PAIR_SCHEMA, inventory, metric_specs(contracts), bounds,
                             staged["global"], policy, failures])
    families, cells = {}, {}
    for family, kit in KITS.items():
        pin = pins[kit]
        part = digest("kit", [kit, wire.digest(pin["tree"], "tree"), wire.digest(pin["manifest"], "manifest"),
                              build[family], staged[family]])
        families[family] = digest("family", [family, part, shared, host, rules])
    for row, contract in contracts.items():
        cells[row] = {name: digest("cell", [families[group(row)], row, contract, name, kind, policy.get(row)])
                      for name, kind in nightly.row_metrics(row).items()}
    return {"ownership": ownership, "shared": shared, "rules": rules, "host": host, "families": families,
            "cells": cells, "inventory": inventory, "build": build, "staged": staged, "external": external}


def age(origin, now):
    measured = datetime.fromisoformat(wire.utc(origin["measured_at"]))
    expires = measured + render.VALID_FOR
    return {"measured_at": origin["measured_at"], "expires_at": expires.isoformat(),
            "age_seconds": (now - measured).total_seconds(), "refresh_due": not measured <= now <= expires}


def select(base, head, bundles, prior, current, origin, now, refusals=()):
    reasons = list(refusals)
    guards, selected, changes = [], set(), {}
    clock, inventory = {}, []
    try:
        wire.digest(base, "BASE", (40,))
        wire.digest(head, "HEAD", (40,))
        wire.require(base != head and set(bundles) == {"base", "head"}, "no comparable plans")
        for value in bundles.values():
            wire.digest(value, "bundle")
        wire.require(origin and origin["head"] == base, "missing measured anchor inputs")
        clock = age(origin, now)
        wire.require(not clock["refresh_due"], "expired or future measurement")
        wire.require(prior and current, "missing anchor input keys")
        for key in ("ownership", "shared", "rules", "host", "inventory"):
            wire.require(prior[key] == current[key], f"{key} changed")
        for side in (prior, current):
            wire.object_fields(side["external"], {"generated", "tools", "libraries"})
            for name, value in side["external"].items():
                wire.digest(value, name)
            for key in ("ownership", "shared", "rules", "host"):
                wire.digest(side[key], key)
            wire.object_fields(side["families"], set(KITS))
            for value in side["families"].values():
                wire.digest(value, "family")
        rows = [entry[1] for entry in prior["inventory"]]
        wire.require(prior["inventory"] == [[KITS[group(row)], row, group(row)] for row in rows],
                     "inconsistent ownership")
        inventory = prior["inventory"]
        wire.require({group(row) for row in rows} == set(KITS) and origin["policy"].keys() <= set(rows)
                     and len(rows) == len(set(rows)), "wrong inventory")
        wire.require(len(set(origin["pairs"])) == len(origin["pairs"]) == nightly.PAIR_COUNT, "incomplete origin pairs")
        for value in [*origin["pairs"], origin["anchor_digest"], origin["history_digest"]]:
            wire.digest(value, "origin evidence")
        wire.require(origin["policy"], "no eligible rows")
        if reasons:
            raise ValueError("unverified inputs")
        for row in rows:
            family = group(row)
            if row not in origin["policy"]:
                selected.add(family)
                changes.setdefault(family, []).append(f"uncovered {row}")
                continue
            controls = origin["policy"][row]["controls"]
            wire.require(len(set(controls)) == len(controls) == nightly.QUALIFY_COUNT, "incomplete controls")
            for value in controls:
                wire.digest(value, "control")
            for metric in nightly.row_metrics(row):
                pair = []
                for side in (prior, current):
                    cell = wire.digest(side["cells"][row][metric], "cell")
                    pair.append(digest("guard", [cell, "verified", "eligible", controls, origin["pairs"],
                                                clock["measured_at"], clock["expires_at"], clock["refresh_due"],
                                                origin["anchor_digest"], origin["history_digest"]]))
                guards.append([row, metric, *pair])
                if pair[0] != pair[1]:
                    selected.add(family)
                    changes[family] = ["input changed"]
    except (AttributeError, IndexError, KeyError, TypeError, ValueError, OverflowError) as error:
        if str(error) != "unverified inputs":
            reasons.append(str(error))
        guards = []
    if reasons or len(selected) == len(KITS):
        selected = set(KITS)
        if not reasons:
            reasons.append("all families selected")
    mask = [name for name in KITS if name in selected]
    details = {name: reasons or changes.get(name, ["historical evidence only"]) for name in KITS}
    rows = [row for _, row, family in inventory if family in selected]
    decision = ["change", base, head, bundles.get("base"), bundles.get("head"), guards, rows, details]
    return {"proposed_mask": mask, "mode": "FULL" if len(mask) == len(KITS) else "SUBSET" if mask else "EMPTY",
            "reasons": details, "guards": guards, "rows": rows, "clock": clock, "selection": digest("selection", decision)}
