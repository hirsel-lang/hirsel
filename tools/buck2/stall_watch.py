#!/usr/bin/env python3
"""Waiting-tool stall detection for test wrappers and build commands.

Correlates four independent signals before emitting a single actionable stall
notification routed to the owning lane:
1. Affirmative loss: a missing expected worker or a lost service.
2. No tool events: neither command output nor real Buck2 progress events advance
   (periodic host-telemetry snapshots such as network interface polls are ignored).
3. No CPU progress: zero cumulative CPU tick delta across the command tree and
   its checkout Buck2 daemon when applicable.
4. No active remote action: zero open remote execution/queue/upload spans.

Time alone never emits a signal. Missing, stale, or failed observations fail
quiet. The watcher never kills, retries, or shortens deadlines, and preserves
the wrapped command's original outcome even if probing fails.
"""

from dataclasses import dataclass
from datetime import datetime, timezone
import fcntl
import json
import os
from pathlib import Path
import platform
import socket
import struct
import subprocess
import sys
import threading
import time

SCHEMA = 'hirsel.stall_signal.v1'
SIGNAL_PREFIX = 'HIRSEL_STALL_SIGNAL '
DEFAULT_POLL_SECONDS = 5.0
DEFAULT_CONFIRM_SECONDS = 10.0
DEFAULT_CONFIRM_SAMPLES = 2
MAX_COMPRESSED_DECODE_BYTES = 16 * 1024 * 1024

IGNORED_INSTANTS = frozenset({
    'Snapshot', 'SystemInfo', 'IoProviderInfo', 'MaterializerStateInfo', 'DiceStateSnapshot',
})
REMOTE_SPAN_NAMES = frozenset({'ReUpload', 'ReAction'})
UNIX_SOCKET_WAIT_WCHANS = frozenset({'unix_stream_read_generic', 'unix_stream_recvmsg', 'sk_wait_data'})
WORKER_NAMES = frozenset({'rustc', 'clang', 'clang++', 'cc1', 'cc1plus', 'ld', 'lld', 'ld.lld', 'hirsel'})
READ_SYSCALLS = {'x86_64': frozenset({0, 19, 45, 47}), 'aarch64': frozenset({63, 65, 207, 212})}
_NETLINK_SOCK_DIAG, _SOCK_DIAG_BY_FAMILY, _NLM_F_REQUEST_DUMP, _NLMSG_DONE = 4, 20, 0x301, 3
_UDIAG_SHOW_NAME_PEER, _UNIX_DIAG_PEER, _UNIX_ESTABLISHED = 0x05, 2, 1


@dataclass(frozen=True)
class AffirmativeLoss:
    kind: str
    detail: str
    worker_pid: int | None = None
    daemon_pid: int | None = None
    socket_inode: int | None = None
    service: str | None = None

    def to_dict(self) -> dict:
        fields = dict(worker_pid=self.worker_pid, daemon_pid=self.daemon_pid,
                      socket_inode=self.socket_inode, service=self.service)
        return {'kind': self.kind, 'detail': self.detail} | {k: v for k, v in fields.items() if v is not None}


@dataclass(frozen=True)
class Observation:
    timestamp: float
    tool_event_count: int
    ignored_telemetry_count: int
    output_bytes: int
    cpu_ticks: int
    active_remote_actions: int
    loss: AffirmativeLoss | None = None
    fresh: bool = True


@dataclass(frozen=True)
class WatchResult:
    returncode: int
    signal: dict | None = None


def _recommended_action(loss: AffirmativeLoss, wrapper: str) -> str:
    if loss.kind == 'missing_expected_worker':
        if wrapper in ('test-filter', 'event-logs', 'full-tests'):
            return 'cancel the waiting command, run buck2 kill in this checkout, and re-run the affected target'
        return 'cancel the waiting command and inspect why its expected worker exited or failed to start'
    if loss.socket_inode is not None:
        return (f'cancel the waiting command, inspect or restart the service backing unix socket '
                f'inode {loss.socket_inode}, and re-run')
    return 'cancel the waiting command, restart the lost service, and re-run'


