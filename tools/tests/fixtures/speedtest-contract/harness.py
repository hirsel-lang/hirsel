"""Interpreter for cases.json, the shared SpeedTest result-contract suite.

This directory is identical in hirsel-benchmarks (tools/fixtures/speedtest-contract) and in
Hirsel (tools/tests/fixtures/speedtest-contract). Each consumer's tests call
check_cases(test, check) with its own check(doc) -> Verdict, so both read one set of
expectations through one interpreter.
"""
import copy
import json
import math
from pathlib import Path
import statistics

SUITE = Path(__file__).resolve().parent


def locate(doc, path):
    """The container and key a cases.json path names; an object step selects a list item."""
    node = doc
    for step in path[:-1]:
        node = next(x for x in node if all(x.get(k) == v for k, v in step.items())) \
            if isinstance(step, dict) else node[step]
    last = path[-1]
    if isinstance(last, dict):
        return node, next(i for i, x in enumerate(node) if all(x.get(k) == v
                                                                 for k, v in last.items()))
    return node, last


UNORDERED = ("subjects", "tasks", "samples")  # lists whose order carries no meaning


def reverse_order(value, key=None):
    if isinstance(value, list):
        items = [reverse_order(x) for x in value]
        return items[::-1] if key in UNORDERED else items
    if isinstance(value, dict):
        return {k: reverse_order(value[k], k) for k in reversed(list(value))}
    return value


def mutate(doc, mutations):
    doc = copy.deepcopy(doc)
    for m in mutations:
        if "set" in m:
            node, key = locate(doc, m["set"][0])
            node[key] = m["set"][1]
        elif "swap" in m:
            (a, ka), (b, kb) = (locate(doc, p) for p in m["swap"])
            a[ka], b[kb] = b[kb], a[ka]
        elif m.get("reverse_order"):
            doc = reverse_order(doc)
        else:
            raise ValueError(f"unknown mutation {m}")
    return doc


def canonical(verdict):
    out = verdict.as_json()
    out["rows"] = sorted(out["rows"], key=lambda r: (r["case"], r["subject"]))
    out["refusals"] = sorted(out["refusals"], key=json.dumps)
    return out


def check_cases(test, check):
    """Run every case of cases.json through check(doc) -> Verdict and assert its expectations."""
    cases = json.loads((SUITE / "cases.json").read_text())["cases"]
    fixtures = {}
    verdicts = {}
    for case in cases:
        with test.subTest(case["name"]):
            name = case["fixture"]
            if name not in fixtures:
                fixtures[name] = json.loads((SUITE / name).read_text())
            doc = mutate(fixtures[name], case["mutations"])
            verdict = verdicts[case["name"]] = check(doc)
            expect = case["expect"]
            if "same_as" in expect:
                test.assertEqual(canonical(verdict), canonical(verdicts[expect["same_as"]]))
                continue
            out = verdict.as_json()
            test.assertIs(out["green"], expect["green"])
            if "refusal" in expect:
                test.assertTrue(any(expect["refusal"] in r["reason"] for r in out["refusals"]),
                                [r["reason"] for r in out["refusals"]])
            for group, count in expect["rows"].items():
                test.assertEqual(sum(r["group"] == group for r in out["rows"]), count, group)
            view = out["summary"]["fastest_peer"]
            test.assertEqual(view["status"], expect["status"])
            for sid, want in expect["backends"].items():
                backend = view["backends"][sid]
                test.assertEqual(backend["claims"], want["claims"], sid)
                if want["score"] is None:
                    test.assertIsNone(backend["score"], sid)
                else:
                    test.assertTrue(math.isclose(backend["score"], want["score"], rel_tol=1e-9),
                                    (sid, backend["score"]))
                if "reason" in want:
                    reasons = backend["score_refusals"] + [
                        r for t in backend["tasks"].values() for r in t["reasons"]]
                    test.assertTrue(any(want["reason"] in r for r in reasons), reasons)
                for tid, task_want in want.get("tasks", {}).items():
                    entry = backend["tasks"][tid]
                    where = f"{sid} {tid}"
                    test.assertEqual(entry["claim"], task_want.get("claim", True), where)
                    if "peer" in task_want:
                        test.assertEqual(entry["peer"], task_want["peer"], where)
                    for key, field in (("ratio", "ratio"), ("ratio_vs_rust", "ratio_vs_rust")):
                        if key in task_want:
                            test.assertTrue(math.isclose(entry[field], task_want[key],
                                                         rel_tol=1e-9), (where, entry[field]))
                    if "ci95" in task_want:
                        test.assertEqual(len(entry["ci95"]), 2)
                        for got, want_bound in zip(entry["ci95"], task_want["ci95"]):
                            test.assertTrue(math.isclose(got, want_bound, rel_tol=1e-9),
                                            (where, entry["ci95"]))
                    if "class" in task_want:
                        test.assertEqual(entry["classification"], task_want["class"], where)
                    if "rank" in task_want:
                        test.assertEqual(entry["median_rank"], task_want["rank"], where)
                    if "reason" in task_want:
                        test.assertTrue(any(task_want["reason"] in r for r in entry["reasons"]),
                                        (where, entry["reasons"]))
            if expect.get("fastest_from_raw_samples"):
                # The shown peer is the external entry with the lowest median of its own raw
                # samples, recomputed here from the file.
                for task in doc["tasks"]:
                    if task["group"] != "benchmarks_game":
                        continue
                    medians = {sid: statistics.median(s["ms"] for s in row["samples"])
                               for sid, row in task["results"].items()
                               if not sid.startswith("hirsel-")}
                    for sid in ("hirsel-llvm", "hirsel-cranelift"):
                        entry = view["backends"][sid]["tasks"][task["id"]]
                        test.assertEqual(entry["peer"], min(medians, key=medians.get))
                        h = statistics.median(s["ms"] for s in task["results"][sid]["samples"])
                        test.assertTrue(math.isclose(entry["ratio"], h / min(medians.values()),
                                                     rel_tol=1e-9))
