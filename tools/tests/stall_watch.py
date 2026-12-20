#!/usr/bin/env python3
"""Deterministic fixture and live-wrapper tests for waiting-tool stall detection."""

import io
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/buck2'))
import stall_watch


def _event(span_id, parent_id, data):
    return {'Event': {'span_id': span_id, 'parent_id': parent_id, 'timestamp': [1000, 0], 'data': data}}


def _span_start(span_id, parent_id, kind, payload=None):
    return _event(span_id, parent_id, {'SpanStart': {'data': {kind: payload or {}}}})


def _span_end(span_id, parent_id, kind, payload=None):
    return _event(span_id, parent_id, {'SpanEnd': {'data': {kind: payload or {}}}})


def _instant(kind, payload=None):
    return _event(0, 0, {'Instant': {'data': {kind: payload or {}}}})


def _snapshot_net_tick(iface='enp7s0', rx_bytes=120):
    return _instant('Snapshot', {'network_interface_stats': {iface: {'rx_bytes': rx_bytes}}})


def _re_stage_start(span_id, parent_id, stage_name):
    return _span_start(span_id, parent_id, 'ExecutorStage', {'stage': {'Re': {'stage': {stage_name: {}}}}})


class RecordedIncidentsAndControls(unittest.TestCase):
    """Fixture replay of the three recorded stall incidents and healthy controls."""

    def test_incident_1_buck2_driver_unittest_zero_children_emits_one_signal(self):
        # Blocked buck2 test -> internal-test-runner (0 children), flat daemon CPU
        # (31487 ticks), and event log carrying only enp7s0 network snapshot polls.
        tracker = stall_watch.EventLogTracker()
        tracker.ingest_event(_span_start(1, 0, 'Command'))
        loss = stall_watch.AffirmativeLoss(
            kind='missing_expected_worker',
            detail='internal-test-runner pid 3579172 has 0 children, no test binary or rustc in checkout; daemon pid 3882296',
            worker_pid=3579172,
            daemon_pid=3882296,
        )
        detector = stall_watch.StallDetector(
            lane='driver-check-cut-w2',
            wrapper='test-filter',
            command=['tools/test-filter', 'hirsel-cli-launcher-unittest', '--', 'wait4_records_child_pid_and_peak'],
            cwd='/tmp/worktree-driver',
            pid=3565180,
            confirm_samples=2,
            min_confirm_seconds=10.0,
        )

        signals = []
        # Sample every 5 s across the historical 38 min window (2280 s).
        for step in range(457):
            now = step * 5.0
            if step > 0:
                tracker.ingest_event(_snapshot_net_tick('enp7s0', rx_bytes=step * 64))
            obs = stall_watch.Observation(
                timestamp=now,
                tool_event_count=tracker.tool_event_count,
                ignored_telemetry_count=tracker.ignored_telemetry_count,
                output_bytes=0,
                cpu_ticks=31487,
                active_remote_actions=tracker.active_remote_actions,
                loss=loss,
            )
            if sig := detector.observe(obs):
                signals.append((now, sig))

        self.assertEqual(len(signals), 1)
        emitted_at, signal = signals[0]
        self.assertEqual(emitted_at, 10.0)
        self.assertEqual(signal['schema'], stall_watch.SCHEMA)
        self.assertEqual(signal['lane'], 'driver-check-cut-w2')
        self.assertEqual(signal['wrapper'], 'test-filter')
        self.assertEqual(signal['reason'], 'missing_expected_worker')
        self.assertEqual(signal['detection_latency_seconds'], 10.0)
        self.assertFalse(signal['evidence']['tool_events_advanced'])
        self.assertEqual(signal['evidence']['cpu_ticks_delta'], 0)
        self.assertEqual(signal['evidence']['active_remote_actions'], 0)
        self.assertGreater(signal['evidence']['ignored_telemetry_count'], 0)
        self.assertIn('buck2 kill', signal['action'])

    def test_incident_2_hirsel_test_peerless_unix_socket_emits_one_signal(self):
        # hirsel test (0 B output, utime=stime=0, 0 children) blocked in
        # unix_stream_read_generic on socket inode 2655596557 with no live peer.
        loss = stall_watch.AffirmativeLoss(
            kind='lost_service',
            detail='pid 880380 (hirsel) blocked in unix_stream_read_generic on unix stream socket inode 2655596557 with no live peer',
            worker_pid=880380,
            socket_inode=2655596557,
        )
        detector = stall_watch.StallDetector(
            lane='runner-law-suite',
            wrapper='capped',
            command=['hirsel', 'test', 'core/programs/runner', '--libraries', 'core', '-j4'],
            cwd='/tmp/worktree-runner',
            pid=880380,
            confirm_samples=2,
            min_confirm_seconds=10.0,
        )

        signals = []
        # Sample every 5 s across the historical 54 min window (3240 s).
        for step in range(649):
            now = step * 5.0
            obs = stall_watch.Observation(
                timestamp=now,
                tool_event_count=0,
                ignored_telemetry_count=0,
                output_bytes=0,
                cpu_ticks=0,
                active_remote_actions=0,
                loss=loss,
            )
            if sig := detector.observe(obs):
                signals.append((now, sig))

        self.assertEqual(len(signals), 1)
        emitted_at, signal = signals[0]
        self.assertEqual(emitted_at, 10.0)
        self.assertEqual(signal['lane'], 'runner-law-suite')
        self.assertEqual(signal['wrapper'], 'capped')
        self.assertEqual(signal['reason'], 'lost_service')
        self.assertEqual(signal['detection_latency_seconds'], 10.0)
        self.assertEqual(signal['evidence']['affirmative_loss']['socket_inode'], 2655596557)
        self.assertEqual(signal['evidence']['cpu_ticks_delta'], 0)
        self.assertIn('2655596557', signal['action'])

    def test_incident_3_buck2_cli_unittest_stale_slot_emits_one_signal(self):
        # Printed "test-filter: compiled selection" once, then internal-test-runner
        # sat in futex_do_wait with 0 children, 0 daemon CPU delta, only enp7s0 polls.
        tracker = stall_watch.EventLogTracker()
        tracker.ingest_event(_span_start(1, 0, 'Command'))
        loss = stall_watch.AffirmativeLoss(
            kind='missing_expected_worker',
            detail='internal-test-runner pid 4012649 (futex_do_wait) has 0 children; daemon CPU delta 0',
            worker_pid=4012649,
            daemon_pid=4012000,
        )
        detector = stall_watch.StallDetector(
            lane='compiler-scalar-p2',
            wrapper='test-filter',
            command=['tools/test-filter', '//:hirsel-cli-launcher-unittest', '--',
                     'native::tests::workspace_test_grants_contained_foreign_and_explicit_exec', '--exact'],
            cwd='/tmp/worktree-cli',
            pid=4012567,
            confirm_samples=2,
            min_confirm_seconds=10.0,
        )

        signals = []
        # Initial live output at t=0 s, then enters dead wait at t=5 s across 42 min (2520 s).
        initial = stall_watch.Observation(
            timestamp=0.0,
            tool_event_count=tracker.tool_event_count,
            ignored_telemetry_count=0,
            output_bytes=32,
            cpu_ticks=12,
            active_remote_actions=0,
            loss=None,
        )
        self.assertIsNone(detector.observe(initial))

        for step in range(1, 506):
            now = step * 5.0
            tracker.ingest_event(_snapshot_net_tick('enp7s0', rx_bytes=step * 80))
            obs = stall_watch.Observation(
                timestamp=now,
                tool_event_count=tracker.tool_event_count,
                ignored_telemetry_count=tracker.ignored_telemetry_count,
                output_bytes=32,
                cpu_ticks=12,
                active_remote_actions=tracker.active_remote_actions,
                loss=loss,
            )
            if sig := detector.observe(obs):
                signals.append((now, sig))

        self.assertEqual(len(signals), 1)
        emitted_at, signal = signals[0]
        self.assertEqual(emitted_at, 15.0)
        self.assertEqual(signal['lane'], 'compiler-scalar-p2')
        self.assertEqual(signal['reason'], 'missing_expected_worker')
        self.assertEqual(signal['detection_latency_seconds'], 10.0)
        self.assertEqual(signal['evidence']['output_bytes'], 32)
        self.assertEqual(signal['evidence']['cpu_ticks_delta'], 0)
        self.assertGreater(signal['evidence']['ignored_telemetry_count'], 0)

    def test_healthy_remote_build_and_negative_controls_emit_zero_false_alerts(self):
        # 1. Healthy remote build (place_test_install [re_execute]) from the same log.
        tracker = stall_watch.EventLogTracker()
        tracker.ingest_event(_span_start(1, 0, 'Command'))
        tracker.ingest_event(_span_start(2, 1, 'ActionExecution'))
        tracker.ingest_event(_re_stage_start(3, 2, 'Execute'))
        remote_detector = stall_watch.StallDetector(
            lane='remote-build-w17', wrapper='test-filter',
            command=['buck2', 'test', '//:place-test-install'], cwd='/tmp/w17', pid=1001,
            confirm_samples=2, min_confirm_seconds=10.0,
        )
        for step in range(720):  # 1 hour
            tracker.ingest_event(_snapshot_net_tick('enp7s0', rx_bytes=step * 40))
            self.assertIsNone(remote_detector.observe(stall_watch.Observation(
                timestamp=step * 5.0,
                tool_event_count=tracker.tool_event_count,
                ignored_telemetry_count=tracker.ignored_telemetry_count,
                output_bytes=128,
                cpu_ticks=500,
                active_remote_actions=tracker.active_remote_actions,
                loss=None,
            )))
        self.assertFalse(remote_detector.emitted)

        # 2. Quiet remote queue: 0 local children, 0 local CPU, 0 output, Re.Queue open.
        queue_tracker = stall_watch.EventLogTracker()
        queue_tracker.ingest_event(_span_start(1, 0, 'Command'))
        queue_tracker.ingest_event(_re_stage_start(2, 1, 'Queue'))
        queue_detector = stall_watch.StallDetector(
            lane='quiet-re-queue', wrapper='event-logs',
            command=['buck2', 'test', '//:suite'], cwd='/tmp/re-queue', pid=1002,
            confirm_samples=2, min_confirm_seconds=10.0,
        )
        for step in range(720):
            self.assertIsNone(queue_detector.observe(stall_watch.Observation(
                timestamp=step * 5.0,
                tool_event_count=queue_tracker.tool_event_count,
                ignored_telemetry_count=step,
                output_bytes=0,
                cpu_ticks=0,
                active_remote_actions=queue_tracker.active_remote_actions,
                loss=stall_watch.AffirmativeLoss('missing_expected_worker', 'no local worker while queued remotely'),
            )))
        self.assertFalse(queue_detector.emitted)

        # 3. Live compiler: quiet stdout/events, CPU advancing, compiler worker present.
        compiler_detector = stall_watch.StallDetector(
            lane='live-compiler', wrapper='capped',
            command=['hirsel', 'build', '--release'], cwd='/tmp/compile', pid=1003,
            confirm_samples=2, min_confirm_seconds=10.0,
        )
        for step in range(360):
            self.assertIsNone(compiler_detector.observe(stall_watch.Observation(
                timestamp=step * 5.0,
                tool_event_count=0,
                ignored_telemetry_count=0,
                output_bytes=0,
                cpu_ticks=step * 450,
                active_remote_actions=0,
                loss=None,
            )))
        self.assertFalse(compiler_detector.emitted)

        # 4. Long-running test: worker child present, silent and sleeping (0 CPU delta).
        long_test_detector = stall_watch.StallDetector(
            lane='long-running-test', wrapper='test-filter',
            command=['tools/test-filter', 'soak-suite', '--', 'slow_soak_case'], cwd='/tmp/soak', pid=1004,
            confirm_samples=2, min_confirm_seconds=10.0,
        )
        for step in range(720):
            self.assertIsNone(long_test_detector.observe(stall_watch.Observation(
                timestamp=step * 5.0,
                tool_event_count=5,
                ignored_telemetry_count=step,
                output_bytes=64,
                cpu_ticks=900,
                active_remote_actions=0,
                loss=None,
            )))
        self.assertFalse(long_test_detector.emitted)

    def test_no_time_only_decisions_when_any_correlation_factor_is_absent(self):
        loss = stall_watch.AffirmativeLoss('missing_expected_worker', 'synthetic loss')
        cases = [
            ('no_affirmative_loss_for_10h', lambda i: stall_watch.Observation(i * 60.0, 1, i, 0, 0, 0, None)),
            ('tool_events_advancing', lambda i: stall_watch.Observation(i * 60.0, i + 1, 0, 0, 0, 0, loss)),
            ('output_bytes_advancing', lambda i: stall_watch.Observation(i * 60.0, 1, 0, i * 10, 0, 0, loss)),
            ('cpu_ticks_advancing', lambda i: stall_watch.Observation(i * 60.0, 1, 0, 0, i * 5, 0, loss)),
            ('active_remote_action', lambda i: stall_watch.Observation(i * 60.0, 1, 0, 0, 0, 1, loss)),
        ]
        for name, make_obs in cases:
            with self.subTest(case=name):
                detector = stall_watch.StallDetector(
                    lane=name, wrapper='test-filter', command=['buck2', 'test'], cwd='/tmp', pid=42,
                    confirm_samples=2, min_confirm_seconds=10.0,
                )
                for step in range(601):  # 10 hours
                    self.assertIsNone(detector.observe(make_obs(step)))
                self.assertFalse(detector.emitted)

    def test_signal_routing_writes_stream_path_and_lane_directory(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            sink_file = root / 'signals.jsonl'
            sink_dir = root / 'lane-signals'
            stream = io.StringIO()
            signal = {
                'schema': stall_watch.SCHEMA,
                'lane': 'verification-lane',
                'wrapper': 'test-filter',
                'pid': 1234,
                'reason': 'missing_expected_worker',
                'detection_latency_seconds': 10.0,
            }
            stall_watch.emit_signal(
                signal,
                stream=stream,
                environ={'HIRSEL_STALL_SIGNAL_PATH': str(sink_file), 'HIRSEL_STALL_SIGNAL_DIR': str(sink_dir)},
            )
            lines = stream.getvalue().splitlines()
            self.assertEqual(len(lines), 1)
            self.assertTrue(lines[0].startswith(stall_watch.SIGNAL_PREFIX))
            decoded = json.loads(lines[0][len(stall_watch.SIGNAL_PREFIX):])
            self.assertEqual(decoded['lane'], 'verification-lane')
            self.assertEqual(json.loads(sink_file.read_text().strip()), signal)
            routed = list(sink_dir.glob('verification-lane-1234-*.json'))
            self.assertEqual(len(routed), 1)
            self.assertEqual(json.loads(routed[0].read_text().strip()), signal)


class LiveWrapperIntegration(unittest.TestCase):
    """End-to-end Linux wrapper tests verifying no kill, no retry, and preserved failure."""

    def test_capped_detects_peerless_unix_socket_without_killing_and_preserves_exit_code(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as scratch:
            root = Path(scratch)
            sock_path = root / 'deadlocked.sock'
            signal_dir = root / 'signals'
            ready = root / 'ready'
            # Server binds and listens, never calls accept(), matching a deadlocked service.
            server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            server.bind(str(sock_path))
            server.listen(4)
            self.addCleanup(server.close)

            client_code = (
                'import pathlib, socket, sys\n'
                's = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\n'
                's.connect(sys.argv[1])\n'
                'pathlib.Path(sys.argv[2]).write_text("connected")\n'
                'data = s.recv(16)\n'
                'print("original client failure detail", file=sys.stderr, flush=True)\n'
                'sys.exit(42)\n'
            )
            env = {
                **os.environ,
                'HIRSEL_STALL_LANE': 'lane-live-socket',
                'HIRSEL_STALL_POLL_SECONDS': '0.05',
                'HIRSEL_STALL_CONFIRM_SECONDS': '0.1',
                'HIRSEL_STALL_CONFIRM_SAMPLES': '2',
                'HIRSEL_STALL_SIGNAL_DIR': str(signal_dir),
                'HIRSEL_CAPPED_SLOTS': '2',
                'XDG_RUNTIME_DIR': str(root),
            }
            stats = root / 'stats.json'
            proc = subprocess.Popen(
                [str(ROOT / 'tools/capped'), '--inside', '--stats', str(stats), '--',
                 sys.executable, '-c', client_code, str(sock_path), str(ready)],
                env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            try:
                deadline = time.monotonic() + 10.0
                emitted_files = []
                while time.monotonic() < deadline:
                    if signal_dir.is_dir():
                        emitted_files = list(signal_dir.glob('lane-live-socket-*.json'))
                        if emitted_files:
                            break
                    time.sleep(0.05)
                self.assertEqual(len(emitted_files), 1, 'expected one stall signal for peerless unix socket')
                # The watcher must never kill the waiting process.
                self.assertIsNone(proc.poll(), 'watcher must not kill the waiting command')
                # Now accept and close the peer so the client exits with its original failure 42.
                conn, _ = server.accept()
                conn.close()
                stdout, stderr = proc.communicate(timeout=10.0)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()

            self.assertEqual(proc.returncode, 42, stderr)
            self.assertIn('original client failure detail', stderr)
            signal_lines = [line for line in stderr.splitlines() if line.startswith(stall_watch.SIGNAL_PREFIX)]
            self.assertEqual(len(signal_lines), 1)
            signal = json.loads(signal_lines[0][len(stall_watch.SIGNAL_PREFIX):])
            self.assertEqual(signal['lane'], 'lane-live-socket')
            self.assertEqual(signal['wrapper'], 'capped')
            self.assertEqual(signal['reason'], 'lost_service')
            self.assertIsNotNone(signal['evidence']['affirmative_loss'].get('socket_inode'))
            self.assertGreaterEqual(signal['detection_latency_seconds'], 0.1)
            usage = json.loads(stats.read_text())
            self.assertEqual(usage['exit_status'], 42)
            self.assertEqual(usage['stall_signal']['reason'], 'lost_service')

    def test_capped_emits_zero_false_alerts_for_live_accepted_unix_socket(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as scratch:
            root = Path(scratch)
            sock_path = root / 'healthy.sock'
            signal_dir = root / 'signals'
            server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            server.bind(str(sock_path))
            server.listen(4)
            self.addCleanup(server.close)

            def serve_once():
                conn, _ = server.accept()
                try:
                    time.sleep(0.45)
                    conn.sendall(b'ok')
                finally:
                    conn.close()

            worker = threading.Thread(target=serve_once, daemon=True)
            worker.start()

            client_code = (
                'import socket, sys\n'
                's = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\n'
                's.connect(sys.argv[1])\n'
                'assert s.recv(16) == b"ok"\n'
            )
            env = {
                **os.environ,
                'HIRSEL_STALL_LANE': 'lane-healthy-socket',
                'HIRSEL_STALL_POLL_SECONDS': '0.05',
                'HIRSEL_STALL_CONFIRM_SECONDS': '0.1',
                'HIRSEL_STALL_CONFIRM_SAMPLES': '2',
                'HIRSEL_STALL_SIGNAL_DIR': str(signal_dir),
                'HIRSEL_CAPPED_SLOTS': '2',
                'XDG_RUNTIME_DIR': str(root),
            }
            result = subprocess.run(
                [str(ROOT / 'tools/capped'), '--inside', '--', sys.executable, '-c', client_code, str(sock_path)],
                env=env, capture_output=True, text=True, timeout=10.0,
            )
            worker.join(timeout=5.0)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertNotIn(stall_watch.SIGNAL_PREFIX, result.stderr)
            self.assertFalse(signal_dir.exists() and list(signal_dir.iterdir()))

    def test_buck2_wrapper_detects_missing_worker_and_ignores_remote_and_live_child(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as scratch:
            root = Path(scratch) / 'checkout'
            (root / '.git').mkdir(parents=True)
            fake_buck = root / 'fake-buck2'
            fake_buck.write_text(
                f'#!{sys.executable}\n'
                'import json, pathlib, subprocess, sys, time\n'
                'args = sys.argv[1:]\n'
                'deadline = time.monotonic() + 5.0\n'
                'if args[:1] == ["internal-test-runner"]:\n'
                '    if "spawn-child" in args:\n'
                '        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(0.5)"])\n'
                '        child.wait()\n'
                '        sys.exit(0)\n'
                '    gate = pathlib.Path(args[args.index("--gate") + 1])\n'
                '    while not gate.exists() and time.monotonic() < deadline:\n'
                '        time.sleep(0.05)\n'
                '    sys.exit(17)\n'
                'log = pathlib.Path(args[args.index("--event-log") + 1])\n'
                'mode = args[args.index("--mode") + 1]\n'
                'gate = pathlib.Path(args[args.index("--gate") + 1])\n'
                'events = [{"Event": {"span_id": 1, "parent_id": 0, "timestamp": [1, 0], '
                '"data": {"SpanStart": {"data": {"Command": {}}}}}}]\n'
                'if mode == "remote":\n'
                '    events.append({"Event": {"span_id": 2, "parent_id": 1, "timestamp": [1, 0], '
                '"data": {"SpanStart": {"data": {"ExecutorStage": {"stage": {"Re": {"stage": {"Execute": {}}}}}}}}}})\n'
                'log.write_text("\\n".join(map(json.dumps, events)) + "\\n")\n'
                'runner_args = [sys.argv[0], "internal-test-runner", "--gate", str(gate)]\n'
                'if mode == "live-child":\n'
                '    runner_args.append("spawn-child")\n'
                'runner = subprocess.Popen(runner_args)\n'
                'try:\n'
                '    if mode == "stalled":\n'
                '        while not gate.exists() and time.monotonic() < deadline:\n'
                '            with log.open("a") as out:\n'
                '                out.write(json.dumps({"Event": {"span_id": 0, "parent_id": 0, "timestamp": [2, 0], '
                '"data": {"Instant": {"data": {"Snapshot": {"network_interface_stats": {"enp7s0": {"rx_bytes": 1}}}}}}}}) + "\\n")\n'
                '            time.sleep(0.15)\n'
                '        sys.exit(runner.wait())\n'
                '    if mode == "remote":\n'
                '        time.sleep(0.45)\n'
                '        gate.write_text("done")\n'
                '        runner.wait()\n'
                '        sys.exit(0)\n'
                '    sys.exit(runner.wait())\n'
                'finally:\n'
                '    if runner.poll() is None:\n'
                '        runner.kill()\n'
                '        runner.wait()\n'
            )
            fake_buck.chmod(0o755)

            # Start an idle fake buck2 daemon in the same checkout (finite lifetime).
            fake_daemon = root / 'buck2'
            fake_daemon.write_text(f'#!{sys.executable}\nimport time\ntime.sleep(15)\n')
            fake_daemon.chmod(0o755)
            daemon_proc = subprocess.Popen([str(fake_daemon), 'daemon'], cwd=root)
            self.addCleanup(lambda: (daemon_proc.kill(), daemon_proc.wait()))
            time.sleep(0.1)

            # Case 1: Stalled internal-test-runner with 0 children + enp7s0 snapshot ticks -> 1 signal, original exit 17 preserved.
            gate_stalled = root / 'release-stalled'
            log_stalled = root / 'stalled.json-lines'
            signal_stream = io.StringIO()
            received = []

            def on_signal(sig):
                received.append(sig)
                gate_stalled.write_text('release')

            completed, signal = stall_watch.run_watched(
                [str(fake_buck), 'test', '--event-log', str(log_stalled), '--mode', 'stalled', '--gate', str(gate_stalled)],
                wrapper='test-filter',
                mode='buck2-test',
                event_log=log_stalled,
                cwd=root,
                lane='lane-buck2-stalled',
                poll_seconds=0.05,
                confirm_seconds=0.1,
                confirm_samples=2,
                signal_stream=signal_stream,
                on_signal=on_signal,
            )
            self.assertEqual(completed.returncode, 17)
            self.assertEqual(len(received), 1)
            self.assertIsNotNone(signal)
            self.assertEqual(signal['lane'], 'lane-buck2-stalled')
            self.assertEqual(signal['reason'], 'missing_expected_worker')
            self.assertEqual(signal['evidence']['affirmative_loss']['daemon_pid'], daemon_proc.pid)
            self.assertGreater(signal['evidence']['ignored_telemetry_count'], 0)

            # Case 1b: Defunct/exited daemon + telemetry-only ticks -> lost_service signal, finite exit 17.
            daemon_proc.kill()
            daemon_proc.wait()
            gate_lost = root / 'release-lost-daemon'
            log_lost = root / 'lost-daemon.json-lines'
            lost_stream = io.StringIO()
            lost_received = []
            completed_lost, signal_lost = stall_watch.run_watched(
                [str(fake_buck), 'test', '--event-log', str(log_lost), '--mode', 'stalled', '--gate', str(gate_lost)],
                wrapper='test-filter',
                mode='buck2-test',
                event_log=log_lost,
                cwd=root,
                lane='lane-buck2-lost-daemon',
                poll_seconds=0.05,
                confirm_seconds=0.1,
                confirm_samples=2,
                signal_stream=lost_stream,
                on_signal=lambda sig: (lost_received.append(sig), gate_lost.write_text('release')),
            )
            self.assertEqual(completed_lost.returncode, 17)
            self.assertEqual(len(lost_received), 1)
            self.assertIsNotNone(signal_lost)
            self.assertEqual(signal_lost['reason'], 'lost_service')
            self.assertGreater(signal_lost['evidence']['ignored_telemetry_count'], 0)

            # Restart daemon for remote and live-child negative controls.
            daemon_proc = subprocess.Popen([str(fake_daemon), 'daemon'], cwd=root)
            self.addCleanup(lambda: (daemon_proc.kill(), daemon_proc.wait()))
            time.sleep(0.1)

            # Case 2: Healthy remote execute span -> 0 false alerts.
            gate_remote = root / 'release-remote'
            log_remote = root / 'remote.json-lines'
            remote_stream = io.StringIO()
            completed_remote, signal_remote = stall_watch.run_watched(
                [str(fake_buck), 'test', '--event-log', str(log_remote), '--mode', 'remote', '--gate', str(gate_remote)],
                wrapper='test-filter',
                mode='buck2-test',
                event_log=log_remote,
                cwd=root,
                lane='lane-buck2-remote',
                poll_seconds=0.05,
                confirm_seconds=0.1,
                confirm_samples=2,
                signal_stream=remote_stream,
            )
            self.assertEqual(completed_remote.returncode, 0)
            self.assertIsNone(signal_remote)
            self.assertEqual(remote_stream.getvalue(), '')

            # Case 3: Long-running test child alive under internal-test-runner -> 0 false alerts.
            gate_live = root / 'release-live'
            log_live = root / 'live.json-lines'
            live_stream = io.StringIO()
            completed_live, signal_live = stall_watch.run_watched(
                [str(fake_buck), 'test', '--event-log', str(log_live), '--mode', 'live-child', '--gate', str(gate_live)],
                wrapper='test-filter',
                mode='buck2-test',
                event_log=log_live,
                cwd=root,
                lane='lane-buck2-live-child',
                poll_seconds=0.05,
                confirm_seconds=0.1,
                confirm_samples=2,
                signal_stream=live_stream,
            )
            self.assertEqual(completed_live.returncode, 0)
            self.assertIsNone(signal_live)
            self.assertEqual(live_stream.getvalue(), '')


class ResilienceAndBoundedWork(unittest.TestCase):
    """Fail quiet on stale/failed observations, bound healthy work, preserve exits on probe failure."""

    def test_failed_or_stale_decode_fails_quiet_without_reusing_stale_zero_remote(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as scratch:
            root = Path(scratch)
            log_path = root / 'events.pb.zst'
            mode_file = root / 'decode-mode'
            fake_buck = root / 'buck2'
            fake_buck.write_text(
                f'#!{sys.executable}\n'
                'import json, pathlib, sys\n'
                'mode = pathlib.Path(sys.argv[0]).with_name("decode-mode").read_text().strip()\n'
                'if mode == "fail":\n'
                '    sys.exit(2)\n'
                'print(json.dumps({"Event": {"span_id": 1, "parent_id": 0, "timestamp": [1, 0], '
                '"data": {"SpanStart": {"data": {"Command": {}}}}}}))\n'
            )
            fake_buck.chmod(0o755)

            tracker = stall_watch.EventLogTracker(log_path, buck2=fake_buck)
            # Missing or empty log -> fails quiet.
            self.assertFalse(tracker.refresh())
            log_path.write_bytes(b'')
            self.assertFalse(tracker.refresh())

            # First valid decode succeeds with 0 remote actions.
            mode_file.write_text('ok')
            log_path.write_bytes(b'frame-1')
            self.assertTrue(tracker.refresh())
            self.assertTrue(tracker.fresh)
            self.assertEqual(tracker.active_remote_actions, 0)
            self.assertEqual(tracker.decode_calls, 1)

            # Unchanged file reuses fresh state without re-decoding.
            self.assertTrue(tracker.refresh())
            self.assertEqual(tracker.decode_calls, 1)

            # File grows and decode fails -> must NOT retain stale fresh=True / 0 remote.
            mode_file.write_text('fail')
            log_path.write_bytes(b'frame-1-plus-new-remote-bytes')
            self.assertFalse(tracker.refresh())
            self.assertFalse(tracker.fresh)
            self.assertEqual(tracker.decode_calls, 2)

            # Feeding a stale observation resets detector confirmation and emits 0 signals.
            loss = stall_watch.AffirmativeLoss('missing_expected_worker', 'runner idle')
            detector = stall_watch.StallDetector(
                lane='stale-decode-lane', wrapper='test-filter', command=['buck2', 'test'],
                cwd='/tmp', pid=99, confirm_samples=2, min_confirm_seconds=10.0,
            )
            self.assertIsNone(detector.observe(stall_watch.Observation(0.0, 1, 0, 0, 10, 0, loss, fresh=True)))
            self.assertIsNone(detector.observe(stall_watch.Observation(5.0, 1, 0, 0, 10, 0, loss, fresh=True)))
            self.assertIsNone(detector.observe(stall_watch.Observation(10.0, 1, 0, 0, 10, 0, loss, fresh=False)))
            self.assertIsNone(detector.observe(stall_watch.Observation(15.0, 1, 0, 0, 10, 0, loss, fresh=False)))
            self.assertFalse(detector.emitted)

    def test_bounded_work_incremental_jsonl_and_zero_decode_on_healthy_compressed_logs(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as scratch:
            root = Path(scratch)
            # 1. Incremental JSONL reading advances byte offset without re-reading earlier bytes.
            jsonl = root / 'events.json-lines'
            tracker = stall_watch.EventLogTracker(jsonl)
            line1 = json.dumps(_span_start(1, 0, 'Command')) + '\n'
            jsonl.write_text(line1)
            self.assertTrue(tracker.refresh())
            offset_after_1 = tracker._offset
            self.assertEqual(offset_after_1, len(line1.encode()))
            self.assertEqual(tracker.tool_event_count, 1)

            line2 = json.dumps(_re_stage_start(2, 1, 'Queue')) + '\n'
            partial = '{"Event": {"span_id": 3'
            with jsonl.open('a') as out:
                out.write(line2 + partial)
            self.assertTrue(tracker.refresh())
            self.assertEqual(tracker._offset, len((line1 + line2).encode()))
            self.assertEqual(tracker.active_remote_actions, 1)
            self.assertEqual(tracker.tool_event_count, 2)

            # Malformed complete line marks tracker stale -> fail quiet.
            with jsonl.open('a') as out:
                out.write(' not-json}\n')
            self.assertFalse(tracker.refresh())
            self.assertFalse(tracker.fresh)

            # 2. Growing compressed log on a healthy command triggers 0 decodes.
            zst = root / 'healthy.pb.zst'
            fake_buck = root / 'buck2'
            fake_buck.write_text(f'#!{sys.executable}\nimport sys\nsys.exit(99)\n')
            fake_buck.chmod(0o755)
            zst.write_bytes(b'chunk-1')
            compressed = stall_watch.EventLogTracker(zst, buck2=fake_buck, max_compressed_bytes=32)
            for i in range(5):
                zst.write_bytes(b'x' * (i + 1))
                self.assertFalse(compressed.refresh(allow_compressed_decode=False))
            self.assertEqual(compressed.decode_calls, 0)

            # 3. Oversized compressed log triggers 0 decodes and fails quiet.
            zst.write_bytes(b'x' * 64)
            self.assertFalse(compressed.refresh(allow_compressed_decode=True))
            self.assertEqual(compressed.decode_calls, 0)
            self.assertFalse(compressed.fresh)

    def test_original_command_exit_and_output_preserved_when_probe_fails(self):
        class BrokenProbe:
            def __init__(self):
                self.calls = 0

            def sample(self, **_kwargs):
                self.calls += 1
                raise RuntimeError('simulated procfs failure')

        probe = BrokenProbe()
        stream = io.StringIO()
        completed, signal = stall_watch.run_watched(
            [sys.executable, '-c',
             'import sys, time; print("kept-stdout", flush=True); '
             'print("kept-stderr", file=sys.stderr, flush=True); time.sleep(0.25); sys.exit(73)'],
            wrapper='test-filter',
            mode='buck2-test',
            capture_output=True,
            text=True,
            lane='lane-probe-failure',
            poll_seconds=0.04,
            confirm_seconds=0.05,
            confirm_samples=2,
            signal_stream=stream,
            probe=probe,
        )
        self.assertGreaterEqual(probe.calls, 2)
        self.assertEqual(completed.returncode, 73)
        self.assertEqual(completed.stdout, 'kept-stdout\n')
        self.assertEqual(completed.stderr, 'kept-stderr\n')
        self.assertIsNone(signal)
        self.assertEqual(stream.getvalue(), '')

        # BackgroundWatcher also preserves command completion when probe fails.
        bg_probe = BrokenProbe()
        bg_stream = io.StringIO()
        with subprocess.Popen(
            [sys.executable, '-c', 'import sys, time; print("bg-line", flush=True); time.sleep(0.2); sys.exit(19)'],
            stdout=subprocess.PIPE, text=True,
        ) as proc:
            with stall_watch.BackgroundWatcher(
                proc, command=['python3'], cwd='/tmp', wrapper='full-tests',
                lane='lane-bg-probe-failure', poll_seconds=0.04, confirm_seconds=0.05,
                confirm_samples=2, stream=bg_stream, probe=bg_probe,
            ) as watcher:
                lines = list(proc.stdout)
                rc = proc.wait()
        self.assertEqual(rc, 19)
        self.assertEqual(lines, ['bg-line\n'])
        self.assertGreaterEqual(bg_probe.calls, 2)
        self.assertIsNone(watcher.signal)
        self.assertEqual(bg_stream.getvalue(), '')


if __name__ == '__main__':
    unittest.main()
