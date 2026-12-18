"""Project Fleet law stdout into TraceFleet rows, without supplying missing events."""

import argparse
import json
from pathlib import Path
import re


def number(value):
    if not re.fullmatch(r"0|[1-9][0-9]*", value) or int(value) >= 2**64:
        raise ValueError(f"invalid u64 {value!r}")
    return int(value)


def clock(ns):
    # TLC integers are signed 32-bit. Keep the subsecond remainder exact.
    return list(divmod(number(ns), 10**9))


def pair(value):
    high, low = value.split("/")
    return [str(number(high)), str(number(low))]


def leg(value):
    if value == "[]":
        return []
    dependency = r"(?:unknown|(?:Overlay|Relay)\([0-9]+\))"
    if not re.fullmatch(rf"\[{dependency}(?:\+{dependency})*\]", value):
        raise ValueError(f"invalid history {value!r}")
    return value[1:-1].split("+")


def fields(words, names):
    pairs = [word.split("=", 1) for word in words]
    if [key for key, _ in pairs] != names.split():
        raise ValueError(f"expected {names}, got {words}")
    return [value for _, value in pairs]


def observation(line):
    tag, *args = line.split()
    if tag == "Challenge":
        serial = number(args.pop(0))
        if args[1].startswith("retry="):
            start, retry, receipt, expiry = fields(args, "first retry receipt expiry")
            return tag, [serial, clock(start), clock(retry), clock(receipt)], [], clock(expiry)
        start, receipt, epoch, revision, expiry = fields(args, "first receipt epoch revision expiry")
        return tag, [serial, clock(start), clock(receipt), number(epoch), number(revision)], [], clock(expiry)
    if tag == "Expired":
        deadline, missing = fields(args[1:], "deadline unanswered")
        return tag, [number(args[0]), number(missing)], [], clock(deadline)
    if tag == "Sample":
        boot, mono, until = fields(args, "boot mono deadline_or_zero")
        return tag, [clock(boot), clock(mono)], [], clock(until)
    if tag == "Control":
        at, = fields(args, "at")
        return tag, clock(at), [], []
    if tag == "SharedWriter":
        gap, trip = fields(args, "gap trip")
        return tag, clock(gap), [], trip
    if tag == "Digest":
        alias, digest = fields(args, "alias sha256")
        if not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError("incomplete digest")
        return tag, number(alias), [], digest
    if tag == "BatchResult":
        epoch, snap, challenge, alias = fields(args[:4], "epoch snapshot challenge digest_alias")
        if len(args) == 7:
            result, barrier, signed = fields(args[4:], "decision durability signatures")
        else:
            result, signed = fields(args[4:], "decision signatures")
            barrier = "Unobserved"
        return tag, list(map(number, [epoch, snap, challenge, alias])), [number(signed)], [result, barrier]
    if tag == "Recovered":
        place, outbox, attempt = map(number, fields(args, "place outbox attempt"))
        return tag, place, [[outbox, attempt]], []
    if tag == "Latch":
        boot, healthy, frozen = fields(args, "boot healthy frozen")
        return tag, clock(boot), [], [number(healthy), frozen]
    if tag == "TenureChanged":
        store, place, epoch, holder = fields(args[:4], "store place epoch holder")
        restored = fields(args[4:], "recovered" if args[4:] else "")
        return tag, [pair(store), number(place)], [], [number(epoch), pair(holder), list(map(number, restored))]
    if tag == "Lost":
        durable, = fields(args[1:], "durable")
        return tag, number(args[0]), [], number(durable)
    if tag.startswith("permit="):
        return "Refusals", [], fields([tag, *args], "permit source"), []
    if tag == "fresh-positive":
        suspect, healthy, frozen = fields(args, "suspect healthy_windows latched")
        return tag, [], [], [number(suspect), number(healthy), frozen]
    if tag in {"shared", "reroute", "gap", "independent"}:
        if args[0] == "ProbeResult":
            _, epoch, window, target, witness, verdict, first, second = args
            return "ProbeResult", [tag, number(epoch), number(window), pair(target), pair(witness),
                                   verdict, leg(first), leg(second)], [], []
        return "Assessment", tag, [], list(map(number, fields(args, "eligible suspect unknown unsafe")))
    raise ValueError(f"unknown observation {line!r}")


def project(path, seed):
    for index, line in enumerate(path.read_text().splitlines()):
        tag, value, actions, state = observation(line)
        yield dict(seed=seed, index=index, event=dict(tag=tag, value=value), actions=actions, state=state)


CAPTURES = {
    "topology_sim/fleet_renewal_under_repeated_stalls": ("renewals", 31),
    "topology_sim/fleet_control_stalls": ("control-stall", 32),
    "laws/disruption_transit_history": ("transit", 33),
    "fleet_control/fleet_latch_and_outbox_survive_election": ("takeover", 34),
    "laws/fleet_recovery_fences_the_source": ("tenure", 35),
}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("outputs", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    for law, (name, seed) in CAPTURES.items():
        rows = project(args.outputs / "hirsel.ai/fleet@1" / f"{law}.stdout", seed)
        data = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in rows)
        (args.destination / f"{name}.ndjson").write_text(data)
