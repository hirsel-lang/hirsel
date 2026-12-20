"""Check Verification's decision at a release boundary, independently of preparation."""
import json
import os
from pathlib import Path
import re
import time

NUMBER = r'(?:0|[1-9][0-9]*)'
CORE = rf'{NUMBER}\.{NUMBER}\.{NUMBER}'
IDENTIFIERS = r'[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*'
RELEASE_TAG = re.compile(rf'v({CORE})(?:-({IDENTIFIERS}))?(?:\+{IDENTIFIERS})?')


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
    from hdata import ask, policy
    binary = policy(None)
    ask(binary, "decision", None, dict(decision=decision, tag=tag, commit=commit,
                                      darwin=darwin, now=int(time.time())))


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
