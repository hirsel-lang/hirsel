#!/usr/bin/env python3
"""Concurrent first-claim benchmark: build, verify and measure."""
import argparse
from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import shlex
import statistics
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "core/tools"))
from timing_shield import BOARD, REGIMES, hold, in_timing_slice, local_host, scoped_command
from results import RESET, SKEW, WAIT, parse_result_line, records, validate, wait_counts
from service import gated, service_cost

RUST_REVISION = "1163d25ed7fd1151459fc48aa21dac0392a6eb7f"
RUST_SHA256 = {
    "concurrent_claims.rs": "d94838ee3b7b5890b87536a6f7792167911133d8afb717762c4820684ad9d981",
    "workload.rs": "df2d442803cb52fd96161b0e81d50e408d238e1166f88bd399d46c987b50a129",
}

DEFAULT_CALLERS = (1, 2, 4, 8, 16, 32)
DEFAULT_OPS_BY_CALLERS = {1: 20000, 2: 20000, 4: 24000, 8: 48000, 16: 48000, 32: 48000}
MASK64 = 0xFFFFFFFFFFFFFFFF
SHIELD_CPUS = "16,17,18,19"
SHIELD_CPU_COUNT = 4
MEMORY_LIMIT_BYTES = 2 << 30
POLICIES = {"parked": "parked", "fixed": "fixed-poll", "adapt": "adaptive-poll"}


def mix64(x: int) -> int:
    z = (x + 0x9E3779B97F4A7C15) & MASK64
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
    return (z ^ (z >> 31)) & MASK64


def fnv1a(data: bytes, seed: int) -> int:
    h = seed
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & MASK64
    return h


def key_hash1(data: bytes) -> int:
    return fnv1a(data, 0xCBF29CE484222325)


def key_hash2(data: bytes) -> int:
    return fnv1a(data, 0x84222325CBF29CE4)


def rotl64(x: int, k: int) -> int:
    return ((x << k) | (x >> (64 - k))) & MASK64


def make_key(domain: int, epoch_salt: int, a: int, b: int) -> bytes:
    w0 = mix64(domain ^ epoch_salt ^ 0x6B65792F76310001)
    w1 = mix64(a ^ w0)
    w2 = mix64(b ^ w1)
    w3 = mix64(w1 ^ rotl64(w2, 13))
    w4 = mix64(w2 ^ w3 ^ 0x55AA55AA55AA55AA)
    w5 = mix64(w3 ^ w4)
    klen = 24 + (w0 % 25)
    raw = b"".join(w.to_bytes(8, "little") for w in (w1, w2, w3, w4, w5))
    return b"claim/k/" + raw[: klen - 8]


def make_collision_keys(count: int) -> list[bytes]:
    prefix = b"claim/collide/shared-pfx"
    out = []
    for i in range(count):
        group = i // 4
        variant = i % 4
        gb = group.to_bytes(8, "little")
        if variant == 0:
            out.append(prefix + gb)
        elif variant == 1:
            mut = bytearray(gb)
            mut[7] ^= 0x01
            out.append(prefix + bytes(mut))
        elif variant == 2:
            out.append(prefix + gb + b"A")
        else:
            out.append(prefix + gb + b"/tail-ext")
    return out


def make_skew_pool(count: int, epoch_salt: int) -> list[bytes]:
    pool: list[bytes] = []
    nonce = 0
    while len(pool) < count:
        k = make_key(5, epoch_salt, len(pool), nonce)
        h1 = key_hash1(k)
        if (h1 & 15) == 0 and (mix64(h1) & 15) == 0:
            pool.append(k)
        nonce += 1
    return pool


def pool_checksum(keys: list[bytes]) -> tuple[int, int]:
    wx = 0
    ws = 0
    for k in keys:
        wx ^= key_hash1(k)
        ws = (ws + key_hash2(k)) & MASK64
    return wx, ws


