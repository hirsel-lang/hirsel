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


def read_private(directory, name):
    path = directory / name
    require(not path.is_symlink() and not directory.is_symlink(), "linked release evidence")
    try:
        with path.open("rb") as stream:
            for info in (path.parent.stat(), os.fstat(stream.fileno())):
                require(info.st_uid == os.getuid() and not info.st_mode & 0o022,
                        "release evidence must be private to the signing user")
            ready = json.load(stream, object_pairs_hook=unique)
    except FileNotFoundError:
        missing = "release evidence" if name == "ready.json" else name
        raise ValueError(f"release decision: missing {missing} for {directory.name}") from None
    require(isinstance(ready, dict), "invalid release evidence")
    return ready


def read_ready(directory):
    return read_private(directory, "ready.json")


def hourly(record, selector):
    from hdata import query
    from release_record import git_material, tag_class
    tag = record["tag"]
    require(selector == "canary" and record["class"] == "canary" and tag_class(tag) == "canary",
            "hourly publication is for canary only")
    directory = candidate_directory(tag)
    control = read_private(directory.parent.parent, "canary-holds.json")
    require(control.get("enabled") is True, "hourly publication disabled")
    require(control.get("holds") == [], "active hold or missing hold list")
    git = git_material(record["commit"])
    require(control.get("git_root") == git["root"] and
            git["root"] != "bd8f8562e42acc619d3fe1baad210cf2cffecad322bd35b404fc4b80bd55980f",
            "Git library has not been cleared")
    first = control["first_reviewed"]
    require(tag_class(first) == "canary" and first != tag, "first canary requires review")
    reviewed = candidate_directory(first)
    public = read_private(reviewed, "promotion.json")
    approval = read_ready(reviewed)
    require(public.get("request_to_install_seconds") is not None and not public.get("hourly")
            and public["published_at"] <= public["installed_at"] <= time.time()
            and set(public["hosts"]) == {"x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"}
            and approval["candidate"]["tag"] == first and approval["candidate"]["class"] == "canary"
            and approval["candidate"]["published_at"] < record["published_at"],
            "first reviewed canary has not passed public installation")
    query("decision", decision=approval["verification"], tag=first, commit=approval["candidate"]["commit"],
          darwin=False, now=int(public["published_at"]))
    ready = read_ready(directory)
    require(ready.get("candidate") == record and ready.get("git_library") == git,
            "hourly evidence names another candidate or Git library")
    query("hourly", directory=directory, ready=ready, now=int(time.time()),
          request=read_private(directory, "request.json"), proof=read_private(directory, "qualified.json"))
    require(read_private(directory.parent.parent, "canary-holds.json") == control,
            "canary holds changed during qualification")


def require_release(tag, commit, *, directory=None, darwin=False):
    ready = read_ready(directory or candidate_directory(tag))
    validate(ready.get("verification"), tag, commit, darwin=darwin)


def require_record(record):
    require_release(record["tag"], record["commit"],
                    darwin=any(host["host"] == "aarch64-apple-darwin" for host in record["hosts"]))