class StallDetector:
    """Pure four-factor stall correlation state machine."""

    def __init__(self, *, lane: str, wrapper: str, command, cwd: str, pid: int,
                 confirm_samples: int = DEFAULT_CONFIRM_SAMPLES,
                 min_confirm_seconds: float = DEFAULT_CONFIRM_SECONDS):
        if confirm_samples < 1:
            raise ValueError('confirm_samples must be at least 1')
        self.lane, self.wrapper, self.cwd, self.pid = lane, wrapper, str(cwd), int(pid)
        self.command = [str(part) for part in command]
        self.confirm_samples = int(confirm_samples)
        self.min_confirm_seconds = max(0.0, float(min_confirm_seconds))
        self.emitted = False
        self.signal: dict | None = None
        self._prev: Observation | None = None
        self._loss_onset: float | None = None
        self._consecutive_stalled = 0

    def reset(self) -> None:
        self._prev = None
        self._loss_onset = None
        self._consecutive_stalled = 0

    def observe(self, obs: Observation) -> dict | None:
        if self.emitted:
            self._prev = obs if obs.fresh else None
            return None
        if not obs.fresh:
            self.reset()
            return None
        if self._prev is None:
            self._prev = obs
            if obs.loss is not None and obs.active_remote_actions == 0:
                self._loss_onset = obs.timestamp
            return None

        prev = self._prev
        self._prev = obs
        tool_events_advanced = obs.tool_event_count > prev.tool_event_count or obs.output_bytes > prev.output_bytes
        cpu_delta = max(0, obs.cpu_ticks - prev.cpu_ticks)
        if obs.loss is None or obs.active_remote_actions != 0:
            self._loss_onset = None
            self._consecutive_stalled = 0
            return None
        if self._loss_onset is None:
            self._loss_onset = obs.timestamp
        if tool_events_advanced or cpu_delta > 0:
            self._consecutive_stalled = 0
            self._loss_onset = obs.timestamp
            return None

        self._consecutive_stalled += 1
        latency = max(0.0, obs.timestamp - self._loss_onset)
        if self._consecutive_stalled < self.confirm_samples or latency < self.min_confirm_seconds:
            return None

        loss = obs.loss
        record = {
            'schema': SCHEMA,
            'lane': self.lane,
            'wrapper': self.wrapper,
            'pid': self.pid,
            'command': self.command,
            'cwd': self.cwd,
            'reason': loss.kind,
            'detail': loss.detail,
            'detection_latency_seconds': round(latency, 3),
            'evidence': {
                'affirmative_loss': loss.to_dict(),
                'tool_events_advanced': False,
                'tool_event_count': obs.tool_event_count,
                'ignored_telemetry_count': obs.ignored_telemetry_count,
                'output_bytes': obs.output_bytes,
                'cpu_ticks_delta': cpu_delta,
                'active_remote_actions': obs.active_remote_actions,
                'confirmed_samples': self._consecutive_stalled,
            },
            'action': _recommended_action(loss, self.wrapper),
            'timestamp_utc': datetime.now(timezone.utc).isoformat(),
        }
        self.emitted = True
        self.signal = record
        return record


