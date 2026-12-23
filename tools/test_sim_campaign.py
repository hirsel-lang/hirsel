"""Seed campaign and nightly sweep tests. Run with python3 tools/test_sim_campaign.py."""
import gzip
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name("sim-campaign")
# Answers as `hirsel test --sim --json --laws` does, from behavior.json beside it: "refused" laws
# fail the whole command, and other rows are {law: {seed, "*" or "covered": fields}}.
COMPILER = '''#!/usr/bin/env python3
import json, sys
from pathlib import Path
arguments = sys.argv[1:]
option = lambda name: int(arguments[arguments.index(name) + 1])
laws = [arguments[index + 1] for index, word in enumerate(arguments) if word == "--exact"]
behavior = json.loads(Path(__file__).with_name("behavior.json").read_text())
if any(behavior.get(law) == "refused" for law in laws):
    print(json.dumps({"result": None, "diagnostics": [{"message": "unknown pattern field"}]}))
    sys.exit(1)
tests = []
for law in laws:
    for seed in range(option("--seed-base"), option("--seed-base") + option("--seeds")):
        changes = behavior.get(law, {})
        row = {"definition": law, "seed": seed, "source": "executed", "passed": True, "status": 0,
               "stdout": "", "stderr": "", "timed_out": False, "laws": [],
               **changes.get("*", {}), **changes.get(str(seed), {}),
               **(changes.get("covered", {}) if "--coverage-out" in arguments else {})}
        if row["source"] is not None:
            tests.append(row)
print(json.dumps({"result": {"tests": tests}}))
sys.exit(int(not all(row["passed"] for row in tests)))
'''
RED = {"passed": False, "status": 1, "stderr": "error: ()\n"}


def failure(kind, detail):
    return {"passed": False, "failure": {"kind": kind, "detail": detail}}


NOT_STARTED = failure("not_started", "the run was stopped")


def prepared(root, laws, behavior, seeds=2, **fields):
    """A manifest of `laws` in one command, whose compiler answers with `behavior`."""
    compiler = root / "hirsel"
    compiler.write_text(COMPILER)
    compiler.chmod(0o700)
    (root / "behavior.json").write_text(json.dumps(behavior))
    path = root / "manifest.json"
    path.write_text(json.dumps([
        {"build": "commit", "law": law, "definition": law, "command": [str(compiler), "test"], "group": "group",
         "covered": False, "seeds": seeds, "min_traces": 0, "required_witnesses": [], "defer_probe_gate": False,
         "replay": f"replay --law {law}",
         "seed_zero": {"seed": 0, "status": 0, "stdout": "", "stderr": "", "witnesses": None}, **fields}
        for law in laws]))
    return path


def run(root, *arguments):
    return subprocess.run([SCRIPT, *arguments], cwd=root, capture_output=True, text=True)


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def ledger(directory):
    return [json.loads(line) for batch in sorted(directory.glob("*.jsonl.gz"))
            for line in gzip.open(batch, "rt")]


