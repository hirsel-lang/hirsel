#!/usr/bin/env python3
"""The external suites on PERF.md (vx-lang SpeedTest, reylosql/kyber) report only checked results.

Each case perturbs one fact of a complete fixture. The expected verdict follows from the suite's
refusal rules: a refused, absent or unchecked result never renders as measured, and a refusal
withholds only what failed.
"""

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from perf_board import kyber, speedtest  # noqa: E402

HIRSEL = ("hirsel-llvm", "hirsel-cranelift")
PEERS = ("rust", "vx")
# Median wall time per subject: Hirsel LLVM 100 ms against Rust 125 ms and Vx 80 ms.
BASE_MS = {"hirsel-llvm": 100.0, "hirsel-cranelift": 150.0, "rust": 125.0, "vx": 80.0}
SHARED = ["shared-box", "workstation"]
# upstream suites/benchmarksgame/mandelbrot/200_out
MANDELBROT_200 = "97610473750700638fc63d13cfa49d339b67c18e7f26b3f9c9acb61e746472d5"


def speedtest_doc():
    subjects = []
    for sid in (*HIRSEL, *PEERS):
        subject = {"id": sid, "available": True, "version": f"{sid} 1", "commit": "1" * 40,
                   "binary_sha256": "2" * 64, "flags": ["-O3"], "missing_reason": None, "hostname": "timed-box"}
        if sid in HIRSEL:
            subject["release"] = {"tag": "v1.0.0", "source_commit": "1" * 40}
        subjects.append(subject)
    tasks = {}
    for group, specs in speedtest.TASKS.items():
        for tid, (args, stdin, mode, expected) in specs.items():
            task = {"id": tid, "group": group, "input_spec": {"args": args, "stdin": stdin},
                    "input_sha256": speedtest.INPUTS[stdin] if stdin else None, "validation_mode": mode,
                    speedtest.EXPECTED_FIELD[mode]: expected, "tolerance": None, "known_exception": None,
                    "results": {}}
            if mode == "pbm":
                # upstream expected.json (mandelbrot exact=false, made by the C gcc-6 program) and
                # the sha256 of upstream mandelbrot/200_out.
                task.update(reference="c", pbm_header="P4\n16000 16000\n", output_bytes=32000015,
                            small_check={"args": ["200"], "stdin": None, "expected_sha256": MANDELBROT_200},
                            rounding_caveat="correct programs can differ from C where rounding decides.")
            for sid in (*HIRSEL, *PEERS):
                ms = BASE_MS[sid]
                task["results"][sid] = {
                    "status": "pass", "output_verified": True, speedtest.OUTPUT_FIELD[mode]: expected,
                    "samples": [], "median_ms": ms, "min_ms": ms - 1, "max_ms": ms + 1, "iqr_ms": None,
                    "max_rss_kb": 2048, "binary_bytes": 100000, "binary_sha256": "3" * 64,
                    "ratio_vs_rust": None, "ratio_vs_vx": None, "refusal_reason": None}
                if mode == "pbm":
                    task["results"][sid].update(small_output_sha256=MANDELBROT_200, pbm_header="P4\n16000 16000\n",
                                                output_bytes=32000015, bytes_different_from_c=0)
            tasks[(group, tid)] = task
    # Processes per round: one per Benchmarks Game program; benchLANG runs a Hirsel package per
    # workload but one Rust and one Vx binary for all seven workloads.
    slots = [[(("benchmarks_game", tid), sid)] for tid in speedtest.TASKS["benchmarks_game"]
             for sid in (*HIRSEL, *PEERS)]
    slots += [[(("benchlang", tid), sid)] for sid in HIRSEL for tid in speedtest.TASKS["benchlang"]]
    slots += [[(("benchlang", tid), sid) for tid in speedtest.TASKS["benchlang"]] for sid in PEERS]
    seq = 0
    for round_ in (1, 2, 3):
        for slot in (slots if round_ % 2 else slots[::-1]):
            seq += 1
            for key, sid in slot:
                result = tasks[key]["results"][sid]
                fields = ("output_sha256", "bytes_different_from_c", "checksum")
                result["samples"].append({"round": round_, "seq": seq, "ms": result["median_ms"] + (0, 1, -1)[round_ - 1],
                                          **{field: result[field] for field in fields if field in result}})
    return {"schema": "hirsel-speedtest/results/1",
            "upstream": {"repo": "https://github.com/vx-lang/SpeedTest",
                         "commit": "4daebb56d36606e16f4969b088f144f420bd98e6"},
            "profile": "full", "harness": {"repo": "https://example.invalid/benchmarks", "commit": "4" * 40,
                                           "dirty": False},
            "host": {"hostname": "timed-box", "cpu_model": "Fixture CPU", "cpus": 32, "memory_bytes": 2**37,
                     "kernel": "6.8.0", "arch": "x86_64", "isolated": True, "kiln_executor_drained": True,
                     "load1_before": 0.2, "pinned_cpus": {"benchmarks_game": [8, 9, 10, 11], "benchlang": [12]}},
            "subjects": subjects, "rounds": {"warmup": 1, "measured": 3, "order": "alternating", "seed": 7},
            "tasks": list(tasks.values()), "qualified": True, "refusals": [], "measured_at": "2026-12-16T12:00:00Z"}


def task(doc, group, tid):
    return next(t for t in doc["tasks"] if (t["group"], t["id"]) == (group, tid))


def subject(doc, sid):
    return next(s for s in doc["subjects"] if s["id"] == sid)