class EventLogTracker:
    """Track real Buck2 progress events and open remote spans from an event log."""

    def __init__(self, path: Path | str | None = None, *, buck2: Path | str | None = None,
                 max_compressed_bytes: int = MAX_COMPRESSED_DECODE_BYTES):
        self.path = Path(path) if path is not None else None
        self.buck2 = Path(buck2) if buck2 is not None else None
        self.max_compressed_bytes = max_compressed_bytes
        self.tool_event_count = 0
        self.ignored_telemetry_count = 0
        self.active_remote_spans: set[int] = set()
        self.command_started = False
        self.command_finished = False
        self.fresh = False
        self.decode_calls = 0
        self._offset = 0
        self._decoded_stamp: tuple[int, int] | None = None

    @property
    def active_remote_actions(self) -> int:
        return len(self.active_remote_spans)

    @property
    def is_compressed(self) -> bool:
        return self.path is not None and self.path.name.endswith('.pb.zst')

    def _reset_parsed(self) -> None:
        self.tool_event_count = 0
        self.ignored_telemetry_count = 0
        self.active_remote_spans = set()
        self.command_started = False
        self.command_finished = False

    def ingest_event(self, record: dict) -> bool:
        event = record.get('Event')
        data = event.get('data') if isinstance(event, dict) else None
        if not isinstance(data, dict):
            return False
        span_id = event.get('span_id')
        if start := data.get('SpanStart'):
            body = start.get('data') or {}
            if not isinstance(body, dict):
                return False
            self.tool_event_count += 1
            if 'Command' in body:
                self.command_started = True
            if span_id is not None:
                stage = (body.get('ExecutorStage') or {}).get('stage')
                if any(name in body for name in REMOTE_SPAN_NAMES) or (isinstance(stage, dict) and 'Re' in stage):
                    self.active_remote_spans.add(span_id)
            return True
        if end := data.get('SpanEnd'):
            body = end.get('data') or {}
            self.tool_event_count += 1
            if isinstance(body, dict) and 'Command' in body:
                self.command_finished = True
            if span_id is not None:
                self.active_remote_spans.discard(span_id)
            return True
        if instant := data.get('Instant'):
            body = instant.get('data') or {}
            if not isinstance(body, dict) or not body:
                return False
            if set(body) <= IGNORED_INSTANTS:
                self.ignored_telemetry_count += 1
            else:
                self.tool_event_count += 1
            return True
        return False

    def ingest_lines(self, lines) -> tuple[bool, int]:
        parsed_any = 0
        for raw in lines:
            text = (raw.decode('utf-8', errors='replace') if isinstance(raw, bytes) else raw).strip()
            if not text:
                continue
            try:
                parsed = json.loads(text)
            except ValueError:
                return False, parsed_any
            if not isinstance(parsed, dict):
                return False, parsed_any
            if self.ingest_event(parsed):
                parsed_any += 1
        return True, parsed_any

    def refresh(self, *, allow_compressed_decode: bool = True) -> bool:
        if self.path is None:
            self.fresh = False
            return False
        try:
            st = self.path.stat()
        except OSError:
            self.fresh = False
            return False
        if st.st_size == 0:
            self.fresh = False
            return False
        stamp = (st.st_size, st.st_mtime_ns)
        if not self.is_compressed:
            return self._refresh_jsonl(stamp)
        if stamp == self._decoded_stamp and self.fresh:
            return True
        self.fresh = False
        if not allow_compressed_decode or st.st_size > self.max_compressed_bytes:
            return False
        if self.buck2 is None or not self.buck2.is_file():
            return False
        return self._refresh_compressed(stamp)

    def _refresh_jsonl(self, stamp: tuple[int, int]) -> bool:
        if stamp == self._decoded_stamp and self.fresh:
            return True
        if stamp[0] < self._offset:
            self._offset = 0
            self._reset_parsed()
        try:
            with self.path.open('rb') as source:
                source.seek(self._offset)
                for line in source:
                    if not line.endswith(b'\n'):
                        break
                    self._offset += len(line)
                    ok, _ = self.ingest_lines((line,))
                    if not ok:
                        self.fresh = False
                        return False
        except OSError:
            self.fresh = False
            return False
        self._decoded_stamp = stamp
        self.fresh = self.command_started
        return self.fresh

    def _refresh_compressed(self, stamp: tuple[int, int]) -> bool:
        self.decode_calls += 1
        proc = None
        try:
            proc = subprocess.Popen(
                [str(self.buck2), 'log', 'show', str(self.path)],
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors='replace',
            )
            fresh = EventLogTracker()
            assert proc.stdout is not None
            ok, count = fresh.ingest_lines(proc.stdout)
            status = proc.wait(timeout=3.0)
        except (OSError, subprocess.TimeoutExpired):
            if proc is not None and proc.poll() is None:
                proc.kill()
                proc.wait()
            self.fresh = False
            return False
        finally:
            if proc is not None and proc.stdout is not None:
                proc.stdout.close()
        if status != 0 or not ok or count == 0 or not fresh.command_started:
            self.fresh = False
            return False
        self.tool_event_count = fresh.tool_event_count
        self.ignored_telemetry_count = fresh.ignored_telemetry_count
        self.active_remote_spans = fresh.active_remote_spans
        self.command_started = fresh.command_started
        self.command_finished = fresh.command_finished
        self._decoded_stamp = stamp
        self.fresh = True
        return True


