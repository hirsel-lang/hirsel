"""Shared oracle for the deliberate odd-seed failure and its clean replay."""

CANARY = 'std@1/tests/campaign_canary/seed_residue'


def expected_canary(row):
    seed = row["seed"]
    return (seed > 0 and row["status"] == seed % 2
            and row["stdout"] == ""
            and row["stderr"] == ("error: ()\n" if seed % 2 else "")
            and (row.get("tape_replay") or {}).get("status") == 0
            and not any(key in row for key in ("recorded_run", "tape_divergence", "timed_out")))
