"""Offline producer and decision tests for the nightly performance board."""

from contextlib import nullcontext, redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

from perf_nightly import C1, E1, HEAD, Night, RATIO, ROW, nightly, perf_pair, produce, sample, suspected
from perf_language import catalog
from perf_pair import pair_frames


class MetricContractTest(unittest.TestCase):
    def test_compute_inventory_reaches_enabled_pmu_and_comparators(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        plans = Path(temporary.name)
        _, cases, _ = perf_pair.inputs(plans, {"commit": HEAD, "kits": produce(plans, HEAD)})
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
        self.assertEqual(suspected(night.record()), {f"{row}/over": 1})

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