def unix_stream_peers(proc_root: Path = Path('/proc')) -> dict[int, tuple[int, int]] | None:
    """Return {inode: (state, peer_inode)} for AF_UNIX SOCK_STREAM sockets, or None on failure."""
    try:
        sock = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, _NETLINK_SOCK_DIAG)
    except OSError:
        return _unix_stream_peers_procfs(proc_root)
    try:
        sock.settimeout(1.0)
        sock.bind((0, 0))
        req = struct.pack('=BBHIII2I', socket.AF_UNIX, 0, 0, 0xFFFFFFFF, 0, _UDIAG_SHOW_NAME_PEER, 0, 0)
        sock.send(struct.pack('=IHHII', 16 + len(req), _SOCK_DIAG_BY_FAMILY, _NLM_F_REQUEST_DUMP, 1, 0) + req)
        peers: dict[int, tuple[int, int]] = {}
        while True:
            data = sock.recv(65536)
            offset = 0
            while offset + 16 <= len(data):
                nlen, ntype, _, _, _ = struct.unpack_from('=IHHII', data, offset)
                if nlen < 16 or offset + nlen > len(data) or ntype == _NLMSG_DONE:
                    return peers
                if ntype == _SOCK_DIAG_BY_FAMILY and nlen >= 32:
                    _, stype, state, _, ino, _, _ = struct.unpack_from('=BBBBIII', data, offset + 16)
                    if stype == socket.SOCK_STREAM:
                        peer, aoff, end = 0, offset + 32, offset + nlen
                        while aoff + 4 <= end:
                            alen, atype = struct.unpack_from('=HH', data, aoff)
                            if alen < 4 or aoff + alen > end:
                                break
                            if atype == _UNIX_DIAG_PEER and alen >= 8:
                                peer = struct.unpack_from('=I', data, aoff + 4)[0]
                            aoff += (alen + 3) & ~3
                        peers[ino] = (state, peer)
                offset += (nlen + 3) & ~3
    except OSError:
        return _unix_stream_peers_procfs(proc_root)
    finally:
        sock.close()


def _unix_stream_peers_procfs(proc_root: Path) -> dict[int, tuple[int, int]] | None:
    try:
        lines = (proc_root / 'net/unix').read_text(errors='replace').splitlines()[1:]
    except OSError:
        return None
    peers: dict[int, tuple[int, int]] = {}
    for line in lines:
        parts = line.split()
        if len(parts) < 7:
            continue
        try:
            refcount, stype, state, inode = int(parts[1], 16), int(parts[4], 16), int(parts[5], 16), int(parts[6])
        except ValueError:
            continue
        if stype == socket.SOCK_STREAM and state == 3:
            peers[inode] = (_UNIX_ESTABLISHED, 1 if refcount >= 3 else 0)
    return peers


def _read_stat(proc_root: Path, pid: int) -> tuple[str, str, int, int, int] | None:
    try:
        text = (proc_root / str(pid) / 'stat').read_text(errors='replace')
        left, right = text.index('('), text.rindex(')')
        fields = text[right + 2:].split()
        return text[left + 1:right], fields[0], int(fields[11]) + int(fields[12]), int(fields[19]), int(fields[1])
    except (OSError, ValueError, IndexError):
        return None


def _read_cmdline(proc_root: Path, pid: int) -> tuple[str, ...]:
    try:
        raw = (proc_root / str(pid) / 'cmdline').read_bytes()
    except OSError:
        return ()
    return tuple(part.decode('utf-8', errors='replace') for part in raw.split(b'\x00') if part)


def _read_wchan(proc_root: Path, pid: int) -> str:
    try:
        return (proc_root / str(pid) / 'wchan').read_text(errors='replace').strip()
    except OSError:
        return ''


def _read_children(proc_root: Path, pid: int) -> list[int]:
    children: list[int] = []
    try:
        tasks = list((proc_root / str(pid) / 'task').iterdir())
    except OSError:
        return children
    for task in tasks:
        try:
            children.extend(int(tok) for tok in (task / 'children').read_text(errors='replace').split() if tok.isdigit())
        except OSError:
            continue
    return sorted(set(children))


def _read_stdio_file_bytes(proc_root: Path, pid: int) -> int:
    total = 0
    for fd in ('1', '2'):
        try:
            st = (proc_root / str(pid) / 'fd' / fd).stat()
        except OSError:
            continue
        if (st.st_mode & 0o170000) == 0o100000:
            total += st.st_size
    return total


def _blocked_read_fd(proc_root: Path, pid: int) -> int | None:
    syscalls = READ_SYSCALLS.get(platform.machine())
    if not syscalls:
        return None
    try:
        parts = (proc_root / str(pid) / 'syscall').read_text(errors='replace').split()
        if len(parts) >= 2 and int(parts[0]) in syscalls:
            return int(parts[1], 16)
    except (OSError, ValueError):
        pass
    return None


def _socket_inodes(proc_root: Path, pid: int, fd: int | None = None) -> list[int]:
    fd_dir = proc_root / str(pid) / 'fd'
    if fd is not None:
        entries = [fd_dir / str(fd)]
    else:
        try:
            entries = sorted(fd_dir.iterdir(), key=lambda p: p.name)
        except OSError:
            return []
    inodes: list[int] = []
    for entry in entries:
        try:
            target = os.readlink(entry)
        except OSError:
            continue
        if target.startswith('socket:[') and target.endswith(']') and target[8:-1].isdigit():
            inodes.append(int(target[8:-1]))
    return inodes