class Board:
    def __init__(self, case):
        self.state = Path(case.enterContext(tempfile.TemporaryDirectory()))
        self.write("deployment.json", {"shared_hosts": SHARED})

    def write(self, relative, data):
        path = self.state / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data if isinstance(data, bytes) else json.dumps(data).encode())


def between(page, start, end=None):
    return page[page.index(start):page.index(end) if end else len(page)]


SCORES = "LLVM / Rust 0.80x · LLVM / Vx 1.25x · Cranelift / Rust 1.20x · Cranelift / Vx 1.88x"


class SpeedTestPage(unittest.TestCase):
    def page(self, doc):
        board = Board(self)
        if doc is not None:
            board.write("speedtest/results.json", doc)
        return speedtest.section(board.state)

    def assert_refused(self, doc, reason):
        verdict = speedtest.check(doc, frozenset(SHARED))
        self.assertFalse(verdict.green)
        self.assertTrue(any(reason in refusal[2] for refusal in verdict.refusals), verdict.refusals)
        page = self.page(doc)
        self.assertNotIn("SpeedTest · measured", page)
        return page

    def test_a_complete_full_run_reports_both_groups_with_suite_scores(self):
        doc = speedtest_doc()
        self.assertTrue(speedtest.check(doc, frozenset(SHARED)).green)
        page = self.page(doc)
        self.assertIn("SpeedTest · measured 2026-12-16T12:00:00Z", page)
        self.assertIn("4daebb56d36606e16f4969b088f144f420bd98e6", page)
        self.assertIn("Host · timed-box · Fixture CPU · 32 CPUs · 128.0 GiB", page)
        primary = between(page, "### Primary: Benchmarks Game (10 tasks)", "### Fastest external program")
        separate = between(page, "### Separate: benchLANG (7 tasks)")
        # 100 / 125 against Rust, 100 / 80 against Vx, 150 / 125 and 150 / 80 for Cranelift.
        ratios = "| 100.0 ms | 150.0 ms | 125.0 ms | 80.0 ms | 0.80x | 1.25x | 1.20x | 1.88x |"
        self.assertIn(f"| `mandelbrot` † {ratios}", primary)
        self.assertIn(f"| `mandelbrot` {ratios}", separate)
        self.assertEqual(primary.count("| `"), 10)
        self.assertEqual(separate.count("| `"), 7)
        for block in (primary, separate):
            self.assertIn(f"over all {len(speedtest.TASKS['benchmarks_game']) if block is primary else 7} tasks", block)
            self.assertIn(SCORES, block)
        self.assertIn("Bytes that differ from the C (gcc) output: Hirsel LLVM 0, Hirsel Cranelift 0, Rust 0, Vx 0.",
                      primary)

    def test_absent_results_are_reported_unmeasured(self):
        page = self.page(None)
        self.assertIn("SpeedTest · absent", page)
        self.assertNotIn(" ms |", page)
        rows = [line for line in page.splitlines() if line.startswith("| `")]
        self.assertEqual(len(rows), 17)
        self.assertTrue(all(set(line.split(" | ")[1:]) == {"unmeasured", "unmeasured |"} for line in rows), rows)

    def test_unreadable_results_are_refused(self):
        board = Board(self)
        board.write("speedtest/results.json", b"{")
        self.assertIn("SpeedTest · refused, not reported", speedtest.section(board.state))

    def test_an_incomplete_series_keeps_its_verified_tasks_and_withholds_the_suite_score(self):
        doc = speedtest_doc()
        doc["tasks"].remove(task(doc, "benchlang", "dispatch"))
        separate = between(self.assert_refused(doc, "benchlang/dispatch missing"), "### Separate")
        self.assertIn("| `dispatch` | withheld | withheld | withheld | withheld | n/a | n/a | n/a | n/a |", separate)
        self.assertIn("| `fib` | 100.0 ms |", separate)
        self.assertIn("LLVM / Rust withheld (6 of 7 tasks)", separate)
        self.assertNotIn("0.80x ·", separate)
        doc = speedtest_doc()
        task(doc, "benchmarks_game", "nbody")["results"]["hirsel-llvm"]["samples"] = []
        primary = between(self.assert_refused(doc, "needs exactly 3 measured samples"), "### Primary", "### Separate")
        self.assertIn("| `nbody` | withheld | 150.0 ms |", primary)
        self.assertIn("LLVM / Rust withheld (9 of 10 tasks) · LLVM / Vx withheld (9 of 10 tasks) · Cranelift / Rust 1.20x",
                      primary)

    def test_an_oracle_profile_is_never_reported(self):
        doc = speedtest_doc()
        doc["profile"] = "oracle"
        page = self.assert_refused(doc, "only 'full' is reported")
        self.assertIn("SpeedTest · refused, not reported", page)
        self.assertNotIn(" ms |", page)

    def test_a_shared_unisolated_or_mixed_host_is_refused(self):
        for field, value, reason in (("isolated", False, "host.isolated must be true"),
                                     ("kiln_executor_drained", False, "kiln_executor_drained must be true"),
                                     ("load1_before", 1.5, "must be below 1"),
                                     ("pinned_cpus", {"benchmarks_game": [8, 8, 9, 10], "benchlang": [12]},
                                      "must list 4 distinct online CPUs"),
                                     ("pinned_cpus", {"benchmarks_game": [8, 9, 10, 11], "benchlang": [32]},
                                      "must list 1 distinct online CPUs"),
                                     ("hostname", "shared-box", "never times this suite")):
            with self.subTest(field=field, value=value):
                doc = speedtest_doc()
                doc["host"][field] = value
                self.assertNotIn(" ms |", self.assert_refused(doc, reason))
        doc = speedtest_doc()
        subject(doc, "rust")["hostname"] = "other-box"
        self.assertNotIn(" ms |", self.assert_refused(doc, "compared subjects never mix hosts"))
        self.assertIn("never times this suite", speedtest.check(speedtest_doc(), None).refusals[0][2])
        board = Board(self)
        board.write("deployment.json", {"placements": {}})
        board.write("speedtest/results.json", speedtest_doc())
        self.assertIn("SpeedTest · refused, not reported", speedtest.section(board.state))

    def test_unchecked_output_is_withheld_for_that_subject_and_task(self):
        doc = speedtest_doc()
        task(doc, "benchmarks_game", "spectralnorm")["results"]["hirsel-llvm"]["output_verified"] = False
        page = self.assert_refused(doc, "benchmarks_game/spectralnorm hirsel-llvm: output not verified")
        self.assertIn("| `spectralnorm` | withheld | 150.0 ms | 125.0 ms | 80.0 ms | n/a | n/a | 1.20x | 1.88x |",
                      between(page, "### Primary", "### Separate"))
        doc = speedtest_doc()
        task(doc, "benchmarks_game", "nbody")["results"]["vx"]["samples"][1]["output_sha256"] = "0" * 64
        page = self.assert_refused(doc, "round 2 output does not match the pinned oracle")
        self.assertIn("| `nbody` | 100.0 ms | 150.0 ms | 125.0 ms | withheld | 0.80x | n/a | 1.20x | n/a |", page)
        doc = speedtest_doc()
        nbody = task(doc, "benchmarks_game", "nbody")
        nbody["validation_mode"], nbody["tolerance"] = "bytes_differ", 64
        page = self.assert_refused(doc, "benchmarks_game/nbody: validation must be sha256")
        self.assertIn("| `nbody` | withheld | withheld | withheld | withheld |", page)

    def test_mandelbrot_needs_the_exact_small_check_and_an_audited_full_output(self):
        def mandelbrot(doc, sid="hirsel-llvm"):
            return task(doc, "benchmarks_game", "mandelbrot")["results"][sid]

        doc = speedtest_doc()
        result = mandelbrot(doc)
        result.update(output_sha256="a" * 64, bytes_different_from_c=12)
        for sample in result["samples"]:
            sample.update(output_sha256="a" * 64, bytes_different_from_c=12)
        self.assertTrue(speedtest.check(doc, frozenset(SHARED)).green)
        page = self.page(doc)
        self.assertIn("C (gcc) output: Hirsel LLVM 12, Hirsel Cranelift 0", page)
        self.assertIn("At n=16000: correct programs can differ from C where rounding decides.", page)
        for change, reason in (({"small_output_sha256": "0" * 64}, "n=200 output does not match upstream 200_out"),
                               ({"output_bytes": 32000014}, "n=16000 output is not a P4 PBM of 32000015 bytes"),
                               ({"bytes_different_from_c": None}, "n=16000 output lacks output_sha256 or bytes_different_from_c"),
                               ({"bytes_different_from_c": 3}, "bytes_different_from_c 3 contradicts output_sha256"),
                               ({"output_sha256": "a" * 64, "bytes_different_from_c": 40000},
                                "40000 bytes differ from C, above the 32000-byte rounding bound")):
            with self.subTest(change=change):
                doc = speedtest_doc()
                mandelbrot(doc).update(change)
                page = self.assert_refused(doc, f"benchmarks_game/mandelbrot hirsel-llvm: {reason}")
                self.assertIn("| `mandelbrot` † | withheld | 150.0 ms |", page)
        doc = speedtest_doc()
        del task(doc, "benchmarks_game", "mandelbrot")["rounding_caveat"]
        self.assert_refused(doc, "benchmarks_game/mandelbrot: needs upstream's exact n=200 check")
        doc = speedtest_doc()
        mandelbrot(doc)["samples"][2]["bytes_different_from_c"] = 40
        self.assert_refused(doc, "round 3 gave another n=16000 output")

    def test_a_mismatched_peer_is_refused(self):
        doc = speedtest_doc()
        doc["upstream"]["commit"] = "0" * 40
        self.assert_refused(doc, "upstream must be exactly")
        doc = speedtest_doc()
        doc["rounds"]["order"] = "fixed"
        self.assert_refused(doc, "rounds.order must be 'alternating'")
        doc = speedtest_doc()
        samples = [task(doc, "benchmarks_game", tid)["results"]["hirsel-llvm"]["samples"][1]
                   for tid in ("binarytrees", "fasta")]
        samples[0]["seq"], samples[1]["seq"] = samples[1]["seq"], samples[0]["seq"]
        page = self.assert_refused(doc, "round 2 does not alternate")
        self.assertNotIn(" ms |", between(page, "### Primary", "### Separate"))
        self.assertIn("| `fib` | 100.0 ms |", between(page, "### Separate"))
        doc = speedtest_doc()
        task(doc, "benchlang", "fib")["results"]["hirsel-llvm"]["ratio_vs_vx"] = 0.5
        self.assert_refused(doc, "ratio_vs_vx 0.5 differs from the medians")

    def test_a_failed_rust_baseline_withholds_its_task_only(self):
        doc = speedtest_doc()
        rust = task(doc, "benchlang", "text")["results"]["rust"]
        rust["status"], rust["refusal_reason"] = "failed", "crashed"
        separate = between(self.assert_refused(doc, "benchlang/text rust: status 'failed'"), "### Separate")
        self.assertIn("| `text` | withheld | withheld | withheld | withheld | n/a |", separate)
        self.assertIn("| `fib` | 100.0 ms | 150.0 ms | 125.0 ms | 80.0 ms | 0.80x |", separate)
        self.assertIn("LLVM / Rust withheld (6 of 7 tasks)", separate)
        doc = speedtest_doc()
        subject(doc, "rust").update(available=False, missing_reason="no toolchain")
        page = self.assert_refused(doc, "rust unavailable: no toolchain")
        self.assertNotIn(" ms |", page)

    def test_a_missing_vx_keeps_the_rust_comparison_and_ranks_nothing_against_vx(self):
        doc = speedtest_doc()
        subject(doc, "vx").update(available=False, missing_reason="vxc does not build on this host")
        verdict = speedtest.check(doc, frozenset(SHARED))
        self.assertTrue(verdict.rows and all(row["ratio_vs_vx"] is None and row.get("ratio_vs_rust", 1) is not None
                                             for row in verdict.rows if row["subject"].startswith("hirsel-")))
        page = self.assert_refused(doc, "vx unavailable: vxc does not build on this host")
        self.assertIn("SpeedTest · partly refused", page)
        self.assertIn("Vx unavailable (vxc does not build on this host)", page)
        self.assertIn("| `nbody` | 100.0 ms | 150.0 ms | 125.0 ms | unavailable | 0.80x | n/a | 1.20x | n/a |", page)
        self.assertIn("LLVM / Rust 0.80x · LLVM / Vx withheld (Vx not verified on every task)", page)
        task(doc, "benchmarks_game", "nbody")["results"]["hirsel-llvm"]["ratio_vs_vx"] = 1.25
        self.assert_refused(doc, "ratio_vs_vx 1.25 declared without verified vx output")
        doc = speedtest_doc()
        doc["subjects"].remove(subject(doc, "vx"))
        self.assertIn("Vx missing", self.assert_refused(doc, "vx missing from subjects"))
        doc = speedtest_doc()
        subject(doc, "vx").update(available=False, missing_reason=None)
        self.assert_refused(doc, "vx is unavailable without a missing_reason")

    def test_an_unavailable_hirsel_backend_withholds_only_its_rows(self):
        doc = speedtest_doc()
        subject(doc, "hirsel-cranelift").update(available=False, missing_reason="no Cranelift build")
        page = self.assert_refused(doc, "hirsel-cranelift unavailable")
        self.assertIn("SpeedTest · partly refused", page)
        self.assertIn("| `nbody` | 100.0 ms | unavailable | 125.0 ms | 80.0 ms | 0.80x | 1.25x | n/a | n/a |", page)
        self.assertIn("LLVM / Rust 0.80x · LLVM / Vx 1.25x · Cranelift / Rust withheld (0 of 10 tasks)", page)


