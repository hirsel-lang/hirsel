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



def policy_cell(command, binary, *, env):
    perf = Path(command[command.index("-o") + 1])
    perf.write_text("23;;instructions:u\n54;;cycles:u\n100000000;;duration_time\n")
    (perf.parent / "time.txt").write_text("0.01 0.02 1024\n")
    out, err = peer(None)
    out = out.replace("arm=rust-owner", "arm=hirsel")
    for role, count in (("owner", 1024), ("caller", 512)):
        policy = command[command.index(f"--{role}-policy") + 1]
        out = out.replace(f"{role}_policy=parked", f"{role}_policy={policy}")
        if policy == "parked":
            hits, misses = 0, 0
        elif policy == "fixed-poll":
            hits, misses = count // 2, 64 * (count // 2)
        else:
            hits, misses = 0, count + 26
        for tag in (["OWNER_WAIT"] if role == "owner" else ["CALLER_WAIT id=0", "CALLER_WAIT id=1"]):
            err += (f"\n{tag} scans={hits + misses} hits={hits} misses={misses}"
                    f" receives={count - hits}")
    gate = dict(pid=42, start_ns=100, finish_ns=20000100, before_ns=300, after_ns=256300)
    return subprocess.CompletedProcess(command, 0, out, err), gate


class Policies(unittest.TestCase):
    def exercise(self, fault=None):
        def launch(*args, **kwargs):
            result, gate = policy_cell(*args, **kwargs)
            if fault and launch.calls == 1:
                fault(result, gate)
            launch.calls += 1
            return result, gate

        launch.calls = 0
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "measure"
            argv = ["run.py", "measure", "--bins", tmp, "--out", str(out), "--repeats", "2",
                    "--mode", "collision", "--callers", "2", "--ops", "512", "--regime", "policies"]
            if fault:
                argv += ["--only-arms", "hirsel-base-fixed/adapt"]
            with (patch.object(sys, "argv", argv), patch.object(run, "hold", return_value=nullcontext()),
                  patch.object(run, "local_host", return_value=True),
                  patch.object(run, "in_timing_slice", return_value=True),
                  patch.object(run, "gated", side_effect=launch),
                  redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO())):
                status = run.main()
            raw = json.loads((out / "raw.json").read_text())
            summary = out / "summary.json"
            if fault:
                self.assertEqual(status, 1)
                self.assertFalse(summary.exists())
                self.assertEqual([r["oracle_ok"] for r in raw], [True, False])
                self.assertEqual(raw[-1]["repeat"], 2)
                return raw[-1]["failure"]
            self.assertEqual(status, 0)
            self.assertEqual(len(raw), 18)
            labels = [r["arm_label"] for r in raw]
            self.assertEqual(labels[:9], labels[9:][::-1])
            return {r["label"]: r for r in json.loads(summary.read_text())}

    def test_all_role_combinations_and_cpu_denominator(self):
        rows = self.exercise()
        self.assertEqual(len(rows), 9)
        for o, owner in (("parked", 0), ("fixed", 32768), ("adapt", 1050)):
            for c, caller in (("parked", 0), ("fixed", 32768), ("adapt", 1076)):
                row = rows[f"hirsel-base-{o}/{c}"]
                self.assertEqual((row["owner_misses"], row["caller_misses"]), (owner, caller))
                self.assertEqual(row["service_cpu_us_per_win"], 1)
                self.assertEqual(row["process_cpu_us_per_win"], 117.188)
                self.assertEqual(row["service_replies"], 1024)
                self.assertEqual(row["refusal_rate"], 0)

    def test_absent_invalid_and_impossible_counters(self):
        for fault in (lambda r, g: g.clear(), lambda r, g: g.pop("after_ns"),
                      lambda r, g: g.update(before_ns=-1), lambda r, g: g.update(after_ns=True),
                      lambda r, g: g.update(after_ns=300), lambda r, g: g.update(finish_ns=500),
                      lambda r, g: g.update(after_ns=90000000), lambda r, g: g.update(after_ns=60000000),
                      lambda r, g: g.update(finish_ns=110000000)):
            with self.subTest(fault=fault):
                self.assertIn("service", self.exercise(fault))

    def test_missing_swapped_and_inconsistent_wait_accounting(self):
        for old, new, reason in (
            ("OWNER_WAIT", "absent", "wait report"),
            ("CALLER_WAIT id=1", "CALLER_WAIT id=0", "wait report"),
            ("hits=512", "hits=510", "scans"),
            ("receives=512", "receives=513", "receives"),
            ("scans=33280 hits=512 misses=32768", "scans=33279 hits=512 misses=32767", "poll misses"),
            ("scans=538 hits=0 misses=538", "scans=0 hits=0 misses=0", "poll misses"),
            ("scans=538 hits=0 misses=538", "scans=32768 hits=0 misses=32768", "poll misses"),
            ("misses=538", "misses=538 misses=538", "duplicate field"),
        ):
            with self.subTest(old=old, new=new):
                def change(result, gate):
                    result.stderr = result.stderr.replace(old, new)
                self.assertIn(reason, self.exercise(change))

    @unittest.skipUnless(sys.platform == "linux", "Linux process CPU clock")
    def test_live_gate_protocol(self):
        code = ("import os\n"
                "os.write(1, b'READY\\n')\n"
                "assert os.read(0, 1) == b'\\x01'\n"
                "sum(range(10000))\n"
                "os.write(1, b'DONE\\n')\n"
                "assert os.read(0, 1) == b'\\x02'\n"
                "print('finished')\n")
        python = str(Path("/proc/self/exe").resolve(strict=True))
        result, gate = run.gated([python, "-c", code], python)
        result.check_returncode()
        self.assertEqual(result.stdout, "finished\n")
        self.assertGreater(gate["after_ns"], gate["before_ns"])
        for bad in (code.replace("READY", "DONE"), code.replace("DONE", "READY"),
                    code.split("sum(")[0]):
            with self.assertRaisesRegex(ValueError, "service gate"):
                run.gated([python, "-c", bad], python)
        with self.assertRaisesRegex(ValueError, "service executable"):
            run.gated([python, "-c", code], __file__)


if __name__ == "__main__":
    unittest.main()