def _checkout_root(directory: Path) -> Path:
    path = directory.resolve()
    return next((c for c in (path, *path.parents) if (c / '.git').exists()), path)


def resolve_lane(cwd: Path | str, environ=None) -> str:
    env = os.environ if environ is None else environ
    for key in ('HIRSEL_STALL_LANE', 'HIRSEL_LANE', 'T3_THREAD_ID'):
        if value := env.get(key):
            return value
    return _checkout_root(Path(cwd)).name


class LinuxProbe:
    """Collect process tree, Buck2 daemon, Unix socket, and event-log observations."""

    def __init__(self, root_pid: int, *, cwd: Path | str, mode: str = 'generic',
                 event_log: Path | str | None = None, buck2: Path | str | None = None,
                 expected_service_pid: int | None = None,
                 expected_service_socket: Path | str | None = None,
                 proc_root: Path = Path('/proc'), unix_peer_lookup=None):
        self.root_pid = int(root_pid)
        self.cwd = Path(cwd)
        self.checkout = _checkout_root(self.cwd)
        self.mode = mode
        self.events = EventLogTracker(event_log, buck2=buck2) if event_log is not None else None
        self.expected_service_pid = expected_service_pid
        self.expected_service_socket = Path(expected_service_socket) if expected_service_socket else None
        self.proc_root = Path(proc_root)
        self._unix_peers = unix_peer_lookup or (lambda: unix_stream_peers(self.proc_root))
        self._cpu_highwater: dict[tuple[int, int], int] = {}
        self._prev_cpu_total: int | None = None
        self._prev_output_total: int | None = None
        self._seen_daemon_pid: int | None = None

    def _collect_tree(self):
        children_map, stats, cmdlines = {}, {}, {}
        stack, seen = [self.root_pid], set()
        while stack:
            pid = stack.pop()
            if pid in seen:
                continue
            seen.add(pid)
            info = _read_stat(self.proc_root, pid)
            if info is None or info[1] in ('Z', 'X'):
                continue
            stats[pid] = info
            cmdlines[pid] = _read_cmdline(self.proc_root, pid)
            live_kids = [kid for kid in _read_children(self.proc_root, pid)
                         if (ki := _read_stat(self.proc_root, kid)) is not None and ki[1] not in ('Z', 'X')]
            children_map[pid] = live_kids
            stack.extend(live_kids)
        return children_map, stats, cmdlines

    def _checkout_daemons_and_workers(self) -> tuple[list[int], list[int]]:
        uid, checkout_str, daemons, workers = os.getuid(), str(self.checkout), [], []
        try:
            entries = list(self.proc_root.iterdir())
        except OSError:
            return daemons, workers
        for entry in entries:
            if not entry.name.isdigit():
                continue
            pid = int(entry.name)
            try:
                if entry.stat().st_uid != uid:
                    continue
                cwd = os.readlink(entry / 'cwd')
            except OSError:
                continue
            if cwd != checkout_str and not cwd.startswith(checkout_str + os.sep):
                continue
            info = _read_stat(self.proc_root, pid)
            if info is None or info[1] in ('Z', 'X'):
                continue
            argv = _read_cmdline(self.proc_root, pid)
            if not argv:
                continue
            if any('buck2' in Path(arg).name for arg in argv[:2]) and 'daemon' in argv:
                daemons.append(pid)
            elif Path(argv[0]).name in WORKER_NAMES:
                workers.append(pid)
        return daemons, workers

    def _check_service_loss(self, children_map, stats) -> tuple[AffirmativeLoss | None, bool]:
        if self.expected_service_pid is not None and not (self.proc_root / str(self.expected_service_pid)).exists():
            return AffirmativeLoss('lost_service', f'expected service pid {self.expected_service_pid} exited',
                                   service=str(self.expected_service_pid)), True
        if self.expected_service_socket is not None and not self.expected_service_socket.exists():
            return AffirmativeLoss('lost_service', f'expected service socket {self.expected_service_socket} disappeared',
                                   service=str(self.expected_service_socket)), True
        peers, peers_loaded = None, False
        for pid, kids in children_map.items():
            if kids:
                continue
            wchan = _read_wchan(self.proc_root, pid)
            if wchan not in UNIX_SOCKET_WAIT_WCHANS:
                continue
            fd = _blocked_read_fd(self.proc_root, pid)
            inodes = _socket_inodes(self.proc_root, pid, fd=fd)
            if not inodes:
                continue
            if not peers_loaded:
                peers, peers_loaded = self._unix_peers(), True
            if peers is None:
                return None, False
            connected = [(ino, peers[ino]) for ino in inodes if ino in peers and peers[ino][0] == _UNIX_ESTABLISHED]
            if not connected:
                continue
            peerless = connected[0][0] if (fd is not None and connected[0][1][1] == 0) else (
                connected[0][0] if (fd is None and all(peer == 0 for _, (_, peer) in connected)) else None)
            if peerless is not None:
                return AffirmativeLoss(
                    'lost_service',
                    f'pid {pid} ({stats[pid][0]}) blocked in {wchan} on unix stream socket inode {peerless} with no live peer',
                    worker_pid=pid, socket_inode=peerless,
                ), True
        return None, True

    def _buck2_loss_candidate(self, children_map, cmdlines, daemons, workers) -> AffirmativeLoss | None:
        if daemons:
            self._seen_daemon_pid = daemons[0]
        runner_pid = next((pid for pid, argv in cmdlines.items() if 'internal-test-runner' in argv), None)
        if runner_pid is not None:
            if children_map.get(runner_pid) or workers:
                return None
            wchan = _read_wchan(self.proc_root, runner_pid) or 'unknown'
            if not daemons:
                return AffirmativeLoss(
                    'lost_service',
                    f'buck2 daemon missing for {self.checkout.name} while internal-test-runner pid {runner_pid} ({wchan}) holds 0 children',
                    worker_pid=runner_pid,
                )
            return AffirmativeLoss(
                'missing_expected_worker',
                f'internal-test-runner pid {runner_pid} ({wchan}) has 0 children and no compiler/test worker in {self.checkout.name}; daemon pid {daemons[0]}',
                worker_pid=runner_pid, daemon_pid=daemons[0],
            )
        if self._seen_daemon_pid is not None and not daemons:
            return AffirmativeLoss(
                'lost_service',
                f'buck2 daemon pid {self._seen_daemon_pid} exited while buck2 pid {self.root_pid} still waits',
                daemon_pid=self._seen_daemon_pid,
            )
        return None

    def sample(self, *, now: float | None = None, extra_output_bytes: int = 0) -> Observation:
        now = time.monotonic() if now is None else now
        children_map, stats, cmdlines = self._collect_tree()
        if self.root_pid not in stats:
            return Observation(now, 0, 0, int(extra_output_bytes), 0, 0, loss=None, fresh=False)

        daemons, workers = self._checkout_daemons_and_workers() if self.mode.startswith('buck2') else ([], [])
        for dpid in daemons:
            if dpid not in stats and (info := _read_stat(self.proc_root, dpid)) is not None:
                stats[dpid] = info

        stdio_bytes = 0
        for pid, (_, _, ticks, starttime, _) in stats.items():
            key = (pid, starttime)
            self._cpu_highwater[key] = max(self._cpu_highwater.get(key, 0), ticks)
            if pid in children_map:
                stdio_bytes += _read_stdio_file_bytes(self.proc_root, pid)

        cpu_total = sum(self._cpu_highwater.values())
        output_total = int(extra_output_bytes) + stdio_bytes
        local_progress = (
            (self._prev_cpu_total is not None and cpu_total > self._prev_cpu_total)
            or (self._prev_output_total is not None and output_total > self._prev_output_total)
        )
        self._prev_cpu_total, self._prev_output_total = cpu_total, output_total

        loss, probe_fresh = self._check_service_loss(children_map, stats)
        buck2_candidate = (self._buck2_loss_candidate(children_map, cmdlines, daemons, workers)
                           if loss is None and self.mode.startswith('buck2') else None)

        if self.events is not None:
            log_fresh = self.events.refresh(allow_compressed_decode=(buck2_candidate is not None and not local_progress))
            tool_events, ignored, active_remote = (
                self.events.tool_event_count, self.events.ignored_telemetry_count, self.events.active_remote_actions
            )
        else:
            log_fresh, tool_events, ignored, active_remote = True, 0, 0, 0

        if not probe_fresh:
            return Observation(now, tool_events, ignored, output_total, cpu_total, active_remote, loss=None, fresh=False)
        if loss is None and buck2_candidate is not None:
            if self.events is not None and not log_fresh:
                return Observation(now, tool_events, ignored, output_total, cpu_total, active_remote, loss=None, fresh=False)
            if active_remote == 0:
                loss = buck2_candidate
        return Observation(now, tool_events, ignored, output_total, cpu_total, active_remote, loss=loss, fresh=True)


