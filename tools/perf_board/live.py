"""Publish PERF.md and import standalone correctness receipts."""

from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import sys
import urllib.error
import urllib.request

from perf_board import output, wire
from perf_board.catalog import Catalog
from perf_board.render import publish
from perf_board.store import Store
from perf_board.vopr_status import ingest


VOPR_RECEIPTS_URL = "https://github.com/hirsel-lang/hirsel/releases/download/nightly-vopr/receipts.ndjson"
VOPR_POLL_INTERVAL = timedelta(minutes=15)
VOPR_TIMEOUT_SECONDS = 10


def vopr_receipts(store, receipts):
    with Path(receipts).open("rb") as source:
        ingest(store, (wire.decode(line) for line in source if line.endswith(b"\n")), "vopr/nightly")


def _read_vopr_cache(path):
    try:
        data = json.loads(path.read_bytes())
        return data if isinstance(data, dict) else {}
    except (FileNotFoundError, OSError, ValueError):
        return {}


def sync_vopr_release(store, state, *, url=VOPR_RECEIPTS_URL, now=None, force=False,
                      interval=VOPR_POLL_INTERVAL, timeout=VOPR_TIMEOUT_SECONDS,
                      opener=urllib.request.urlopen):
    """Fetch the hosted nightly-vopr release receipt ledger and import any new nights.

    Uses ETag / If-None-Match and a poll interval so minute-ly ticks stay lightweight,
    and swallows transient network errors so scheduling and PERF.md publication continue."""
    state = Path(state)
    cache_path = state / "vopr-release.json"
    now = now or datetime.now(timezone.utc)
    cached = _read_vopr_cache(cache_path)
    has_vopr = bool(store.check_status(job="vopr"))
    same_url = cached.get("url") == url
    if not force and same_url and has_vopr and cached.get("checked_at"):
        try:
            checked = datetime.fromisoformat(wire.utc(cached["checked_at"]).replace("Z", "+00:00"))
            if now - checked < interval:
                return False
        except ValueError:
            pass

    headers = {"User-Agent": "hirsel-perf-tick"}
    if same_url and has_vopr and isinstance(cached.get("etag"), str) and cached["etag"]:
        headers["If-None-Match"] = cached["etag"]
    request = urllib.request.Request(url, headers=headers)
    try:
        with opener(request, timeout=timeout) as response:
            body = response.read()
            etag = response.headers.get("ETag")
    except urllib.error.HTTPError as error:
        if error.code == 304:
            output.replace_file(cache_path, wire.canonical({
                "url": url, "etag": cached.get("etag"), "checked_at": wire.utc(now.isoformat()),
            }) + b"\n")
            return False
        print(f"perf-tick: VOPR release fetch failed: {error}", file=sys.stderr)
        return False
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        print(f"perf-tick: VOPR release fetch failed: {error}", file=sys.stderr)
        return False

    try:
        ingest(store, (wire.decode(line) for line in body.splitlines(keepends=True) if line.endswith(b"\n")),
               "vopr/nightly")
    except (KeyError, ValueError) as error:
        print(f"perf-tick: VOPR release ingest failed: {error}", file=sys.stderr)
        return False
    output.replace_file(cache_path, wire.canonical({
        "url": url, "etag": etag, "checked_at": wire.utc(now.isoformat()),
    }) + b"\n")
    return True


def publish_live(state, *, wait=True, only_if_dirty=False):
    state = Path(state)
    file = state / "publication.json"
    if not file.is_file():
        return
    settings = json.loads(file.read_text())
    store = Store(state)
    if only_if_dirty and not store.publication_pending(settings["page"]):
        return
    publish(store, Catalog.load(state / "catalog.json"), settings["page"], wait=wait)