SUITE = Path(__file__).resolve().parent / "fixtures/speedtest-contract"
_harness_spec = importlib.util.spec_from_file_location("speedtest_contract_harness", SUITE / "harness.py")
harness = importlib.util.module_from_spec(_harness_spec)
_harness_spec.loader.exec_module(harness)


class SpeedTestContractSuite(unittest.TestCase):
    """The fixture suite shared with hirsel-benchmarks, through this board's validator."""

    def test_cases_through_the_board_validator(self):
        harness.check_cases(self, lambda doc: speedtest.check(doc, frozenset(SHARED)))

    def test_the_page_scores_only_a_complete_competition(self):
        pages = {}
        for name in ("valid-8peer.json", "historical-2peer.json"):
            board = Board(self)
            board.write("speedtest/results.json", (SUITE / name).read_bytes())
            pages[name] = between(speedtest.section(board.state), "### Fastest external program")
        valid, historical = pages["valid-8peer.json"], pages["historical-2peer.json"]
        # DESIGN in hirsel-benchmarks tools/speedtest_contract_fixtures.py: LLVM's ten H/P ratios
        # multiply to 1, Cranelift's are all 1.1.
        self.assertIn("### Fastest external program per task (complete)", valid)
        self.assertIn("Fastest-peer score (geometric mean of H/P over all 10 tasks) · 1.000x",
                      between(valid, "#### Hirsel LLVM"))
        self.assertIn("Fastest-peer score (geometric mean of H/P over all 10 tasks) · 1.100x",
                      between(valid, "#### Hirsel Cranelift", "#### Hirsel LLVM"))
        self.assertIn("### Fastest external program per task (partial)", historical)
        self.assertNotIn("Fastest-peer score (geometric", historical)
        self.assertNotIn("| loss |", historical)
        self.assertNotIn("| win |", historical)


