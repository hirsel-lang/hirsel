"""Drive measure through the process boundary with deterministic reply schedules."""
from contextlib import nullcontext, redirect_stdout, redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import run


def peer(fault):
    # Both callers traverse the same 256 collision keys twice, 31 slots apart.
    starts = [0, {"late": 6000, "thin": 4900, "early_wins": 540}.get(fault, 1)]
    seen = set()
    service = [0, 0]
    replies = [[], []]
    events = []
    for c, start in enumerate(starts):
        for i in range(512):
            end = start + 10 * (i + 1)
            if fault == "straggler" and c == 1 and i >= 384:
                end = 5120 + (i - 383) * 2
            events.append((end, c, i))
    for end, c, i in sorted(events):
        key = (31 * c + i) % 256
        won = key not in seen
        if fault != "bypass" or i < 256:
            service[int(won)] += 1
        seen.add(key)
        replies[c].append((end, won))
    left = max(starts)
    right = min(c[-1][0] for c in replies)
    finish = max(c[-1][0] for c in replies)
    reports = []
    common = wins = 0
    for i, events in enumerate(replies):
        inside = [won for t, won in events if left <= t <= right]
        common += len(inside)
        wins += sum(inside)
        reports.append(f"CALLER id={i} start={starts[i]} finish={events[-1][0]} replies=512 "
                       f"wins={sum(w for _, w in events)} common_replies={len(inside)} common_wins={sum(inside)}")
    x, s = run.pool_checksum(run.make_collision_keys(256))
    line = (
        "RESULT arm=rust-owner path=owner mode=collision callers=2 ops=512 warmup=500 seed=42 "
        "max_keys=1048576 refuse_at=0 rotations=0 shards=1 owners=1 dedicated=0 "
        "owner_policy=parked caller_policy=parked total_ops=1024 first_wins=256 repeats=768 "
        f"refused=0 errors=0 win_xor={x} win_sum={s} min_start_ns=0 max_start_ns={left} "
        f"min_end_ns={right} max_end_ns={finish} span_ns={finish} overlap_ok={int(left < right)} "
        f"overlap_ns={max(0, right - left)} service_requests={sum(service)} service_replies={sum(service)} "
        f"service_wins={service[1]} service_repeats={service[0]} service_refused=0 "
        f"common_replies={common} common_wins={wins}"
    )
    for kind in ("first", "repeat"):
        line += "".join(f" {kind}_{p}_ns=10" for p in ("p50", "p95", "p99", "p999", "max"))
    if fault == "duplicate":
        line += "\n" + line
    if fault == "field":
        line += " errors=0"
    if fault == "missing":
        line = line.replace(" service_wins=256", "")
    if fault == "identity":
        line = line.replace("arm=rust-owner", "arm=rust-atomic")
    if fault == "bad_time":
        line = line.replace("min_start_ns=0", "min_start_ns=-1")
    if fault == "caller":
        reports[1] = reports[0]
    if fault == "drop":
        line = line.replace("service_replies=1024", "service_replies=1023")
    return line, "\n".join(reports)


class Score(unittest.TestCase):
    def exercise(self, fault):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "measure"
            argv = ["run.py", "measure", "--bins", tmp, "--out", str(out), "--repeats", "3",
                    "--mode", "collision", "--callers", "2", "--ops", "512", "--only-arms", "rust-owner"]
            cells = iter([None, fault, None])

            def launch(cmd, **kwargs):
                perf = Path(cmd[cmd.index("-o") + 1])
                perf.write_text("23;;instructions:u\n54;;cycles:u\n80;;duration_time\n")
                (perf.parent / "time.txt").write_text("0.01 0.02 1024\n")
                return subprocess.CompletedProcess(cmd, 0, *peer(next(cells)))

            with (patch.object(sys, "argv", argv), patch.object(run, "hold", return_value=nullcontext()),
                  patch.object(run, "local_host", return_value=True),
                  patch.object(run, "in_timing_slice", return_value=True),
                  patch.object(subprocess, "run", side_effect=launch),
                  redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO())):
                status = run.main()
            raw = json.loads((out / "raw.json").read_text())
            summary = out / "summary.json"
            if fault is None:
                self.assertEqual(status, 0)
                self.assertEqual(json.loads(summary.read_text())[0]["repeats_n"], 3)
                self.assertEqual(raw[0]["common_replies"], 1023)
                self.assertEqual(raw[0]["common_wins"], 256)
                return
            self.assertEqual(status, 1)
            self.assertFalse(summary.exists())
            self.assertEqual([r["repeat"] for r in raw], [1, 2])
            self.assertFalse(raw[-1]["oracle_ok"])
            self.assertTrue((out / "rust-owner-c2-r2" / "stdout").is_file())
            return raw[-1]["failure"]

    def test_complete_repeats(self):
        self.exercise(None)

    def test_delayed_caller_and_winners_outside_intersection(self):
        for fault, reason in (("late", "interval"), ("thin", "interval"),
                              ("early_wins", "first wins"), ("straggler", "replies")):
            with self.subTest(fault=fault):
                self.assertIn(f"insufficient common {reason}", self.exercise(fault))

    def test_correct_answers_without_service(self):
        self.assertIn("service_requests", self.exercise("bypass"))
        self.assertIn("service_replies", self.exercise("drop"))

    def test_malformed_and_mislabelled_reports(self):
        for fault, reason in (("duplicate", "one RESULT"), ("field", "duplicate field"),
                              ("missing", "missing fields"), ("identity", "arm="),
                              ("bad_time", "unsigned"), ("caller", "duplicate caller")):
            with self.subTest(fault=fault):
                self.assertIn(reason, self.exercise(fault))


if __name__ == "__main__":
    unittest.main()
