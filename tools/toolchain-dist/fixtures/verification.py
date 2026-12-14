"""Synthetic owner decisions for local release tests."""
import hashlib
import time


def decision(tag, commit):
    configuration = "linux" if "-" in tag else "linux-pgo"
    now = int(time.time())
    identity = dict(commit=commit, configuration=configuration, scope="fixture compiler and SDK")
    rows = {name: dict(identity, result="passed", expected=3, executed=3, finished_at=now - 10,
                       expires_at=now + 600, evidence_sha256=hashlib.sha256(name.encode()).hexdigest())
            for name in ("focused", "safety", "integration", "migrations", "performance", "independent")}
    return dict(identity, tag=tag, owner="Verification", result="approved", holds="cleared",
                decided_at=now, expires_at=now + 300, rows=rows)