CLIENT = {"hostname": "client-vm", "cpu_model": "Fixture CPU", "cpus": 4, "memory_bytes": 2**34, "kernel": "Linux 7"}


def latency(p50):
    return {"p50": p50, "p95": p50 * 2, "p99": p50 * 3, "max": p50 * 4}


def scheduled(rate):
    # 1,000 offered, 990 delivered: 99.0%.
    return {"offered": 1000, "writes_sent": 1000, "delivered": 990, "delivered_pct": 99.0, "updates_per_sec": rate * 0.99,
            "skipped_backpressure": 0, "skipped_late": 0, "from_send_ms": latency(1.5), "median_gap_ms": 1000 / rate,
            "reply_to_board_ms": latency(0.2), "hz60_intervals_hit_pct": 100.0, "hz60_updates_per_sec": 60.0}


def kyber_doc(board, tier="self_hosted_paired"):
    """A complete results file (the locked kyber suite example) whose raw archives are on disk."""
    archives = []
    for name in ("leaderboard", "rooms", "multiwriter", "saturation", "wire_bandwidth", "unwatched_overhead",
                 "contention"):
        payload = f"{name} rounds\n".encode()
        board.write(f"kyber/raw/{name}.jsonl.gz", payload)
        archives.append({"workload": name, "path": f"raw/{name}.jsonl.gz", "sha256": hashlib.sha256(payload).hexdigest(),
                         "bytes": len(payload)})
    arm = {"spurious_notifications": 0, "isolated_p50_ms": 0.9, "isolated_p95_ms": 1.5,
           "sustained_writes_per_sec": 1000.0, "sustained_p50_ms": 0.8}
    commits = {c: {"writes_per_sec": 1500.0, "commit_p50_ms": 0.65, "commit_p95_ms": 1.1, "deliveries": 0}
               for c in ("1", "8", "32", "64")}
    server = {**CLIENT, "hostname": "db-vm"} if tier == "self_hosted_paired" else {**CLIENT, "hostname": "hosted.example"}
    return {
        "schema": "hirsel-kyber/results/1", "suite": "kyber", "upstream_repo": "https://github.com/reylosql/kyber",
        "upstream_commit": "57afb854e19bf804e16a1bd00e59c75474cf68cb", "evidence_tier": tier,
        "public_reportable": True, "output_verified": True, "validation_passed": True, "refusal_reason": None,
        "measured_at": "2026-12-16T12:00:00.000Z",
        "harness": {"repo": "https://example.invalid/benchmarks", "commit": "4" * 40, "dirty": False},
        "subject": {"name": "hirsel", "version": "0.6.0", "hirsel_commit": "7" * 40, "hirsel_bin_sha256": "f" * 64,
                    "release": {"tag": "v0.6.0", "source_commit": "7" * 40}, "sdk_runtime": "hirsel-ts-sdk",
                    "node_version": "v25.2.1"},
        "environment": {
            "topology": "two-vm-dedicated-db", "client_host": dict(CLIENT), "server_host": server,
            "clock": {"source": "performance.now", "shared_monotonic": True, "separate_writer_reader_clients": True},
            "durability": {"storage_backend": "store.Directory", "ack_contract": "durable before reply",
                           "fsync_equivalent": "on", "synchronous_commit_equivalent": "on"},
            "network": {"transport": "ws", "tls": tier == "hosted",
                        "tcp_rtt_ms": {"samples": 50, "min": 0.67, "p50": 0.79, "p95": 0.98}},
            "backpressure": {"max_pending_default": 64, "max_pending_saturation": 256, "drop_policy": "coalesce"}},
        "workloads": {
            "leaderboard": {"rounds": 5, "players": 1000,
                            "isolated": {"writes": 500, "delivered": 500, "repeated_snapshots": 0,
                                         "from_send_ms": latency(1.8), "write_reply_ms": latency(1.4),
                                         "reply_to_board_ms": latency(0.35)},
                            "scheduled": {rate: scheduled(int(rate)) for rate in kyber.RATES},
                            "delivery_ceilings": {"gte_99_pct_rate": "960/s", "gte_95_pct_rate": "1,920/s",
                                                  "gte_50_pct_rate": "> 1,920/s"}},
            "rooms": {"rounds": 5, "rooms": 1000, "messages_per_room": 30, "affected_rooms_per_rename": 3,
                      "reader_sessions": 1, "writes": 500, "extra_snapshots": 0, "unaffected_room_spurious_updates": 0,
                      "from_send_ms": latency(2.1), "write_reply_ms": latency(1.4),
                      "reply_to_last_room_ms": latency(0.65)},
            "multiwriter": {"rounds": 3, "writers": 8, "reordered_snapshots_verified": 12,
                            "scheduled": {rate: scheduled(int(rate)) for rate in kyber.WRITER_RATES}},
            "saturation": {"rounds": 3, "max_pending": 256, "writers_1": {"3840": scheduled(3840)},
                           "writers_8": {"3840": scheduled(3840)}},
            "wire_bandwidth": {"rounds": 3, "players": 5000, "cells": {
                cell: {"writes": 75, "tcp_bytes_per_change": 220.4, "ws_payload_bytes_per_change": 208.0, "repeats": 0,
                       "from_send_p50_ms": 1.9} for cell in kyber.BANDWIDTH_CELLS}},
            "unwatched_overhead": {"rounds": 3, "arms": {"hirsel-idle": {**arm, "active_queries": 0},
                                                         "hirsel-1000": {**arm, "active_queries": 1000},
                                                         "pg_plain_replica": None, "pg_plain_logical": None},
                                   "postgres_only_scope_note": "plain-replica and plain-logical are PostgreSQL controls."},
            "contention": {"rounds": 3, "concurrencies": [1, 8, 32, 64], "arms": {
                "hirsel-plain": {c: {**cell, "active_queries": 0} for c, cell in commits.items()},
                "hirsel-1000": {c: {**cell, "active_queries": 1000} for c, cell in commits.items()},
                "pg_notify_trigger": None}, "postgres_only_scope_note": "Hirsel has no LISTEN/NOTIFY lock."}},
        "raw_archives": archives,
        "verification": {"verifier": "kyber/harness/verify.mjs", "cells_checked": 42,
                         "invariants_checked": sorted(kyber.INVARIANTS), "verified_at": "2026-12-16T12:00:05.000Z"}}


