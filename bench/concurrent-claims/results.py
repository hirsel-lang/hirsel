"""Validate the workload's independent caller and service observations."""

TEXT = {"arm", "path", "mode", "owner_policy", "caller_policy"}
PERCENTILES = ("p50", "p95", "p99", "p999", "max")
FIELDS = TEXT | set("""
    callers ops warmup seed max_keys refuse_at rotations shards owners dedicated
    total_ops first_wins repeats refused errors win_xor win_sum
    min_start_ns max_start_ns min_end_ns max_end_ns span_ns overlap_ok overlap_ns
    service_requests service_replies service_wins service_repeats service_refused
    common_replies common_wins
""".split()) | {f"{kind}_{p}_ns" for kind in ("first", "repeat") for p in PERCENTILES}
CALLER = set("id start finish replies wins common_replies common_wins".split())
SKEW = set("id wave first rep ref xor sum".split())
RESET = set("id ep1_first ep2_first ep2_rep ep2_xor ep2_sum ep2_wave2_first ep2_wave2_rep".split())


def fields(line, schema):
    values = {}
    for pair in line.split()[1:]:
        key, sep, value = pair.partition("=")
        if not sep or not value or key not in schema or key in values:
            raise ValueError(f"invalid or duplicate field {pair}")
        if key not in TEXT:
            if not value.isascii() or not value.isdecimal() or int(value) >= 1 << 64:
                raise ValueError(f"expected unsigned integer for {pair}")
            value = int(value)
        values[key] = value
    if missing := schema - values.keys():
        raise ValueError(f"missing fields {sorted(missing)}")
    return values


def parse_result_line(stdout):
    lines = stdout.strip().splitlines()
    if len(lines) != 1 or not lines[0].startswith("RESULT "):
        raise ValueError("expected exactly one RESULT")
    return fields(lines[0], FIELDS)


def records(stderr, prefix, schema):
    return [fields(line, schema) for line in stderr.splitlines() if line.startswith(prefix + " ")]


def expect(row, **expected):
    for key, value in expected.items():
        if row[key] != value:
            raise ValueError(f"{key}={row[key]} expected {value}")


def validate(row, stderr, *, arm, mode, callers, ops, warmup, seed, max_keys,
             refuse_at, dedicated, owner_policy, caller_policy, scored):
    direct = arm == "rust-atomic"
    if mode == "pressure" and not refuse_at:
        refuse_at = max_keys
    n = 9 * max_keys if mode == "skew" else ops
    expect(row, arm=arm, path="direct" if direct else "owner", mode=mode, callers=callers,
           ops=ops, warmup=warmup, seed=seed, max_keys=max_keys, refuse_at=refuse_at,
           dedicated=int(dedicated), owner_policy=owner_policy, caller_policy=caller_policy,
           shards=1, owners=int(not direct), total_ops=n * callers, errors=0)
    wins = row["first_wins"]
    if not wins or not n or not callers:
        raise ValueError("empty workload or no winners")
    expect(row, total_ops=wins + row["repeats"] + row["refused"], rotations=(wins - 1) // max_keys)
    for service, caller in (("requests", "total_ops"), ("replies", "total_ops"),
                            ("wins", "first_wins"), ("repeats", "repeats"), ("refused", "refused")):
        expect(row, **{f"service_{service}": 0 if direct else row[caller]})

    reports = records(stderr, "CALLER", CALLER)
    if sorted(r["id"] for r in reports) != list(range(callers)):
        raise ValueError("missing or duplicate caller")
    start = min(r["start"] for r in reports)
    finish = max(r["finish"] for r in reports)
    left = max(r["start"] for r in reports)
    right = min(r["finish"] for r in reports)
    expect(row, min_start_ns=start, max_start_ns=left, min_end_ns=right, max_end_ns=finish,
           span_ns=finish - start, overlap_ok=int(left < right), overlap_ns=max(0, right - left),
           common_replies=sum(r["common_replies"] for r in reports),
           common_wins=sum(r["common_wins"] for r in reports), first_wins=sum(r["wins"] for r in reports))
    for r in reports:
        expect(r, replies=n)
        inside = r["common_replies"]
        if (r["finish"] <= r["start"] or inside > n or r["common_wins"] > min(inside, r["wins"])
                or r["wins"] - r["common_wins"] > n - inside
                or (left > right and inside) or (r["finish"] == right >= left and not inside)
                or (r["start"] == left and r["finish"] == right and inside != n)):
            raise ValueError(f"inconsistent caller observations {r}")
    for kind, count in (("first", wins), ("repeat", row["repeats"])):
        lat = [row[f"{kind}_{p}_ns"] for p in PERCENTILES]
        if lat != sorted(lat) or lat[-1] > row["span_ns"] or bool(count) != bool(lat[-1]):
            raise ValueError(f"invalid {kind} latency distribution")
    if scored:
        if not row["overlap_ok"] or row["overlap_ns"] * 5 < row["span_ns"] * 4:
            raise ValueError(f"insufficient common interval {row['overlap_ns']}/{row['span_ns']} ns")
        for r in reports:
            if r["common_replies"] * 5 < n * 4:
                raise ValueError(f"insufficient common replies for caller {r['id']}: {r['common_replies']}/{n}")
        if row["common_wins"] * 5 < wins * 4:
            raise ValueError(f"insufficient common first wins {row['common_wins']}/{wins}")
    return reports


WAIT = {"scans", "hits", "misses", "receives"}


def validate_wait(stats, policy, count):
    hits, misses, receives = stats["hits"], stats["misses"], stats["receives"]
    expect(stats, scans=hits + misses, receives=count - hits)
    if policy == "parked":
        expect(stats, scans=0)
        return
    if policy == "fixed-poll":
        low = 64 * receives
        high = low + 63 * hits
    else:
        # The fastest possible decay is 16, 8, 4, 2, then one probe per wait.
        low = receives + sum((15, 7, 3, 1)[:receives])
        high = 256 * receives + 255 * hits if hits else low
    if not low <= misses <= high:
        raise ValueError(f"invalid {policy} poll misses {stats}")


def wait_counts(row, stderr):
    owners = records(stderr, "OWNER_WAIT", WAIT)
    callers = records(stderr, "CALLER_WAIT", WAIT | {"id"})
    if len(owners) != 1 or sorted(r["id"] for r in callers) != list(range(row["callers"])):
        raise ValueError("missing or duplicate wait report")
    validate_wait(owners[0], row["owner_policy"], row["service_requests"])
    for caller in callers:
        validate_wait(caller, row["caller_policy"], row["total_ops"] // row["callers"])
    return dict(caller_wait_reports=callers,
                **{f"owner_{key}": owners[0][key] for key in sorted(WAIT)},
                **{f"caller_{key}": sum(c[key] for c in callers) for key in sorted(WAIT)})