def emit_signal(signal_record: dict, *, stream=None, environ=None,
                sink_path: Path | str | None = None, sink_dir: Path | str | None = None) -> None:
    env = os.environ if environ is None else environ
    payload = json.dumps(signal_record, sort_keys=True, separators=(',', ':'))
    print(f'{SIGNAL_PREFIX}{payload}', file=sys.stderr if stream is None else stream, flush=True)
    if path_value := (sink_path or env.get('HIRSEL_STALL_SIGNAL_PATH')):
        path = Path(path_value)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('a+', encoding='utf-8') as out:
            fcntl.flock(out, fcntl.LOCK_EX)
            out.write(payload + '\n')
            out.flush()
    if dir_value := (sink_dir or env.get('HIRSEL_STALL_SIGNAL_DIR')):
        directory = Path(dir_value)
        directory.mkdir(parents=True, exist_ok=True)
        safe_lane = ''.join(ch if ch.isalnum() or ch in '._-' else '_' for ch in signal_record['lane'])
        final = directory / f'{safe_lane}-{signal_record["pid"]}-{time.time_ns()}.json'
        temporary = final.with_suffix('.tmp')
        temporary.write_text(payload + '\n', encoding='utf-8')
        temporary.replace(final)


def _num_env(env, key: str, default, parse):
    raw = env.get(key)
    if not raw:
        return default
    try:
        value = parse(raw)
        return value if value > 0 else default
    except ValueError:
        return default