# Signed deltas: reply_to_board_ms and reply_to_last_room_ms time a reader's observation against
# the writer's reply, and an observer can see a verified result first, so these quantiles may be
# negative. They must still be finite and ordered (p50 <= p95 <= p99); elapsed durations stay >= 0.
# (name, path into workloads, distribution, reported). "nan", "inf" and "-inf" stand for the floats.
# hirsel-benchmarks tools/test_kyber.py holds the same table; SharedValidator below runs it against
# both validators when HIRSEL_BENCHMARKS names that checkout. Keep the two in step.
BOARD = ("leaderboard", "isolated", "reply_to_board_ms")
LAST_ROOM = ("rooms", "reply_to_last_room_ms")
SIGNED_DELTA_CASES = (
    ("negative board median and p95", BOARD, {"p50": -0.4, "p95": -0.1, "p99": 0.2}, True),
    ("board wholly negative without p99", BOARD, {"p50": -0.9, "p95": -0.5}, True),
    ("last room negative with tied quantiles", LAST_ROOM, {"p50": -0.3, "p95": -0.3, "p99": 0.1}, True),
    ("last room wholly negative", LAST_ROOM, {"p50": -2.0, "p95": -1.0, "p99": -0.5}, True),
    ("board p95 below p50", BOARD, {"p50": -0.1, "p95": -0.4, "p99": 0.2}, False),
    ("positive board p95 below p50", BOARD, {"p50": 0.5, "p95": 0.3}, False),
    ("board p99 below p95", BOARD, {"p50": -0.4, "p95": -0.1, "p99": -0.2}, False),
    ("last room p99 below p95", LAST_ROOM, {"p50": -0.3, "p95": 0.1, "p99": 0.0}, False),
    ("board NaN median", BOARD, {"p50": "nan", "p95": 0.1}, False),
    ("last room infinite p99", LAST_ROOM, {"p50": -0.3, "p95": 0.1, "p99": "inf"}, False),
    ("last room minus-infinite p50", LAST_ROOM, {"p50": "-inf", "p95": 0.1, "p99": 0.2}, False),
    ("last room without p99", LAST_ROOM, {"p50": -0.3, "p95": 0.1}, False),
    ("negative elapsed write reply", ("leaderboard", "isolated", "write_reply_ms"),
     {"p50": -0.1, "p95": 0.5}, False),
    ("negative elapsed room from_send", ("rooms", "from_send_ms"),
     {"p50": -1.0, "p95": 2.0, "p99": 3.0}, False),
    ("negative elapsed scheduled from_send", ("multiwriter", "scheduled", "480", "from_send_ms"),
     {"p50": -0.5}, False),
)


