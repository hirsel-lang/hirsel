"""Offline maintainer check for the Tower vectors and native execution receipts."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys

PIN = "df06d70dbea345facbffb5881fe8647f53bf424d"
UPSTREAM = {
    "tower/src/balance/p2c/test.rs": "7aba600846e0379d2f3c8258f7742153e06fd76007bf0091b0a0db0f43a3294a",
    "tower/src/load/peak_ewma.rs": "24a5e76918466916009a981393383835bdf51081199705529e35a3f2c773222e",
    "tower-test/LICENSE": "4249c8e6c5ebb85f97c77e6457c6fafc1066406eb8f1ef61e796fbdc5ff18482",
    "tower/LICENSE": "4249c8e6c5ebb85f97c77e6457c6fafc1066406eb8f1ef61e796fbdc5ff18482",
}
FIXTURES = {
    "script.hirsel": "91df8138f5a68a5674d15ff98252f98b388b32043b399f061defb70e92f939e5",
    "tower.hirsel": "f9b1ab40b87fe8b4f43ed40dc39836911bb82c0caad5d0199f459571a34b40a2",
    "selection.hirsel": "91c1822923e9b3693da72af1fb3f6256a4de854208ae6a99475299619b7395d4",
    "LICENSE-Tokio": "253cd04c6714889df2d32f3f64d669179a1c95c76ac43c40882c52eb06bc3552",
    "LICENSE-Tower": UPSTREAM["tower/LICENSE"],
}
PREFIX = "local/compute_lab@1/tower"
FAULT_LINES = {
    "empty": 5,
    "single_endpoint": 22,
    "two_endpoints_with_equal_load": 44,
    "ready_index_reset_after_removal": 68,
    "default_decay": 78,
    "compound_decay": 98,
}


def receipt(path, passed):
    report = json.loads(path.read_text().splitlines()[-1])
    rows = report["result"]["tests"]
    if report["contract"] != "execute" or report["result"]["passed"] != passed or not rows:
        raise ValueError(f"{path}: incomplete or unexpected verdict")
    for row in rows:
        if row["source"] != "executed" or row["timed_out"] or row["passed"] != passed:
            raise ValueError(f"{path}: invalid execution of {row['definition']}")
    return rows


def qualify(reference, positive, faults):
    for name, digest in UPSTREAM.items():
        data = subprocess.check_output(["git", "-C", reference, "show", f"{PIN}:{name}"])
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"unverified upstream file {name}")
    for name, digest in FIXTURES.items():
        if hashlib.sha256(Path(__file__).with_name(name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"recheck the mapping for {name}")
    names = [row["definition"] for row in receipt(positive, True)]
    tower = [name for name in names if name.startswith(PREFIX + "/")]
    if sorted(tower) != sorted(f"{PREFIX}/{name}" for name in FAULT_LINES):
        raise ValueError("missing, duplicate or unmapped Tower selector")
    for name, line in FAULT_LINES.items():
        row, = receipt(faults / f"fault-{name}.log", False)
        if (row["definition"] != f"{PREFIX}/{name}" or row["failure"]["kind"] != "Fail"
                or row["failure"]["site"] != f"{PREFIX}.hirsel:{line}:5"):
            raise ValueError(f"fault missed its assertion for {name}")
    print(f"{len(tower)} Tower vectors and {len(tower)} rejecting controls verified")


if __name__ == "__main__":
    qualify(*map(Path, sys.argv[1:]))