def watch_enabled(environ=None) -> bool:
    env = os.environ if environ is None else environ
    return env.get('HIRSEL_STALL_WATCH', '1') not in ('0', 'false', 'False', 'off', 'none')


class ProcessWatch:
    """Single safe observation/emission driver shared by synchronous and threaded watchers."""

    def __init__(self, pid: int, *, command, cwd: Path | str, wrapper: str, mode: str = 'generic',
                 event_log: Path | str | None = None, buck2: Path | str | None = None,
                 lane: str | None = None, environ=None, poll_seconds: float | None = None,
                 confirm_seconds: float | None = None, confirm_samples: int | None = None,
                 stream=None, on_signal=None, probe=None):
        env = os.environ if environ is None else environ
        self.env, self.stream, self.on_signal = env, stream, on_signal
        self.enabled = watch_enabled(env)
        self.interval = _num_env(env, 'HIRSEL_STALL_POLL_SECONDS', DEFAULT_POLL_SECONDS, float) if poll_seconds is None else poll_seconds
        self.detector = StallDetector(
            lane=lane or resolve_lane(cwd, env), wrapper=wrapper, command=command, cwd=str(cwd), pid=pid,
            confirm_samples=confirm_samples or _num_env(env, 'HIRSEL_STALL_CONFIRM_SAMPLES', DEFAULT_CONFIRM_SAMPLES, int),
            min_confirm_seconds=(_num_env(env, 'HIRSEL_STALL_CONFIRM_SECONDS', DEFAULT_CONFIRM_SECONDS, float)
                                 if confirm_seconds is None else confirm_seconds),
        )
        self.probe = probe if probe is not None else LinuxProbe(
            pid, cwd=cwd, mode=mode, event_log=event_log, buck2=buck2,
            expected_service_pid=_num_env(env, 'HIRSEL_STALL_SERVICE_PID', None, int),
            expected_service_socket=env.get('HIRSEL_STALL_SERVICE_SOCKET') or None,
        )

    @property
    def emitted(self) -> bool:
        return self.detector.emitted

    @property
    def signal(self) -> dict | None:
        return self.detector.signal

    def step(self, *, extra_output_bytes: int = 0) -> dict | None:
        if not self.enabled or self.detector.emitted:
            return None
        try:
            record = self.detector.observe(self.probe.sample(extra_output_bytes=extra_output_bytes))
        except Exception:
            self.detector.reset()
            return None
        if record is not None:
            for callback in (lambda r: emit_signal(r, stream=self.stream, environ=self.env), self.on_signal):
                if callback is not None:
                    try:
                        callback(record)
                    except Exception:
                        pass
        return record