def apply_case(doc, path, dist):
    """Set one distribution in a results document; returns the workload it belongs to."""
    parent = doc["workloads"]
    for key in path[:-1]:
        parent = parent[key]
    parent[path[-1]] = {k: float(x) if isinstance(x, str) else x for k, x in dist.items()}
    return path[0]


class KyberPage(unittest.TestCase):
    def setUp(self):
        self.board = Board(self)

    def page(self, doc, tier="self_hosted_paired"):
        self.board.write(f"kyber/{tier}.json", doc)
        return kyber.section(self.board.state)

    def tier_text(self, page, tier):
        start = page.index(f"### {kyber.TITLES[tier]}")
        ends = [i for i in (page.find("\n### ", start + 4), page.find("\n\nLocal functional", start)) if i >= 0]
        return page[start:min(ends)]

    def assert_refused(self, doc, reason, tier="self_hosted_paired"):
        text = self.tier_text(self.page(doc, tier), tier)
        self.assertNotIn(f"Kyber {tier} · measured", text)
        self.assertIn(reason, text)
        return text

    def test_a_complete_paired_run_reports_every_workload_beside_an_absent_hosted_tier(self):
        page = self.page(kyber_doc(self.board))
        paired = self.tier_text(page, "self_hosted_paired")
        self.assertIn("Kyber self_hosted_paired · measured 2026-12-16T12:00:00.000Z", paired)
        self.assertIn("client client-vm (Fixture CPU, 4 CPUs) · server db-vm", paired)
        for family, name in (("delivery", "leaderboard"), ("join", "rooms"), ("contention", "multiwriter"),
                             ("saturation", "saturation"), ("bandwidth", "wire_bandwidth"),
                             ("overhead", "unwatched_overhead"), ("contention", "contention")):
            self.assertIn(f"#### {family}: `{name}`\n\n", paired)
        self.assertNotIn("Refused", paired)
        self.assertIn("| 960/s | 99.0% | 950.4 | 1.50 ms |", paired)
        self.assertIn("| `pg_notify_trigger` | PostgreSQL only |", paired)
        self.assertIn("Kyber hosted · absent", self.tier_text(page, "hosted"))
        self.assertIn("never reported as a public timed score", page)

    def test_a_complete_hosted_run_stays_in_its_own_tier(self):
        page = self.page(kyber_doc(self.board, "hosted"), "hosted")
        self.assertIn("Kyber hosted · measured", self.tier_text(page, "hosted"))
        self.assertIn("ws over TLS", self.tier_text(page, "hosted"))
        self.assertIn("Kyber self_hosted_paired · absent", self.tier_text(page, "self_hosted_paired"))

    def test_absent_results_are_reported_unmeasured(self):
        page = kyber.section(self.board.state)
        self.assertIn("Kyber hosted · absent", page)
        self.assertIn("Kyber self_hosted_paired · absent", page)
        self.assertNotIn(" ms", page)

    def test_an_incomplete_workload_is_refused_alone(self):
        doc = kyber_doc(self.board)
        del doc["workloads"]["saturation"]
        text = self.assert_refused(doc, "#### saturation: `saturation`\n\nRefused, not reported:\n"
                                        "- self_hosted_paired/saturation: missing")
        self.assertIn("Kyber self_hosted_paired · partly refused", text)
        self.assertIn("| 960/s | 99.0% |", text)
        for path, value, reason in ((("leaderboard", "scheduled", "1920"), None, "leaderboard: scheduled needs rates"),
                                    (("rooms", "rounds"), 3, "rooms: needs at least 5 rotated rounds"),
                                    (("rooms", "unaffected_room_spurious_updates"), 2, "updates to unaffected rooms"),
                                    (("wire_bandwidth", "cells", "rename:1000", "repeats"), 1, "zero repeats")):
            with self.subTest(path=path):
                doc = kyber_doc(self.board)
                parent = doc["workloads"]
                for key in path[:-1]:
                    parent = parent[key]
                if value is None:
                    del parent[path[-1]]
                else:
                    parent[path[-1]] = value
                self.assert_refused(doc, reason)
        doc = kyber_doc(self.board)
        del doc["environment"]["clock"]
        self.assert_refused(doc, "Kyber self_hosted_paired · refused, not reported")

    def test_signed_deltas_report_only_finite_ordered_quantiles_and_elapsed_times_stay_nonnegative(self):
        for name, path, dist, reported in SIGNED_DELTA_CASES:
            with self.subTest(name):
                doc = kyber_doc(self.board)
                workload = apply_case(doc, path, dist)
                text = self.tier_text(self.page(doc), "self_hosted_paired")
                if reported:
                    self.assertIn("Kyber self_hosted_paired · measured", text)
                    self.assertNotIn("Refused", text)
                else:
                    self.assertIn("Kyber self_hosted_paired · partly refused", text)
                    self.assertIn(f": `{workload}`\n\nRefused, not reported:", text)
                    self.assertEqual(text.count("Refused, not reported:"), 1)

    def test_negative_deltas_render_signed(self):
        doc = kyber_doc(self.board)
        apply_case(doc, BOARD, {"p50": -0.4, "p95": -0.1})
        apply_case(doc, LAST_ROOM, {"p50": -1234.5, "p95": -0.001, "p99": 0.0})
        text = self.tier_text(self.page(doc), "self_hosted_paired")
        self.assertIn("reply to board p50 -0.40 ms · ", text)
        self.assertIn("| 1.40 ms | -1,234.50 ms | 0 | 0 |", text)
        doc = kyber_doc(self.board)
        apply_case(doc, LAST_ROOM, {"p50": -0.001, "p95": 0.1, "p99": 0.2})  # rounds to zero, unsigned
        self.assertIn("| 1.40 ms | 0.00 ms | 0 | 0 |", self.tier_text(self.page(doc), "self_hosted_paired"))

    def test_unchecked_raw_or_offline_validation_is_refused(self):
        for field, value in (("output_verified", False), ("validation_passed", False),
                             ("refusal_reason", "drop counter missing")):
            with self.subTest(field=field):
                doc = kyber_doc(self.board)
                doc[field] = value
                text = self.assert_refused(doc, "the runner did not mark output_verified and validation_passed")
                self.assertNotIn(" ms", text)
        doc = kyber_doc(self.board)
        self.board.write("kyber/raw/contention.jsonl.gz", b"edited after validation\n")
        self.assert_refused(doc, "is missing or differs from its digest")
        doc = kyber_doc(self.board)
        self.board.write("escape.jsonl.gz", b"leaderboard rounds\n")
        doc["raw_archives"][0]["path"] = "../escape.jsonl.gz"
        self.assert_refused(doc, "is missing or differs from its digest")
        doc = kyber_doc(self.board)
        doc["raw_archives"] = [entry for entry in doc["raw_archives"] if entry["workload"] != "rooms"]
        self.assert_refused(doc, "self_hosted_paired/rooms: no checked raw archive")
        doc = kyber_doc(self.board)
        doc["verification"]["invariants_checked"].remove("zero_extra_snapshots")
        self.assert_refused(doc, "every invariant")

    def test_a_local_functional_run_is_never_a_public_score(self):
        doc = kyber_doc(self.board)
        doc["evidence_tier"], doc["public_reportable"] = "local_functional", False
        text = self.assert_refused(doc, "local_functional is a functional check, never a public timed benchmark")
        self.assertIn("holds evidence tier 'local_functional'", text)
        self.assertNotIn(" ms", text)
        doc = kyber_doc(self.board)
        doc["public_reportable"] = False
        self.assert_refused(doc, "public_reportable must be True")
        (self.board.state / "kyber/self_hosted_paired.json").unlink()
        doc["evidence_tier"] = "local_functional"
        self.board.write("kyber/local_functional.json", doc)
        page = kyber.section(self.board.state)
        self.assertIn("a functional run is on file; functional runs are never reported as a public timed score", page)
        self.assertNotIn(" ms", page)

    def test_a_shared_or_cross_machine_placement_is_refused(self):
        doc = kyber_doc(self.board)
        doc["environment"]["server_host"] = dict(CLIENT)
        self.assert_refused(doc, "needs separate client and server hosts")
        for role in ("client_host", "server_host"):
            with self.subTest(role=role):
                doc = kyber_doc(self.board)
                doc["environment"][role]["hostname"] = "workstation"
                self.assert_refused(doc, "cannot run on a loopback or on a shared host")
        doc = kyber_doc(self.board)
        doc["environment"]["topology"] = "single-host-loopback"
        self.assert_refused(doc, "cannot run on a loopback")
        self.board.write("deployment.json", {})
        self.assert_refused(kyber_doc(self.board), "cannot run on a loopback or on a shared host")
        self.board.write("deployment.json", {"shared_hosts": SHARED})
        doc = kyber_doc(self.board, "hosted")
        doc["environment"]["network"]["tls"] = False
        self.assert_refused(doc, "hosted runs go over TLS", "hosted")

    def test_postgres_only_arms_are_never_compared(self):
        doc = kyber_doc(self.board)
        doc["workloads"]["contention"]["arms"]["pg_notify_trigger"] = {"1": {"writes_per_sec": 917.0}}
        text = self.tier_text(self.page(doc), "self_hosted_paired")
        self.assertIn("| `pg_notify_trigger` | not compared |", text)
        self.assertNotIn("917", text)
        doc = kyber_doc(self.board)
        del doc["workloads"]["unwatched_overhead"]["postgres_only_scope_note"]
        self.assert_refused(doc, "PostgreSQL-only arms must be null with a postgres_only_scope_note")