def oracle_keys(mode: str, callers: int, ops: int, seed: int) -> set[bytes]:
    epoch_salt = mix64(seed ^ 0x2222222222222222)
    distinct: set[bytes] = set()
    if mode in ("all-new", "shared-keys"):
        lanes = callers if mode == "all-new" else 1
        return {make_key(3, epoch_salt, c, i) for c in range(lanes) for i in range(ops)}
    if mode == "mixed":
        wave_width = max(4, callers)
        for c in range(callers):
            c_mix = ((c + 1) * 0x9E3779B185EBCA87) & MASK64
            c_slot = (c * 0xBF58476D1CE4E5B9) & MASK64
            c_hot = (c * 1315423911) & MASK64
            for i in range(ops):
                r = mix64(seed ^ c_mix ^ ((i * 0xC2B2AE3D27D4EB4F) & MASK64)) % 100
                if r < 35:
                    wave = i // 16
                    slot = (
                        mix64(seed ^ ((wave * 0x94D049BB133111EB) & MASK64) ^ c_slot ^ i)
                        % wave_width
                    )
                    distinct.add(make_key(1, epoch_salt, wave, slot))
                elif r < 65:
                    u = mix64(seed ^ c_hot ^ ((i * 2654435761) & MASK64)) % 100
                    slot = (u % 8) if u < 60 else (8 + (u % 56))
                    distinct.add(make_key(2, epoch_salt, 0, slot))
                else:
                    distinct.add(make_key(3, epoch_salt, c, i))
    elif mode == "collision":
        pool = make_collision_keys(256)
        for c in range(callers):
            for i in range(ops):
                distinct.add(pool[(c * 31 + i) % 256])
    elif mode == "pressure":
        for c in range(callers):
            for i in range(ops):
                if i % 3 == 0:
                    distinct.add(make_key(2, epoch_salt, 0, (i // 3) % 64))
                else:
                    distinct.add(make_key(3, epoch_salt, c, i))
    elif mode == "storm":
        for c in range(callers):
            for i in range(ops):
                slot = mix64(seed ^ ((c * 17) & MASK64) ^ i) % 64
                distinct.add(make_key(1, epoch_salt, 0, slot))
    elif mode == "reset":
        for c in range(callers):
            for i in range(ops):
                distinct.add(make_key(4, epoch_salt, 0, (c * 64 + i) % 512))
    else:
        raise ValueError(f"unknown mode {mode}")
    return distinct


@lru_cache(maxsize=32)
def oracle_summary(mode: str, callers: int, ops: int, seed: int) -> dict:
    keys = oracle_keys(mode, callers, ops, seed)
    win_xor = 0
    win_sum = 0
    for k in keys:
        win_xor ^= key_hash1(k)
        win_sum = (win_sum + key_hash2(k)) & MASK64
    return {
        "total_ops": callers * ops,
        "distinct_keys": len(keys),
        "win_xor": win_xor,
        "win_sum": win_sum,
    }


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run_checked(cmd, **kwargs):
    res = subprocess.run([str(x) for x in cmd], text=True, capture_output=True, **kwargs)
    if res.returncode != 0:
        raise RuntimeError(
            f"exit {res.returncode}: {shlex.join(map(str, cmd))}\nSTDOUT:\n{res.stdout[-3000:]}\nSTDERR:\n{res.stderr[-3000:]}"
        )
    return res


def build_binaries(out: Path, hirsel_bin: Path, hirsel_src: Path, rust_src: Path, store: Path,
                   runtime: Path | None, cc: Path | None, label: str):
    sources = {}
    for name, digest in RUST_SHA256.items():
        path = rust_src if name == "concurrent_claims.rs" else rust_src.with_name(name)
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {RUST_REVISION}")
    out.mkdir(parents=True, exist_ok=True)
    env = os.environ | {"HIRSEL_CACHE_DIR": str(store.parent)}
    llvm_lib = hirsel_bin.resolve().parent / "lib"
    if llvm_lib.is_dir():
        env["LD_LIBRARY_PATH"] = os.pathsep.join(filter(None, [str(llvm_lib), env.get("LD_LIBRARY_PATH")]))

    def build_one(name: str, cores_grant: str, extra: list[str]):
        target = out / name
        cmd = [
            hirsel_bin, "build", package,
            "--backend", "llvm", "--release", "--opt-goal", "speed",
            "--grant", "Stdin", "--grant", "Stdout", "--grant", "Stderr", "--grant", "Tasks", "--grant", "Clock",
            "--grant", cores_grant, "--set", "build.root_limit=1610612736",
            "--store", store, "-o", target, *extra,
        ]
        if runtime is not None:
            cmd += ["--runtime", runtime]
        if cc is not None:
            cmd += ["--cc", cc]
        run_checked(cmd, env=env)
        return target

    with tempfile.TemporaryDirectory(dir=out) as package:
        (Path(package) / "main.hirsel").write_bytes(hirsel_src.read_bytes())
        h_shared = build_one(f"{label}-shared", "Cores=0", [])
        h_ded = build_one(f"{label}-dedicated", "Cores=1", ["--set", "build.workers=3"])

    rust_out = out / "rust-claims"
    with tempfile.TemporaryDirectory() as control:
        for name, data in sources.items():
            (Path(control) / name).write_bytes(data)
        run_checked(["rustc", "--edition=2021", "-C", "opt-level=3", "-C", "codegen-units=1",
                     Path(control) / "concurrent_claims.rs", "-o", rust_out])

    meta = {
        "label": label,
        "git_head": subprocess.check_output(["git", "-C", ROOT, "rev-parse", "HEAD"], text=True).strip(),
        "hirsel_bin": str(hirsel_bin.resolve()),
        "hirsel_src": str(hirsel_src.resolve()),
        "source_sha256": sha256_file(hirsel_src),
        "rust_src": str(rust_src.resolve()),
        "rust_revision": RUST_REVISION,
        "rust_sha256": RUST_SHA256,
        "binaries": {
            "rust": {"path": str(rust_out), "sha256": sha256_file(rust_out)},
            "hirsel_shared": {"path": str(h_shared), "sha256": sha256_file(h_shared)},
            "hirsel_dedicated": {"path": str(h_ded), "sha256": sha256_file(h_ded)},
        },
    }
    (out / f"{label}-manifest.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(json.dumps(meta, indent=2))
    return meta


def check_skew_oracle(row: dict, callers: int, seed: int, max_keys: int, refuse_at: int,
                      stderr: str) -> tuple[bool, str]:
    epoch_salt = mix64(seed ^ 0x2222222222222222)
    pool = make_skew_pool(max_keys * 3, epoch_salt)
    g0_xor, g0_sum = pool_checksum(pool[0:max_keys])
    g1_xor, g1_sum = pool_checksum(pool[max_keys : 2 * max_keys])
    g2_xor, g2_sum = pool_checksum(pool[2 * max_keys : 3 * max_keys])

    skew_rows = records(stderr, "SKEW_CALLER", SKEW)
    if len(skew_rows) != callers * 7:
        return False, f"skew rows {len(skew_rows)} != {callers * 7}"

    by_wave: dict[int, list[dict]] = {}
    for r in skew_rows:
        by_wave.setdefault(r["wave"], []).append(r)

    if refuse_at == 0:
        expected_rotations = 3
        expected = [
            (max_keys, (callers - 1) * max_keys, 0, g0_xor, g0_sum),
            (0, callers * max_keys, 0, 0, 0),
            (max_keys, (callers - 1) * max_keys, 0, g1_xor, g1_sum),
            (0, callers * 2 * max_keys, 0, 0, 0),
            (max_keys, (callers - 1) * max_keys, 0, g2_xor, g2_sum),
            (0, callers * 2 * max_keys, 0, 0, 0),
            (max_keys, (callers - 1) * max_keys, 0, g0_xor, g0_sum),
        ]
    elif refuse_at == max_keys:
        expected_rotations = 0
        expected = [
            (max_keys, (callers - 1) * max_keys, 0, g0_xor, g0_sum),
            (0, callers * max_keys, 0, 0, 0),
            (0, 0, callers * max_keys, 0, 0),
            (0, callers * max_keys, callers * max_keys, 0, 0),
            (0, 0, callers * max_keys, 0, 0),
            (0, 0, callers * 2 * max_keys, 0, 0),
            (0, callers * max_keys, 0, 0, 0),
        ]
    else:
        return False, f"unsupported skew refuse_at={refuse_at} for max_keys={max_keys}"

    for wave, (ef, er, eref, ex, es) in enumerate(expected):
        wrows = by_wave.get(wave, [])
        if sorted(r["id"] for r in wrows) != list(range(callers)) or any(
            r["first"] + r["rep"] + r["ref"] != (ef + er + eref) // callers for r in wrows
        ):
            return False, f"wave {wave} rows {len(wrows)} != {callers}"
        wf = sum(r["first"] for r in wrows)
        wr = sum(r["rep"] for r in wrows)
        wref = sum(r["ref"] for r in wrows)
        wx = 0
        ws = 0
        for r in wrows:
            wx ^= r["xor"]
            ws = (ws + r["sum"]) & MASK64
        if (wf, wr, wref, wx, ws) != (ef, er, eref, ex, es):
            return (
                False,
                f"wave {wave} got=({wf},{wr},{wref},{wx},{ws}) exp=({ef},{er},{eref},{ex},{es})",
            )

    wx = 0
    for *_, x, _ in expected:
        wx ^= x
    if row["win_xor"] != wx or row["win_sum"] != sum(e[4] for e in expected) & MASK64:
        return False, "skew winner checksum mismatch"
    for i, key in enumerate(("first_wins", "repeats", "refused")):
        if row[key] != sum(e[i] for e in expected):
            return False, f"skew {key} mismatch"
    if row.get("rotations") != expected_rotations:
        return False, f"rotations {row.get('rotations')} != {expected_rotations}"
    expected_total = callers * 9 * max_keys
    if row["total_ops"] != expected_total:
        return False, f"skew total_ops {row['total_ops']} != {expected_total}"
    return True, "ok"


def check_oracle(row: dict, mode: str, callers: int, ops: int, seed: int, max_keys: int,
                 refuse_at: int = 0, stderr: str = "") -> tuple[bool, str]:
    if row["errors"] != 0:
        return False, f"errors={row['errors']}"
    if mode == "skew":
        return check_skew_oracle(row, callers, seed, max_keys, refuse_at, stderr)

    exp = oracle_summary(mode, callers, ops, seed)
    if row["total_ops"] != exp["total_ops"]:
        return False, f"total_ops {row['total_ops']} != {exp['total_ops']}"
    if mode == "pressure":
        eff_refuse = refuse_at if refuse_at > 0 else max_keys
        if row["refused"] <= 0:
            return False, f"expected refused > 0, got {row['refused']}"
        if row["repeats"] <= 0:
            return False, f"expected repeats > 0 under pressure, got {row['repeats']}"
        if row["first_wins"] != eff_refuse:
            return False, f"first_wins {row['first_wins']} != refuse_at {eff_refuse}"
        if eff_refuse <= max_keys and row.get("rotations", 0) != 0:
            return False, f"refusal before rollover rotated: rotations={row.get('rotations')}"
        if row["first_wins"] + row["repeats"] + row["refused"] != exp["total_ops"]:
            return False, "conservation mismatch under pressure"
        return True, "ok"

    if row["refused"] != 0:
        return False, f"unexpected refused={row['refused']}"
    if exp["distinct_keys"] > max_keys and mode == "reset":
        return False, "reset requires a window large enough to retain the replay"
    if exp["distinct_keys"] > max_keys and refuse_at == 0:
        if row["first_wins"] < exp["distinct_keys"]:
            return False, f"rotating first_wins {row['first_wins']} < distinct {exp['distinct_keys']}"
        if row["first_wins"] + row["repeats"] != exp["total_ops"]:
            return False, "rotating conservation mismatch"
        if row.get("rotations", 0) < 1:
            return False, f"expected rotations >= 1, got {row.get('rotations')}"
        return True, "ok"

    if row.get("rotations", 0) != 0:
        return False, f"unexpected rotations={row.get('rotations')}"
    if row["first_wins"] != exp["distinct_keys"]:
        return False, f"first_wins {row['first_wins']} != distinct {exp['distinct_keys']}"
    if row["repeats"] != exp["total_ops"] - exp["distinct_keys"]:
        return False, f"repeats {row['repeats']} != expected {exp['total_ops'] - exp['distinct_keys']}"
    if row["win_xor"] != exp["win_xor"] or row["win_sum"] != exp["win_sum"]:
        return False, f"winner checksum mismatch got=({row['win_xor']},{row['win_sum']}) exp=({exp['win_xor']},{exp['win_sum']})"

    if mode == "reset":
        reset_rows = records(stderr, "RESET_CALLER", RESET)
        if sorted(r["id"] for r in reset_rows) != list(range(callers)) or any(
            r["ep2_first"] + r["ep2_rep"] != ops or r["ep2_wave2_rep"] != ops for r in reset_rows
        ) or sum(r["ep1_first"] for r in reset_rows) != row["first_wins"]:
            return False, f"reset stderr rows {len(reset_rows)} != callers {callers}"
        ep2_first = sum(r["ep2_first"] for r in reset_rows)
        ep2_rep = sum(r["ep2_rep"] for r in reset_rows)
        ep2_xor = 0
        ep2_sum = 0
        for r in reset_rows:
            ep2_xor ^= r["ep2_xor"]
            ep2_sum = (ep2_sum + r["ep2_sum"]) & MASK64
        w2_first = sum(r["ep2_wave2_first"] for r in reset_rows)
        w2_rep = sum(r["ep2_wave2_rep"] for r in reset_rows)
        if ep2_first != exp["distinct_keys"] or ep2_rep != exp["total_ops"] - exp["distinct_keys"]:
            return False, f"epoch2 mismatch first={ep2_first} rep={ep2_rep}"
        if ep2_xor != exp["win_xor"] or ep2_sum != exp["win_sum"]:
            return False, "epoch2 winner checksum mismatch"
        if w2_first != 0 or w2_rep != exp["total_ops"]:
            return False, f"epoch2 wave2 mismatch first={w2_first} rep={w2_rep}"
    return True, "ok"


def arm_command(bins: Path, arm: str, *, mode: str, callers: int, ops: int, warmup: int,
                seed: int, max_keys: int, refuse_at: int, dedicated: bool,
                owner_policy: str, caller_policy: str, hirsel_label: str) -> list[str]:
    common = [
        "--mode", mode, "--callers", str(callers), "--ops", str(ops), "--warmup", str(warmup),
        "--seed", str(seed), "--max-keys", str(max_keys), "--refuse-at", str(refuse_at),
        "--owner-policy", owner_policy, "--caller-policy", caller_policy,
    ]
    if arm.startswith("rust-"):
        sub = arm.removeprefix("rust-")
        cmd = [str(bins / "rust-claims"), "--arm", sub, "--shards", "1",
               "--dedicated-owner", "1" if dedicated else "0", *common]
        if dedicated:
            cmd += ["--owner-cpu", "16", "--caller-cpus", "17,18,19"]
        return cmd
    binary = bins / (f"{hirsel_label}-dedicated" if dedicated else f"{hirsel_label}-shared")
    return [str(binary), "--dedicated-owner", "1" if dedicated else "0", *common]


def run_verify(bins: Path, hirsel_label: str, seed: int, only_hirsel: bool = False) -> int:
    suite = [
        ("mixed", 8, 1000, 100, 131072, 0),
        ("mixed", 8, 1000, 100, 512, 0),
        ("collision", 8, 512, 64, 131072, 0),
        ("pressure", 8, 600, 64, 512, 512),
        ("pressure", 8, 600, 64, 512, 256),
        ("storm", 32, 200, 32, 131072, 0),
        ("reset", 8, 256, 32, 131072, 0),
        ("skew", 1, 256, 32, 16, 0),
        ("skew", 8, 256, 32, 16, 0),
        ("skew", 8, 256, 32, 16, 16),
    ]
    configs = [
        ("rust-atomic", False, "parked", "parked"),
        ("rust-owner", False, "parked", "parked"),
        ("rust-owner", True, "parked", "parked"),
        ("rust-owner", False, "fixed-poll", "adaptive-poll"),
        *(("hirsel", dedicated, owner, caller)
          for dedicated in (False, True) for owner in POLICIES.values() for caller in POLICIES.values()),
    ]
    if only_hirsel:
        configs = [c for c in configs if c[0] == "hirsel"]
    failures = 0
    for arm, dedicated, opol, cpol in configs:
        native = [(mode, 32, 256, 32, 131072, 0) for mode in ("all-new", "shared-keys")]
        for mode, callers, ops, warmup, max_keys, refuse_at in suite + (native if arm == "hirsel" else []):
            cmd = arm_command(
                bins, arm, mode=mode, callers=callers, ops=ops, warmup=warmup, seed=seed,
                max_keys=max_keys, refuse_at=refuse_at, dedicated=dedicated,
                owner_policy=opol, caller_policy=cpol, hirsel_label=hirsel_label,
            )
            full_cmd = ["taskset", "-c", SHIELD_CPUS, *cmd]
            if arm == "hirsel":
                res, gate = gated(full_cmd, cmd[0])
                res.check_returncode()
            else:
                res = run_checked(full_cmd)
            row = parse_result_line(res.stdout)
            validate(row, res.stderr, arm=arm, mode=mode, callers=callers, ops=ops, warmup=warmup,
                     seed=seed, max_keys=max_keys, refuse_at=refuse_at, dedicated=dedicated,
                     owner_policy=opol, caller_policy=cpol, scored=False)
            if arm == "hirsel":
                wait_counts(row, res.stderr)
                service_cost(row, gate, SHIELD_CPU_COUNT)
            ok, msg = check_oracle(
                row, mode, callers, ops, seed, max_keys, refuse_at=refuse_at, stderr=res.stderr,
            )
            tag = "PASS" if ok else "FAIL"
            print(
                f"{tag} arm={arm} ded={int(dedicated)} {opol}/{cpol} "
                f"mode={mode} C={callers} W={max_keys} ref_at={refuse_at} "
                f"wins={row['first_wins']} rep={row['repeats']} ref={row['refused']} "
                f"rot={row.get('rotations', 0)} ov={row['overlap_ok']} ({msg})",
                flush=True,
            )
            if not ok:
                failures += 1
    print(f"verify: {failures} failures")
    return 1 if failures else 0


def parse_perf_csv(path: Path) -> dict:
    out = {}
    for line in path.read_text().splitlines():
        parts = line.split(";")
        if len(parts) >= 3 and parts[0].strip().isdigit():
            out[parts[2].strip()] = int(parts[0].strip())
    return out


def measure_one(cmd: list[str], work: Path, **spec) -> dict:
    work.mkdir(parents=True, exist_ok=True)
    perf_csv = work / "perf.csv"
    time_txt = work / "time.txt"
    wrapped = [
        "perf", "stat", "-x", ";", "-e", "instructions:u,cycles:u,duration_time", "-o", str(perf_csv),
        "--", "/usr/bin/time", "-f", "%U %S %M", "-o", str(time_txt),
        *cmd,
    ]
    if not local_host() or not in_timing_slice():
        raise RuntimeError("measurement requires the timing shield")
    launch = scoped_command(
        ["taskset", "-c", SHIELD_CPUS, sys.executable, str(HERE / "cell.py"), *wrapped],
        memory_bytes=MEMORY_LIMIT_BYTES, runtime_seconds=120,
    )
    env = os.environ | {"HIRSEL_MEMORY_LIMIT": "2G", "LC_ALL": "C"}
    if spec["arm"] == "hirsel":
        res, gate = gated(launch, cmd[0], env=env)
        (work / "service.json").write_text(json.dumps(gate) + "\n")
    else:
        res = subprocess.run(launch, env=env, text=True, capture_output=True)
    (work / "stdout").write_text(res.stdout)
    (work / "stderr").write_text(res.stderr)
    res.check_returncode()
    row = parse_result_line(res.stdout)
    row["caller_reports"] = validate(row, res.stderr, scored=True, **spec)
    ok, msg = check_oracle(row, spec["mode"], spec["callers"], spec["ops"], spec["seed"],
                           spec["max_keys"], spec["refuse_at"], res.stderr)
    if not ok:
        raise ValueError(msg)
    perf = parse_perf_csv(perf_csv)
    if any(perf.get(k, 0) <= 0 for k in ("instructions:u", "cycles:u", "duration_time")):
        raise ValueError(f"incomplete process counters {perf}")
    user, system, rss = time_txt.read_text().split()
    user_s, sys_s, rss_kib = float(user), float(system), int(rss)
    if not (0 <= user_s < float("inf") and 0 <= sys_s < float("inf") and rss_kib > 0):
        raise ValueError("invalid process time or peak RSS")
    process_cpu_total_s = user_s + sys_s
    span_s = row["span_ns"] / 1e9
    row.update(
        cpus=SHIELD_CPUS,
        cpu_count=SHIELD_CPU_COUNT,
        oversubscribed=(row["callers"] + row["owners"] > SHIELD_CPU_COUNT),
        overlap_ratio=row["overlap_ns"] / row["span_ns"],
        throughput_ops_s=row["total_ops"] / span_s,
        wins_per_s=row["first_wins"] / span_s,
        process_cpu_user_s=user_s,
        process_cpu_sys_s=sys_s,
        process_cpu_total_s=process_cpu_total_s,
        process_cpu_us_per_op=process_cpu_total_s * 1e6 / row["total_ops"],
        process_cpu_us_per_win=process_cpu_total_s * 1e6 / row["first_wins"],
        process_instructions_u=perf["instructions:u"],
        process_cycles_u=perf["cycles:u"],
        process_duration_ns=perf["duration_time"],
        process_max_rss_kib=rss_kib,
    )
    row["refusal_rate"] = row["refused"] / row["total_ops"]
    row["common_reply_fraction_min"] = min(r["common_replies"] / r["replies"] for r in row["caller_reports"])
    row["common_win_fraction"] = row["common_wins"] / row["first_wins"]
    if spec["arm"] == "hirsel":
        row.update(wait_counts(row, res.stderr))
        row.update(service_cost(row, gate, SHIELD_CPU_COUNT))
    return row


def summarize_group(samples: list[dict], repeats: int) -> dict:
    if (not samples or sorted(s["repeat"] for s in samples) != list(range(1, repeats + 1))
            or not all(s["oracle_ok"] and s["overlap_ok"] for s in samples)):
        raise ValueError("incomplete or invalid repeat group")

    def med(key):
        vals = [s[key] for s in samples]
        return statistics.median(vals)

    def cv(key):
        vals = [float(s[key]) for s in samples]
        if len(vals) < 2:
            return 0.0
        m = statistics.mean(vals)
        return (statistics.stdev(vals) / m * 100.0) if m > 0 else 0.0

    first = samples[0]
    service = {}
    if first["arm"] == "hirsel":
        service = {key: med(key) for key in ("service_cpu_us_per_win", "service_cpu_ns", "service_wall_ns")}
        service.update({f"{role}_{key}": med(f"{role}_{key}")
                        for role in ("owner", "caller") for key in sorted(WAIT)})
    return {
        **service,
        "refusal_rate": med("refusal_rate"),
        "common_reply_fraction_min": min(s["common_reply_fraction_min"] for s in samples),
        "common_win_fraction_min": min(s["common_win_fraction"] for s in samples),
        "arm": first["arm"],
        "path": first["path"],
        "common_replies_min": min(s["common_replies"] for s in samples),
        "common_wins_min": min(s["common_wins"] for s in samples),
        "overlap_ratio_min": min(s["overlap_ratio"] for s in samples),
        "service_requests": int(med("service_requests")),
        "service_replies": int(med("service_replies")),
        "rotations": int(med("rotations")),
        "label": first.get("arm_label", first["arm"]),
        "regime": first["regime"],
        "callers": first["callers"],
        "ops": first["ops"],
        "shards": first["shards"],
        "owners": first["owners"],
        "dedicated": first["dedicated"],
        "owner_policy": first["owner_policy"],
        "caller_policy": first["caller_policy"],
        "cpus": first["cpus"],
        "cpu_count": first["cpu_count"],
        "oversubscribed": first["oversubscribed"],
        "repeats_n": len(samples),
        "oracle_all_ok": all(s["oracle_ok"] for s in samples),
        "overlap_all_ok": all(s["overlap_ok"] == 1 for s in samples),
        "overlap_ratio_med": round(med("overlap_ratio"), 4),
        "first_wins": int(med("first_wins")),
        "repeats": int(med("repeats")),
        "refused": int(med("refused")),
        "errors": sum(s["errors"] for s in samples),
        "throughput_ops_s": round(med("throughput_ops_s"), 1),
        "throughput_cv_pct": round(cv("throughput_ops_s"), 2),
        "wins_per_s": round(med("wins_per_s"), 1),
        "first_p50_ns": int(med("first_p50_ns")),
        "first_p95_ns": int(med("first_p95_ns")),
        "first_p99_ns": int(med("first_p99_ns")),
        "first_p999_ns": int(med("first_p999_ns")),
        "first_max_ns": int(med("first_max_ns")),
        "repeat_p50_ns": int(med("repeat_p50_ns")),
        "repeat_p95_ns": int(med("repeat_p95_ns")),
        "repeat_p99_ns": int(med("repeat_p99_ns")),
        "repeat_p999_ns": int(med("repeat_p999_ns")),
        "repeat_max_ns": int(med("repeat_max_ns")),
        "process_cpu_us_per_op": round(med("process_cpu_us_per_op"), 3),
        "process_cpu_us_per_win": round(med("process_cpu_us_per_win"), 3),
        "process_instructions_u": int(med("process_instructions_u")),
        "process_cycles_u": int(med("process_cycles_u")),
        "process_max_rss_kib": int(med("process_max_rss_kib")),
    }


def run_measure(args) -> int:
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    callers_list = args.callers or list(DEFAULT_CALLERS)
    raw_rows = []

    if args.regime == "shared":
        arm_specs = [
            ("rust-atomic", "rust-atomic", False, "parked", "parked"),
            ("rust-owner", "rust-owner", False, args.owner_policy, args.caller_policy),
            ("hirsel", args.hirsel_label, False, args.owner_policy, args.caller_policy),
        ]
    elif args.regime == "dedicated":
        arm_specs = [
            ("rust-atomic", "rust-atomic", False, "parked", "parked"),
            ("rust-owner", "rust-owner-ded", True, args.owner_policy, args.caller_policy),
            ("hirsel", f"{args.hirsel_label}-ded", True, args.owner_policy, args.caller_policy),
        ]
    elif args.regime == "policies":
        arm_specs = [
            ("hirsel", f"{args.hirsel_label}-{o}/{c}", args.dedicated, owner, caller)
            for o, owner in POLICIES.items() for c, caller in POLICIES.items()
        ]
    elif args.regime == "compare":
        arm_specs = [
            ("hirsel-a", args.label_a, args.dedicated, args.owner_policy, args.caller_policy),
            ("hirsel-b", args.label_b, args.dedicated, args.owner_policy, args.caller_policy),
        ]
    else:
        raise ValueError(f"unknown regime {args.regime}")

    if args.only_arms:
        wanted = set(args.only_arms)
        if wanted - {name for s in arm_specs for name in s[:2]}:
            raise ValueError("unknown requested arm")
        arm_specs = [s for s in arm_specs if s[0] in wanted or s[1] in wanted]

    if not arm_specs or len({s[1] for s in arm_specs}) != len(arm_specs):
        raise ValueError("expected distinct, nonempty arm labels")
    if args.mode in ("all-new", "shared-keys") and any(s[0].startswith("rust-") for s in arm_specs):
        raise ValueError("frozen controls lack this mode; select --only-arms hirsel")
    if len(set(callers_list)) != len(callers_list) or min(callers_list) <= 0 or args.repeats <= 0:
        raise ValueError("invalid callers or repeats")
    if args.max_keys <= 0 or args.warmup < 0 or (args.ops is not None and args.ops <= 0):
        raise ValueError("invalid window, warmup or operation count")
    for callers in callers_list:
        ops = args.ops or DEFAULT_OPS_BY_CALLERS.get(callers, 48000)
        if args.mode != "skew":
            oracle_summary(args.mode, callers, ops, args.seed)
        with hold(REGIMES, BOARD, memory_bytes=MEMORY_LIMIT_BYTES):
            for rep in range(1, args.repeats + 1):
                order = arm_specs if rep % 2 else reversed(arm_specs)
                for kind, label, dedicated, opol, cpol in order:
                    arm = "hirsel" if kind.startswith("hirsel") else kind
                    h_label = label if args.regime == "compare" else args.hirsel_label
                    spec = dict(arm=arm, mode=args.mode, callers=callers, ops=ops, warmup=args.warmup,
                                seed=args.seed, max_keys=args.max_keys, refuse_at=args.refuse_at,
                                dedicated=dedicated, owner_policy=opol, caller_policy=cpol)
                    cmd = arm_command(args.bins.resolve(), hirsel_label=h_label, **spec)
                    work = out / f"{label}-c{callers}-r{rep}"
                    try:
                        row = measure_one(cmd, work, **spec)
                    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
                        raw_rows.append(dict(**spec, arm_label=label, repeat=rep, regime=args.regime,
                                             oracle_ok=False, failure=str(error), command=cmd))
                        (out / "raw.json").write_text(json.dumps(raw_rows, indent=2) + "\n")
                        print(f"REJECT {work}: {error}", file=sys.stderr)
                        return 1
                    row.update(arm_label=label, regime=args.regime, repeat=rep, oracle_ok=True)
                    raw_rows.append(row)
                    (out / "raw.json").write_text(json.dumps(raw_rows, indent=2) + "\n")
                    print(f"validated {label} C={callers} r={rep}", flush=True)

    grouped: dict[tuple, list[dict]] = {}
    for r in raw_rows:
        key = (r["arm_label"], r["callers"], r["owner_policy"], r["caller_policy"], r["dedicated"], r["shards"])
        grouped.setdefault(key, []).append(r)
    summaries = [summarize_group(v, args.repeats) for v in grouped.values()]
    (out / "summary.json").write_text(json.dumps(summaries, indent=2) + "\n")

    print("\n| Arm (path) | C | Over | OvOK | OvRatio | Ops/s | CV% | 1st p50/p99/p999/max (ns) | Rep p50/p99/p999/max (ns) | Service CPU us/win | Owner/caller misses | Refused | Process CPU us/win | Process insns | Process cycles |")
    print("|---|---:|:---:|:---:|---:|---:|---:|---|---|---:|---:|---:|---:|---:|---:|")
    for s in summaries:
        cpu = f"{s['service_cpu_us_per_win']:.3f}" if "service_cpu_us_per_win" in s else "–"
        misses = f"{s['owner_misses']}/{s['caller_misses']}" if "owner_misses" in s else "–"
        print(
            f"| {s['label']} ({s['path']}) | {s['callers']} | {'Y' if s['oversubscribed'] else 'N'} | "
            f"{'Y' if s['overlap_all_ok'] else 'N'} | {s['overlap_ratio_med']:.3f} | "
            f"{s['throughput_ops_s']:,.0f} | {s['throughput_cv_pct']:.1f} | "
            f"{s['first_p50_ns']}/{s['first_p99_ns']}/{s['first_p999_ns']}/{s['first_max_ns']} | "
            f"{s['repeat_p50_ns']}/{s['repeat_p99_ns']}/{s['repeat_p999_ns']}/{s['repeat_max_ns']} | "
            f"{cpu} | {misses} | {s['refused']} | {s['process_cpu_us_per_win']:.2f} | {s['process_instructions_u']:,} | {s['process_cycles_u']:,} |"
        )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_build = sub.add_parser("build")
    p_build.add_argument("--out", type=Path, required=True)
    p_build.add_argument("--hirsel", type=Path, required=True)
    p_build.add_argument("--hirsel-src", type=Path, default=HERE / "hirsel/main.hirsel")
    p_build.add_argument("--rust-src", type=Path, required=True, help="frozen concurrent_claims.rs beside workload.rs")
    p_build.add_argument("--store", type=Path, default=Path.home() / ".cache/hirsel/store")
    p_build.add_argument("--runtime", type=Path)
    p_build.add_argument("--cc", type=Path)
    p_build.add_argument("--label", default="hirsel-base")

    p_ver = sub.add_parser("verify")
    p_ver.add_argument("--bins", type=Path, required=True)
    p_ver.add_argument("--hirsel-label", default="hirsel-base")
    p_ver.add_argument("--seed", type=int, default=101)
    p_ver.add_argument("--only-hirsel", action="store_true")

    p_meas = sub.add_parser("measure")
    p_meas.add_argument("--bins", type=Path, required=True)
    p_meas.add_argument("--out", type=Path, required=True)
    p_meas.add_argument("--regime", choices=["shared", "dedicated", "policies", "compare"], default="shared")
    p_meas.add_argument("--mode", default="mixed", choices=["mixed", "collision", "pressure", "storm", "reset", "skew", "all-new", "shared-keys"])
    p_meas.add_argument("--callers", nargs="+", type=int)
    p_meas.add_argument("--ops", type=int)
    p_meas.add_argument("--warmup", type=int, default=500)
    p_meas.add_argument("--seed", type=int, default=42)
    p_meas.add_argument("--max-keys", type=int, default=1048576)
    p_meas.add_argument("--refuse-at", type=int, default=0)
    p_meas.add_argument("--repeats", type=int, default=5)
    p_meas.add_argument("--hirsel-label", default="hirsel-base")
    p_meas.add_argument("--owner-policy", default="parked", choices=["parked", "fixed-poll", "adaptive-poll"])
    p_meas.add_argument("--caller-policy", default="parked", choices=["parked", "fixed-poll", "adaptive-poll"])
    p_meas.add_argument("--dedicated", action="store_true")
    p_meas.add_argument("--only-arms", nargs="+")
    p_meas.add_argument("--label-a", default="hirsel-base")
    p_meas.add_argument("--label-b", default="hirsel-cand")

    args = parser.parse_args()
    if args.cmd == "build":
        build_binaries(
            args.out.resolve(), args.hirsel, args.hirsel_src, args.rust_src,
            args.store, args.runtime, args.cc, args.label,
        )
        return 0
    if args.cmd == "verify":
        return run_verify(args.bins.resolve(), args.hirsel_label, args.seed, args.only_hirsel)
    return run_measure(args)


if __name__ == "__main__":
    raise SystemExit(main())
