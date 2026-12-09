"""Offline producer and decision tests for the nightly performance board."""

from contextlib import nullcontext
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from perf_nightly import C1, E1, HEAD, Night, RATIO, ROW, nightly, perf_pair, produce, sample
from perf_language import catalog
from perf_pair import core_std_bench, pair_frames


class MetricContractTest(unittest.TestCase):
    def test_compute_inventory_reaches_enabled_pmu_and_comparators(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        plans = Path(temporary.name)
        _, cases = perf_pair.inputs(plans, {"commit": HEAD, "kits": produce(plans, HEAD)})
        declared = catalog()
        with (mock.patch.object(perf_pair.receipt, "smt_activity", return_value=nullcontext({})),
              mock.patch.object(perf_pair.awfy_measure.core_measure, "sample", side_effect=self.compute_sample)):
            for index, (row, (_, identity)) in enumerate(cases.items()):
                if row.startswith(("frames/", "cross-place/", "core-std/")):
                    continue
                with self.subTest(row=row):
                    group = "langarena" if row.startswith("arena/") else "awfy"
                    nightly.verify_metric_contract(row, declared[group][row]["metrics"])
                    reading = perf_pair.observe_compute(row, identity | {"marker": "verified\\n"},
                                                        plans / f"raw-{index}", {}, ())
                    self.assertEqual(reading, {"outcome": "ok", "metrics": RATIO})

    @staticmethod
    def compute_sample(argv, location, *, env, cwd, cycles, pmu_times):
        location.mkdir()
        (location / "stdout").write_text("verified\n")
        counters = {"instructions:u": [[100, 100]]}
        sample = {"status": "ok", "seconds": "1", "max_rss_kib": "4", "instructions": 1000}
        if cycles:
            sample["cycles"] = 1000
            counters["cycles:u"] = [[100, 100]]
        return sample | {"pmu_times_ns": counters if pmu_times else {}}

    def test_core_std_observation_meets_the_row_contract_and_fails_a_checksum_split(self):
        # Bug: the producer emits metrics the nightly cannot compare, inverts the ratio, or admits a case
        # whose arms computed different results.
        def timed(kit, case, perf, work):
            sota = [1, 64, 7, 0]
            hirsel = [1, 64, 8 if case["id"] == "crc32" else 7, 0]
            return {"hirsel": {"result": hirsel, "op_ns": 3000}, "sota": {"result": sota, "op_ns": 2000}}
        with (tempfile.TemporaryDirectory() as root, mock.patch.object(core_std_bench, "time_case", side_effect=timed)):
            (Path(root) / "kit").mkdir()
            rows = core_std_bench.observe(Path(root) / "kit", Path(root) / "out")
        self.assertEqual(set(rows), set(core_std_bench.ROWS))
        self.assertEqual(rows["core-std/crc32"]["outcome"], "invalid-oracle")
        reading = rows["core-std/sha256"]
        self.assertEqual(reading, {"outcome": "ok", "metrics": {"wall": 1.5, "hirsel_ns": 3000, "sota_ns": 2000}})
        nightly.verify_metric_contract("core-std/sha256", reading["metrics"])

    def test_collected_instructions_without_a_comparator_are_refused(self):
        row_metrics = nightly.row_metrics(ROW)
        del row_metrics["instructions"]
        with (mock.patch.object(nightly, "row_metrics", return_value=row_metrics),
              self.assertRaisesRegex(ValueError, "awfy/Richards: metrics without comparators.*instructions")):
            nightly.verify_metric_contract(ROW, RATIO)

    def test_declared_instructions_without_a_producer_are_refused(self):
        with self.assertRaisesRegex(ValueError, "awfy/Richards: .*without producer output.*instructions"):
            nightly.verify_metric_contract(ROW, {name: value for name, value in RATIO.items() if name != "instructions"})


class FramesTimingTest(unittest.TestCase):
    @staticmethod
    def trace(hz, *, first_start=0):
        period = 1_000_000_000 // hz
        missed, completion = 0, 0
        lines = []
        for index in range(hz):
            due = index * period
            actual = max(due, completion, first_start)
            completion = actual + 2_000_000
            lines.append(f"frame scheduled_start={due} actual_start={actual} completion={completion}")
            missed += actual >= due + period
        return "\n".join([f"frames hz={hz} frames={hz} calls_settled={hz} pages={hz} missed_arrivals={missed}",
                          *lines])

    def test_late_start_is_a_deadline_overrun_with_unchanged_service_time(self):
        hz = 120
        base = pair_frames.report(self.trace(hz), hz, 1)
        delayed = pair_frames.report(self.trace(hz, first_start=8_000_000), hz, 1)
        self.assertEqual(delayed["max"], {"work_ns": 2_000_000, "arrival_ns": 10_000_000})
        self.assertEqual(delayed["over_budget"], {"over": 1, "missed_arrivals": 0})
        row = "frames/120hz/over_budget"
        night = Night(self, {row: (C1, E1, {"over": 0, "missed_arrivals": 0}, 0)})
        for index in range(nightly.PAIR_COUNT):
            night.window(index, {row: sample(C1, base["over_budget"])}, {row: sample(C1, delayed["over_budget"])})
        self.assertEqual(night.record()["suspects"], {f"{row}/over": 1})

    def test_every_frames_row_has_produced_and_compared_metrics(self):
        with tempfile.TemporaryDirectory() as output:
            results = {hz: ("ok", pair_frames.report(self.trace(hz, first_start=9_000_000), hz, 1))
                       for hz in pair_frames.RATES}
            with mock.patch.object(pair_frames, "session", return_value=results):
                samples = pair_frames.observe(None, Path(output) / "raw", {}, 4, 6, ())
        self.assertEqual(tuple(samples), pair_frames.ROWS)
        self.assertEqual(samples["frames/120hz/over_budget"]["metrics"], {"over": 1, "missed_arrivals": 1})
        for row, value in samples.items():
            with self.subTest(row=row):
                nightly.verify_metric_contract(row, value["metrics"])


if __name__ == "__main__":
    unittest.main()