class SimCampaignTest(unittest.TestCase):
    def test_seed_reports_provider_prefixes_and_only_complete_causal_boundaries(self):
        samples = (" [cut=0 hits=0 completed=1/8 rejected=8]"
                   " [cut=3 hits=1 completed=1/8 rejected=8]"
                   " [cut=7 hits=8 completed=8/8 rejected=0]")
        report = ("prop-causality case=3 tape_len=7\n"
                  "empirical boundaries: last_zero=0 point_of_no_return={cut}\n"
                  "curve (draw_order):" + samples + "\nranked_draws:\ncausal_chain:\n"
                  "  draw=3 provider=0 site=20 slot=1 op=ack outcome=2/4\n"
                  "  draw=5 provider=1 site=10 slot=0 op=deliver outcome=3/4\n"
                  "  draw=2 provider=0 site=0 slot=0 op=tape.choice outcome=0/0\n"
                  "essential_draws=[3]\nminimal_replay=AQMHAQQBCAEMAA==")
        for cut, escaped, expected in ((3, True, None), (7, False, 7)):
            with self.subTest(cut=cut), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                details = report.format(cut=cut)
                if escaped:
                    details = details.replace("\n", r"\n")
                stderr = ('Fail("prop: falsified: sim seed 49; reproduce: prop.replay(cfg, \\"AQMHAQQBCAEMAA==\\"); '
                          'after 4 cases, 2 shrinks: Script(1, [[4, 8], [12]]); law: observed failure")\n' + details)
                manifest = prepared(root, ["red"], {"red": {"49": {**RED, "stderr": stderr}}}, seeds=1)
                ran = run(root, "batch", manifest, "--first-seed", "49", "--results", "batch.jsonl", "--jobs", "1")
                self.assertEqual(ran.returncode, 1, ran.stderr)
                row, = rows(root / "batch.jsonl")
                self.assertEqual(row["script"]["provider_prefixes"], [[4, 8], [12]])
                self.assertEqual(row["script"]["draw_words"], 3)
                self.assertEqual(row["script"]["tail_seed"], 1)
                self.assertEqual(row["script"]["replay_token"], "AQMHAQQBCAEMAA==")
                self.assertEqual(row["replay"], "replay --law red --seed 49")
                causal = row["causality"]
                self.assertEqual((causal["case"], causal["tape_len"]), (3, 7))
                self.assertEqual(causal["empirical_boundaries"],
                                 {"last_zero": None, "point_of_no_return": expected})
                self.assertEqual(causal["curve"], [
                    {"cut": 0, "hits": 0, "completed": 1, "requested": 8, "rejected": 8},
                    {"cut": 3, "hits": 1, "completed": 1, "requested": 8, "rejected": 8},
                    {"cut": 7, "hits": 8, "completed": 8, "requested": 8, "rejected": 0},
                ])
                self.assertEqual(causal["draws"], [
                    {"draw_index": 3, "provider": 0, "site": 20, "slot": 1, "operation": "ack"},
                    {"draw_index": 5, "provider": 1, "site": 10, "slot": 0, "operation": "deliver"},
                ])

    def test_a_seed_without_a_verdict_is_red_and_never_counted(self):
        # Each case's law passes its other seeds, or has none. The law beside it always runs both.
        cases = {
            "refused": ("refused", []),
            "missing": ({"6": {"source": None}}, [5]),
            "cached": ({"*": {"source": "cached"}}, []),
            "stopped": ({"6": NOT_STARTED}, [5]),
            "uncaptured": ({"6": failure("sim_capture", "the capture is too large")}, [5]),
        }
        for name, (behavior, ran_seeds) in cases.items():
            with self.subTest(name), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                ran = run(root, "batch", prepared(root, ["broken", "sound"], {"broken": behavior}),
                          "--first-seed", "5", "--results", "batch.jsonl")
                self.assertEqual(ran.returncode, 1, ran.stderr)
                results = rows(root / "batch.jsonl")
                self.assertEqual([(row["law"], row["seed"]) for row in results if "seed" in row],
                                 [("broken", seed) for seed in ran_seeds] + [("sound", 5), ("sound", 6)])
                self.assertEqual([row["law"] for row in results if row.get("kind") == "no_verdict"], ["broken"])

    def test_a_failure_too_large_to_capture_is_the_seeds_own(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            detail = "the capture is too large; the test itself failed: Fail: floor 5"
            manifest = prepared(root, ["law"], {"law": {"6": failure("sim_capture", detail)}})
            ran = run(root, "batch", manifest, "--first-seed", "5", "--results", "batch.jsonl")
            self.assertEqual(ran.returncode, 1, ran.stderr)
            self.assertEqual([(row["seed"], bool(row["status"]), row.get("kind"), "Fail: floor 5" in row["stderr"])
                              for row in rows(root / "batch.jsonl")], [(5, False, None, False), (6, True, None, True)])

    def test_a_law_that_loses_its_verdict_to_coverage_runs_again_without_it(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            manifest = prepared(root, ["lost", "sound"],
                                {"lost": {"covered": failure("unobserved", "no observations"), "6": RED}}, covered=True)
            ran = run(root, "batch", manifest, "--first-seed", "5", "--results", "batch.jsonl")
            self.assertEqual(ran.returncode, 1, ran.stderr)
            self.assertCountEqual([(row["law"], row["seed"], row["status"], row.get("kind"))
                                   for row in rows(root / "batch.jsonl")],
                                  [("lost", 5, 0, None), ("lost", 6, 1, None), ("sound", 5, 0, None),
                                   ("sound", 6, 0, None)])

    def test_a_batch_needs_its_witnesses_and_distinct_traces(self):
        observed = [{"callee": "sometimes", "site": "a", "witnessed": {"reached": 1}, "numbers": []}]
        for trace, label, kinds in (("trace {}\n", "reached", []),
                                    ("trace same\n", "reached", ["trace_diversity_red"]),
                                    ("trace {}\n", "unreached", ["reach_red"])):
            with self.subTest(trace=trace, label=label), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                manifest = prepared(root, ["law"], {"law": {
                    str(seed): {"stdout": trace.format(seed), "laws": observed} for seed in (1, 2)}},
                    min_traces=2, required_witnesses=[label])
                ran = run(root, "batch", manifest, "--first-seed", "1", "--results", "batch.jsonl")
                self.assertEqual(ran.returncode, int(bool(kinds)), ran.stderr)
                self.assertEqual([row["kind"] for row in rows(root / "batch.jsonl") if "kind" in row], kinds)

    def test_sweep_goes_red_on_a_seeded_fault_and_green_on_clean_laws(self):
        # The oracle under the hosted nightly: the same sweep over the same laws,
        # once clean and once with a fault seeded at one seed of one law.
        for fault, expected in ((None, 0), (11, 1)):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                night = root / "night"
                night.mkdir()
                manifest = prepared(root, ["clean", "faulty"], {"faulty": {str(fault): RED}}, seeds=3)
                ran = run(root, "sweep", manifest, "--nightly", night, "--prefix", "nightly-test-s2",
                          "--minutes", "30", "--first-seed", "7", "--stop-seed", "13", "--jobs", "2")
                self.assertEqual(ran.returncode, expected, ran.stdout + ran.stderr)
                self.assertIn("stop: batch 3 would pass seed 13", ran.stdout)
                self.assertEqual(sorted(path.name for path in night.glob("*.jsonl.gz")),
                                 ["nightly-test-s2-001.jsonl.gz", "nightly-test-s2-002.jsonl.gz"])
                results = ledger(night)
                self.assertCountEqual([(row["law"], row["seed"]) for row in results],
                                      [(law, seed) for law in ("clean", "faulty") for seed in range(7, 13)])
                self.assertEqual([(row["law"], row["seed"]) for row in results if row["status"]],
                                 [] if fault is None else [("faulty", fault)])

    def test_a_sweep_whose_only_law_fails_at_seed_zero_ran_nothing(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            night = root / "night"
            night.mkdir()
            manifest = prepared(root, ["deterministic"], {}, seed_zero={
                "seed": 0, "status": 3, "stdout": "", "stderr": "", "witnesses": None})
            ran = run(root, "sweep", manifest, "--nightly", night, "--prefix", "p", "--minutes", "1",
                      "--first-seed", "1", "--stop-seed", "100")
            self.assertEqual(ran.returncode, 2, ran.stdout + ran.stderr)
            row, = ledger(night)
            self.assertEqual((row["kind"], row["seed"], row["status"]), ("deterministic_red", 0, 3))

    def test_reds_first_replays_only_its_inventorys_seeds(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            manifest = prepared(root, ["mine", "theirs"], {law: {"4": RED} for law in ("mine", "theirs")})
            previous, tonight = root / "nights/previous", root / "nights/tonight"
            previous.mkdir(parents=True)
            tonight.mkdir()
            (previous / "failure-groups.jsonl").write_text("".join(
                json.dumps({"group": [law, kind, "exit 1"], "seed": seed}) + "\n"
                for law, kind, seed in (("mine", "seed_red", 4), ("mine", "seed_red", 5), ("theirs", "seed_red", 4),
                                        ("mine", "replay_red", 6))))
            (tonight / "inventory").write_text("mine\n")
            ran = run(root, "reds-first", manifest, tonight, "--inventory", tonight / "inventory")
            self.assertEqual(ran.returncode, 1, ran.stderr)
            self.assertEqual([(row["law"], row["seed"], row["still_red"])
                              for row in rows(tonight / "reds-first.jsonl")],
                             [("mine", 4, True), ("mine", 5, False)])


if __name__ == "__main__":
    unittest.main()