def watch_process(proc: subprocess.Popen, *, output_counter=None, **kwargs) -> WatchResult:
    """Wait for `proc` while running four-factor stall correlation without killing or retrying."""
    watch = ProcessWatch(proc.pid, **kwargs)
    if not watch.enabled:
        return WatchResult(returncode=proc.wait(), signal=None)
    watch.step(extra_output_bytes=output_counter() if output_counter else 0)
    while True:
        try:
            return WatchResult(returncode=proc.wait(timeout=watch.interval), signal=watch.signal)
        except subprocess.TimeoutExpired:
            watch.step(extra_output_bytes=output_counter() if output_counter else 0)


class BackgroundWatcher:
    """In-process watcher for callers that stream a child's stdout in the main thread."""

    def __init__(self, proc: subprocess.Popen, **kwargs):
        self._proc = proc
        self._watch = ProcessWatch(proc.pid, **kwargs)
        self._stop = threading.Event()
        self._lock = threading.Lock()
        self._output_bytes = 0
        self._thread: threading.Thread | None = None

    @property
    def signal(self) -> dict | None:
        return self._watch.signal

    def note_output(self, size: int) -> None:
        if size > 0:
            with self._lock:
                self._output_bytes += size

    def _current_output(self) -> int:
        with self._lock:
            return self._output_bytes

    def _run(self) -> None:
        self._watch.step(extra_output_bytes=self._current_output())
        while not self._stop.wait(self._watch.interval):
            if self._proc.poll() is not None or self._watch.emitted:
                return
            self._watch.step(extra_output_bytes=self._current_output())

    def __enter__(self):
        if self._watch.enabled:
            self._thread = threading.Thread(target=self._run, daemon=True)
            self._thread.start()
        return self

    def __exit__(self, *_exc):
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=2.0)


def run_watched(command, *, wrapper: str, mode: str = 'generic',
                event_log: Path | str | None = None, buck2: Path | str | None = None,
                cwd: Path | str | None = None, env=None, capture_output: bool = False,
                stdout=None, stderr=None, text: bool = False, errors: str | None = None,
                check: bool = False, lane: str | None = None, on_signal=None,
                poll_seconds: float | None = None, confirm_seconds: float | None = None,
                confirm_samples: int | None = None, signal_stream=None,
                popen=None, probe=None, **popen_kwargs) -> tuple[subprocess.CompletedProcess, dict | None]:
    """Run a command like subprocess.run while watching for correlated stalls."""
    if capture_output:
        if stdout is not None or stderr is not None:
            raise ValueError('stdout and stderr arguments may not be used with capture_output')
        stdout, stderr = subprocess.PIPE, subprocess.PIPE

    launcher = subprocess.Popen if popen is None else popen
    proc = launcher(command, cwd=cwd, env=env, stdout=stdout, stderr=stderr, text=text, errors=errors, **popen_kwargs)

    counter_lock, streamed_bytes, collected, readers = threading.Lock(), [0], {}, []

    def _drain(name: str, pipe) -> None:
        chunks = collected.setdefault(name, [])
        try:
            while chunk := pipe.read(4096):
                chunks.append(chunk)
                size = len(chunk.encode('utf-8', errors='replace')) if isinstance(chunk, str) else len(chunk)
                with counter_lock:
                    streamed_bytes[0] += size
        finally:
            pipe.close()

    for name, pipe in (('stdout', proc.stdout), ('stderr', proc.stderr)):
        if pipe is not None:
            thread = threading.Thread(target=_drain, args=(name, pipe), daemon=True)
            thread.start()
            readers.append(thread)

    def _output_total() -> int:
        with counter_lock:
            return streamed_bytes[0]

    result = watch_process(
        proc, command=command, cwd=os.getcwd() if cwd is None else str(cwd), wrapper=wrapper, mode=mode,
        event_log=event_log, buck2=buck2, lane=lane, environ=os.environ if env is None else env,
        poll_seconds=poll_seconds, confirm_seconds=confirm_seconds, confirm_samples=confirm_samples,
        stream=signal_stream, on_signal=on_signal, output_counter=_output_total, probe=probe,
    )
    for reader in readers:
        reader.join()

    empty = '' if text else b''
    out = empty.join(collected['stdout']) if 'stdout' in collected else None
    err = empty.join(collected['stderr']) if 'stderr' in collected else None
    completed = subprocess.CompletedProcess(command, result.returncode, out, err)
    if check and completed.returncode:
        raise subprocess.CalledProcessError(completed.returncode, command, output=out, stderr=err)
    return completed, result.signal