BENCHMARKS = Path(os.environ.get("HIRSEL_BENCHMARKS") or "/nonexistent") / "tools"


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


@unittest.skipUnless((BENCHMARKS / "kyber.py").is_file(), "HIRSEL_BENCHMARKS names no hirsel-benchmarks checkout")
class SharedValidator(unittest.TestCase):
    """perf_board.kyber and hirsel-benchmarks tools/kyber.py give one verdict on one case table."""

    def setUp(self):
        sys.path.insert(0, str(BENCHMARKS))
        self.addCleanup(sys.path.remove, str(BENCHMARKS))
        self.bench = load("kyber", BENCHMARKS / "kyber.py")
        self.bench_tests = load("test_kyber", BENCHMARKS / "test_kyber.py")
        self.addCleanup(lambda: [sys.modules.pop(n, None) for n in ("kyber", "test_kyber", "suite_verdict")])

    def verdicts(self, doc):
        ours = kyber.check(doc, frozenset(SHARED), self.bench_tests.read_raw)
        theirs = self.bench.check(doc, self.bench_tests.read_raw)
        return [(v.green, sorted(r["case"] for r in v.rows), sorted({str(g) for g, *_ in v.refusals}))
                for v in (ours, theirs)]

    def test_both_validators_agree_on_the_shared_cases(self):
        self.assertEqual(repr(self.bench_tests.SIGNED_DELTA_CASES), repr(SIGNED_DELTA_CASES))
        fixture = self.bench_tests.FIXTURE
        ours, theirs = self.verdicts(fixture)
        self.assertTrue(ours[0])
        self.assertEqual(ours, theirs)
        for name, path, dist, reported in SIGNED_DELTA_CASES:
            with self.subTest(name):
                doc = json.loads(json.dumps(fixture))
                apply_case(doc, path, dist)
                ours, theirs = self.verdicts(doc)
                self.assertEqual(ours[0], reported)
                self.assertEqual(ours, theirs)


