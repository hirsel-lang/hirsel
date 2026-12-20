"""Check Verification's decision at a release boundary, independently of preparation."""
import json
import os
from pathlib import Path
import re
import sys
import time

NUMBER = r'(?:0|[1-9][0-9]*)'
CORE = rf'{NUMBER}\.{NUMBER}\.{NUMBER}'
IDENTIFIERS = r'[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*'
RELEASE_TAG = re.compile(rf'v({CORE})(?:-({IDENTIFIERS}))?(?:\+{IDENTIFIERS})?')

ROWS = ("focused", "safety", "integration", "migrations", "performance", "independent")


def require(ok, reason):
    if not ok:
        raise ValueError(f"release decision: {reason}")


def unique(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate field")
    return result


def candidate_directory(tag):
    require(RELEASE_TAG.fullmatch(tag) or re.fullmatch(rf"editor-v{CORE}", tag), "invalid tag")
    state = Path(os.environ.get("HIRSEL_RELEASE_STATE", Path.home() / ".local/share/hirsel-release"))
    return state / "candidates" / tag


def validate(decision, tag, commit, *, darwin=False):
    require(isinstance(decision, dict), "missing Verification decision")
    require(decision.keys() == {"owner", "result", "holds", "tag", "commit", "configuration", "scope",
                                "decided_at", "expires_at", "rows"}, "invalid decision fields")
    require(decision.get("owner") == "Verification" and decision.get("result") == "approved"
            and decision.get("holds") == "cleared", "approval and channel clearance required")
    if tag.startswith("editor-"):
        configuration = "editor"
    else:
        version = RELEASE_TAG.fullmatch(tag)
        require(version is not None, "invalid version")
        configuration = "linux" if version[2] else "linux-pgo"
        if darwin:
            configuration += "+darwin"
    scope = decision.get("scope")
    require(isinstance(scope, str) and scope.strip(), "missing affected scope")
    require(re.fullmatch(r"[a-f0-9]{40}", commit) and decision.get("commit") == commit
            and decision.get("tag") == tag and decision.get("configuration") == configuration,
            "wrong candidate or configuration")
    now = time.time()
    issued, expires = decision.get("decided_at"), decision.get("expires_at")
    require(type(issued) is int and type(expires) is int and 0 < issued <= now < expires,
            "stale or future approval")
    rows = decision.get("rows")
    require(isinstance(rows, dict) and rows.keys() == set(ROWS), "need all six results")
    for name in ROWS:
        row = rows[name]
        require(isinstance(row, dict)
                and row.get("commit") == commit and row.get("configuration") == configuration
                and row.get("scope") == scope, f"{name} failed or mismatched")
        unaffected = name == "migrations" and row.get("result") == "unaffected"
        fields = {"commit", "configuration", "scope", "result", "evidence_sha256", "finished_at", "expires_at"}
        require(row.keys() == fields | ({"reason"} if unaffected else {"executed", "expected"}),
                f"{name} incomplete or unexpected fields")
        finished, expiry = row.get("finished_at"), row.get("expires_at")
        require(type(finished) is int and type(expiry) is int and 0 < finished <= issued and now < expiry,
                f"{name} stale or unfinished")
        digest = row.get("evidence_sha256")
        require(isinstance(digest, str) and re.fullmatch("[a-f0-9]{64}", digest),
                f"{name} missing evidence")
        if unaffected:
            reason = row.get("reason")
            require(isinstance(reason, str) and reason.strip(),
                    "unaffected migrations require a scoped reason without test counts")
        else:
            count, expected = row.get("executed"), row.get("expected")
            require(row.get("result") == "passed" and type(count) is int and type(expected) is int
                    and count == expected > 0, f"{name} incomplete or failed")


def read_ready(directory):
    path = directory / "ready.json"
    require(not path.is_symlink() and not directory.is_symlink(), "linked release evidence")
    try:
        with path.open("rb") as stream:
            for info in (path.parent.stat(), os.fstat(stream.fileno())):
                require(info.st_uid == os.getuid() and not info.st_mode & 0o022,
                        "release evidence must be private to the signing user")
            ready = json.load(stream, object_pairs_hook=unique)
    except FileNotFoundError:
        raise ValueError(f"release decision: missing release evidence for {directory.name}") from None
    require(isinstance(ready, dict), "invalid release evidence")
    return ready


def require_release(tag, commit, *, directory=None, darwin=False):
    ready = read_ready(directory or candidate_directory(tag))
    validate(ready.get("verification"), tag, commit, darwin=darwin)


def require_record(record):
    require_release(record["tag"], record["commit"],
                    darwin=any(host["host"] == "aarch64-apple-darwin" for host in record["hosts"]))


if __name__ == "__main__":
    try:
        validate(json.loads(os.environ["RELEASE_DECISION"], object_pairs_hook=unique),
                 os.environ["GITHUB_REF_NAME"], os.environ["GITHUB_SHA"])
    except (ValueError, KeyError) as error:
        sys.exit(f"release refused: {error}")
