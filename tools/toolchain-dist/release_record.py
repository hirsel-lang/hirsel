"""Build a release record payload from a sealed asset directory.

The candidate that CI qualifies and the record the signing host signs both
come from this producer, so the two differ only in `published_at`. A rolling
candidate already carries the instant its tag binds, so it equals the record.
"""
from datetime import datetime, timezone
import hashlib
import json
import re
from hdata import inventory_inputs, release_product, query

HOST_INVENTORY = 'hirsel-host.json'

# Keep the release producer within the signed catalog's admission bounds.
MAX_HOST_ARCHIVE_BYTES = 2 << 30
MAX_HOST_EXPANDED_BYTES = 8 << 30

TAG = r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?(?:\+[A-Za-z0-9.-]+)?"
# A tagged candidate has no publication time. Signing replaces this value.
CANDIDATE_PUBLISHED_AT = 1
# The builder fixes a rolling tag, and with it the record's publication instant, before building.
ROLLING = r"v[0-9]+\.[0-9]+\.[0-9]+-(canary|nightly)\.([0-9]{14})\.g([0-9a-f]{7})"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def unique(fields):
    result = {}
    for key, value in fields:
        check(key not in result, f"duplicate field {key}")
        result[key] = value
    return result


def decode(data):
    return json.loads(data, object_pairs_hook=unique)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def checksums(body):
    """Parse a sealed SHA256SUMS inventory into {name: digest}."""
    check(len(body) <= 1 << 20, "invalid checksum inventory")
    return query("checksums", body=body.decode("ascii"))


def hosts(tag, commit, directory, sums, qualified):
    """Host entries for `qualified` ({host: archive digest}) and the asset names they use."""
    plan = query("qualified-hosts", tag=tag, sums=sums, qualified=qualified)
    product = release_product()
    for entry in plan["hosts"]:
        entry.update(query("archive-targets", directory=directory, tag=tag, commit=commit,
                           path=entry["name"], digest=entry["sha256"],
                           **inventory_inputs(product, entry["host"])))
    return plan["hosts"], set(plan["used"])


def prerelease(tag):
    return "-" in tag.split("+")[0]


def tag_class(tag):
    first = tag.split("+")[0].partition("-")[2].split(".")[0]
    if first in ("canary", "nightly"):
        check(re.fullmatch(ROLLING, tag), f"malformed rolling tag {tag}")
        return first
    return "pre" if prerelease(tag) else "stable"


def rolling_instant(tag):
    """The publication instant a rolling tag binds, as seconds since the epoch."""
    match = re.fullmatch(ROLLING, tag)
    check(match, f"{tag} is not a rolling tag")
    return int(datetime.strptime(match[2], "%Y%m%d%H%M%S").replace(tzinfo=timezone.utc).timestamp())


def candidate_published_at(tag):
    return rolling_instant(tag) if tag_class(tag) in ("canary", "nightly") else CANDIDATE_PUBLISHED_AT


def payload(tag, commit, published_at, sums_sha256, host_entries):
    kind = tag_class(tag)
    return dict(schema=3, tag=tag, commit=commit, published_at=published_at, sums_sha256=sums_sha256,
                hosts=host_entries, **{"class": kind})


def encode(record):
    return json.dumps(record, sort_keys=True, separators=(",", ":")).encode()