@unittest.skipUnless((BENCHMARKS / "speedtest_contract.py").is_file(),
                     "HIRSEL_BENCHMARKS names no hirsel-benchmarks checkout")
class SharedSpeedTestContract(unittest.TestCase):
    """perf_board.speedtest and hirsel-benchmarks tools/speedtest.py run one contract on one suite."""

    def test_one_contract_one_suite_one_verdict(self):
        here = Path(__file__).resolve().parents[1]
        self.assertEqual((here / "perf_board/speedtest_contract.py").read_bytes(),
                         (BENCHMARKS / "speedtest_contract.py").read_bytes())
        theirs_suite = BENCHMARKS / "fixtures/speedtest-contract"
        self.assertEqual(sorted(p.name for p in SUITE.iterdir() if p.is_file()),
                         sorted(p.name for p in theirs_suite.iterdir() if p.is_file()))
        for path in SUITE.iterdir():
            if path.is_file():
                self.assertEqual(path.read_bytes(), (theirs_suite / path.name).read_bytes(), path.name)
        sys.path.insert(0, str(BENCHMARKS))
        self.addCleanup(sys.path.remove, str(BENCHMARKS))
        self.addCleanup(lambda: [sys.modules.pop(n, None) for n in ("bench_speedtest", "speedtest_contract")])
        bench = load("bench_speedtest", BENCHMARKS / "speedtest.py")
        fixtures = {}
        for case in json.loads((SUITE / "cases.json").read_text())["cases"]:
            with self.subTest(case["name"]):
                name = case["fixture"]
                fixtures.setdefault(name, json.loads((SUITE / name).read_text()))
                doc = harness.mutate(fixtures[name], case["mutations"])
                self.assertEqual(harness.canonical(speedtest.check(doc, frozenset(SHARED))),
                                 harness.canonical(bench.check(doc)))


if __name__ == "__main__":
    unittest.main()
