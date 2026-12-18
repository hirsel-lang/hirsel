#!/usr/bin/env python3
"""Drive the offline timeline viewer in the host's sandboxed Chrome with real input."""

import argparse
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

PLACEHOLDER = "__HIRSEL_TIMELINE_JSON__"
ELEMENT = "element-6066-11e4-a52e-4f735466cecf"
BROWSER = Path(os.environ.get("HIRSEL_BROWSER_DIR", Path.home() / ".local/share/hirsel-browser/current"))
LIMITS = {"TasksMax": "256", "MemoryMax": "4294967296", "MemorySwapMax": "0", "RuntimeMaxUSec": "5min"}
B = 18446744073000000000
MS = 1_000_000
THIN = " "


def asset_path():
    for candidate in (Path("core/hosts/prof_image/viewer.html"), Path(__file__).resolve().parents[3] / "core/hosts/prof_image/viewer.html"):
        if candidate.is_file():
            return candidate
    sys.exit("viewer_browser: core/hosts/prof_image/viewer.html not found")


def embed(asset, text):
    if asset.count(PLACEHOLDER) != 1:
        sys.exit("viewer_browser: the viewer must carry exactly one placeholder")
    for raw, escaped in (("<", "\\u003c"), (">", "\\u003e"), ("&", "\\u0026"), (" ", "\\u2028"), (" ", "\\u2029")):
        text = text.replace(raw, escaped)
    return asset.replace(PLACEHOLDER, text)


def ns(offset_ms):
    return str(B + round(offset_ms * MS))


def grouped(n):
    return re.sub(r"\B(?=(\d{3})+(?!\d))", THIN, str(n))


def frame(source, window, seq, start, end, presentation, *, task=None, submitted=None, presented=None,
          callback=None, expected=None, clipped=(), kind="frame", tid=None, thread_start=None):
    return {"id": f"{source}:{window}:{seq}", "source": source, "window": window, "sequence": str(seq), "kind": kind,
            "start_ns": ns(start), "end_ns": None if end is None else ns(end), "task_id": task, "correlation": None,
            "tid": None if tid is None else str(tid), "thread_start_ns": None if thread_start is None else ns(thread_start),
            "expected_ns": None if expected is None else ns(expected),
            "submitted_ns": None if submitted is None else ns(submitted), "presentation": presentation,
            "presented_ns": None if presented is None else ns(presented),
            "callback_ns": None if callback is None else ns(callback), "clipped": list(clipped)}


def span(rid, start, end, **extra):
    return {"id": rid, "start_ns": None if start is None else ns(start), "end_ns": None if end is None else ns(end), **extra}


def incident_profile():
    events = [frame("studio", "main", i, 8 * i - 7, 8 * i - 4, "presented", task="1", submitted=8 * i - 4.2,
                    presented=8 * i + 4, callback=8 * i + 4.5, tid=101, thread_start=0) for i in range(1, 7)]
    events += [
        frame("studio", "main", 7, 60, 143, "presented", task="1", submitted=142.8, presented=160, callback=161,
              expected=75, tid=101, thread_start=0),
        frame("studio", "main", 8, 165, 168, "pending", task="1", submitted=167.5),
        frame("studio", "main", 9, 170, 173, "missing", task="1", submitted=172.6),
        frame("studio", "main", 10, 185, None, "pending", task="1"),
        frame("studio", "main", 0, -5, 3, "presented", presented=12, clipped=["start_ns"]),
        frame("studio", "inspector", 7, 61, 64, "presented", submitted=63.5, presented=72),
        frame("loader", "-", 1, 20, 50, "unavailable", kind="request", task="3"),
    ]
    stack = ["parse_row", "load_table", "render_frame", "main"]
    samples = [{"id": str(i), "ts_ns": ns(62 + 8 * i), "task_id": "1", "worker_id": "1", "status": "ok",
                "stack": stack if i < 4 else ["memcpy", "render_frame", "main"]} for i in range(5)]
    samples[1]["status"] = "truncated_stack"
    samples.append({"id": "9", "ts_ns": ns(80), "task_id": "3", "worker_id": "3", "status": "ok", "stack": ["spin", "worker"]})
    return {
        "version": 1, "session": "S1", "pid": "4242", "clock": "uptime_raw", "mode": "rolling",
        "start_ns": ns(0), "end_ns": ns(200),
        "incident": {"id": "S1:studio:main:7", "event_id": "studio:main:7", "crossing_ns": ns(110), "cut_ns": ns(112),
                     "finalized_ns": ns(190), "replaced": "0", "overlaps": "1", "failures": "0"},
        "events": events,
        "tasks": [span("1", 10, None, parent_id=None), span("2", 0, 190, parent_id="1"), span("3", None, 150, parent_id=None)],
        "workers": [span("1", 0, 140, tid="101"), span("2", 150, None, tid="101"), span("3", 0, None, tid="102")],
        "slices": [
            span("1", 60, 100, task_id="1", worker_id="1", tid="101", state="running", boundary=None),
            span("2", 100, 130, task_id="1", worker_id=None, tid=None, state="waiting", boundary=None),
            span("3", 130, 139, task_id="1", worker_id=None, tid="101", state="running", boundary=None),
            span("4", 70, 120, task_id="3", worker_id="3", tid="102", state="running", boundary=None),
            span("5", 150, 160, task_id="2", worker_id=None, tid="101", state="running", boundary=None),
            span("6", 180, None, task_id="2", worker_id="2", tid="101", state="running", boundary="cut"),
        ],
        "waits": [span("1", 100, 130, task_id="1", on_task_id="2", reason="channel recv", boundary=None)],
        "gaps": [span("1", 170, 175, cause="lost", count="12")],
        "samples": samples,
        "coverage": {"truncated": False, "warnings": [], "limit": None,
                     "evidence": {"events": True, "tasks": True, "samples": True}},
    }


def rebase(doc, base):
    """Move a document's timestamps from B to `base`, for windows longer than B leaves below the u64 limit."""
    def walk(v, key=None):
        if isinstance(v, dict):
            return {k: walk(x, k) for k, x in v.items()}
        if isinstance(v, list):
            return [walk(x, key) for x in v]
        if key and key.endswith("_ns") and isinstance(v, str):
            return str(int(v) - B + base)
        return v
    return walk(doc)


def dense_profile():
    events = [frame("studio", "main", i, i, i + 0.9, "presented", submitted=i + 0.85, presented=i + 1)
              for i in range(3000) if i != 1500]
    events.append(frame("studio", "main", 1500, 1500, 1580, "presented", submitted=1579.5, presented=1590))
    return rebase({"version": 1, "session": "S2", "pid": None, "clock": "uptime_raw", "mode": "full",
                   "start_ns": ns(0), "end_ns": ns(3100), "incident": None, "events": events, "tasks": [], "workers": [],
                   "slices": [], "waits": [], "gaps": [], "samples": [],
                   "coverage": {"truncated": False, "warnings": [], "limit": None,
                                "evidence": {"events": True, "tasks": False, "samples": False}}}, 10**18 + 7)


def empty_profile():
    return {"version": 1, "session": None, "pid": None, "clock": "uptime_raw", "mode": "rolling",
            "start_ns": "0", "end_ns": "0", "incident": None, "events": [], "tasks": [], "workers": [], "slices": [],
            "waits": [], "gaps": [], "samples": [],
            "coverage": {"truncated": False, "warnings": [], "limit": None,
                         "evidence": {"events": False, "tasks": False, "samples": False}}}


HOSTILE = {
    "source": "</script><script>window.__pwned=1</script>",
    "window": "<img src=x onerror=\"window.__pwned=2\">",
    "reason": "<b>bold</b>&amp;",
    "frame": "<svg onload=window.__pwned=3>  ",
    "warning": "<iframe src=\"https://example.invalid/\"></iframe>",
}


def hostile_profile():
    doc = incident_profile()
    doc["session"] = HOSTILE["window"]
    for ev in doc["events"]:
        if ev["window"] == "main":
            ev["source"], ev["window"] = HOSTILE["source"], HOSTILE["window"]
            ev["id"] = f"{ev['source']}:{ev['window']}:{ev['sequence']}"
            ev["correlation"] = HOSTILE["frame"]
    doc["incident"]["event_id"] = f"{HOSTILE['source']}:{HOSTILE['window']}:7"
    doc["waits"][0]["reason"] = HOSTILE["reason"]
    doc["samples"][0]["stack"] = [HOSTILE["frame"], "main"]
    doc["coverage"]["warnings"] = [HOSTILE["warning"]]
    doc["coverage"]["truncated"] = True
    doc["coverage"]["limit"] = "100000"
    return doc


def truncated_profile():
    doc = incident_profile()
    doc["events"] = [ev for ev in doc["events"] if ev["id"] != "studio:main:7"]
    doc["samples"] = []
    doc["coverage"] = {"truncated": True, "warnings": [], "limit": "5000",
                       "evidence": {"events": True, "tasks": True, "samples": False}}
    return doc


def partial_cpu_profile():
    doc = incident_profile()
    doc["coverage"].update(
        warnings=["producer_evicted", "samples_lost", "stacks_truncated", "cpu_samples_evicted", "cpu_samples_dropped"],
        cpu_status="partial", samples_lost="5", cpu_samples_dropped="5", cpu_samples_evicted="40", cpu_evicted_through_ns=ns(0),
        stacks_truncated="1", unwind_failed="0", producer_evicted="3", runtime_events_evicted=None)
    return doc


def malformed_cases():
    def mutate(fn):
        doc = incident_profile()
        fn(doc)
        return json.dumps(doc)
    return [
        ("{not json", "not valid JSON"),
        (json.dumps([1, 2]), "$: expected a timeline object"),
        (mutate(lambda d: d.update(version=2)), "$.version: this viewer reads version 1, got 2"),
        (mutate(lambda d: d["events"][0].update(start_ns=5)), "$.events[0].start_ns: expected nanoseconds as a decimal string, got 5"),
        (mutate(lambda d: d["events"][0].update(start_ns="-5")), "$.events[0].start_ns: expected nanoseconds as a decimal string"),
        (mutate(lambda d: d["events"][0].update(end_ns=ns(-50))), "$.events[0].end_ns: precedes start_ns"),
        (mutate(lambda d: d["events"][0].update(submitted_ns=ns(4.5))), "$.events[0].submitted_ns: follows end_ns"),
        (mutate(lambda d: d["coverage"].update(cpu_status="complete")), "$.coverage.cpu_status: unknown CPU sampling status \"complete\""),
        (mutate(lambda d: d["events"][0].update(presentation="displayed")), "$.events[0].presentation: unknown presentation state \"displayed\""),
        (mutate(lambda d: d["events"][0].update(clipped=["everything"])), "$.events[0].clipped[0]: unknown clipped field"),
        (mutate(lambda d: d["tasks"].append(dict(d["tasks"][0]))), "$.tasks[3].id: duplicate task id \"1\""),
        (mutate(lambda d: d.update(end_ns="18446744073709551616")), "$.end_ns: 18446744073709551616 exceeds the unsigned 64-bit range"),
        (mutate(lambda d: d["samples"][0].update(status="fine")), "$.samples[0].status: unknown unwind status"),
        (mutate(lambda d: d["gaps"][0].pop("cause")), "$.gaps[0].cause: missing"),
        (mutate(lambda d: d["coverage"].pop("evidence")), "$.coverage.evidence: missing"),
        (mutate(lambda d: d.update(events=None)), "$.events: expected an array, got null"),
        (mutate(lambda d: d["slices"][0].update(state=None)), "$.slices[0].state: must not be null"),
    ]


class Driver:
    def __init__(self, base, sid):
        self.base, self.sid = base, sid

    def call(self, method, path, body=None):
        url = f"{self.base}/session/{self.sid}{path}"
        req = Request(url, method=method, data=None if body is None else json.dumps(body).encode(),
                      headers={"Content-Type": "application/json"})
        try:
            with urlopen(req, timeout=60) as r:
                return json.load(r)["value"]
        except HTTPError as e:
            raise RuntimeError(f"WebDriver {method} {path}: {e.read().decode(errors='replace')}") from e

    def go(self, url):
        self.call("POST", "/url", {"url": url})

    def js(self, script, *args):
        return self.call("POST", "/execute/sync", {"script": script, "args": list(args)})

    def find(self, css):
        found = self.js("return document.querySelector(arguments[0]);", css)
        if found is None:
            raise AssertionError(f"no element matches {css!r}")
        return found

    def click(self, el):
        self.call("POST", f"/element/{el[ELEMENT]}/click", {})

    def send_file(self, el, path):
        self.call("POST", f"/element/{el[ELEMENT]}/value", {"text": str(path)})

    def actions(self, *sources):
        self.call("POST", "/actions", {"actions": list(sources)})
        self.call("DELETE", "/actions")

    def press(self, *keys):
        acts = []
        for k in keys:
            acts += [{"type": "keyDown", "value": k}, {"type": "keyUp", "value": k}]
        self.actions({"type": "key", "id": "kbd", "actions": acts})

    def wait(self, script, *args, what="condition", timeout=5.0):
        deadline = time.monotonic() + timeout
        while True:
            value = self.js(script, *args)
            if value:
                return value
            if time.monotonic() > deadline:
                state = self.js("return [document.getElementById('landing-error')?.textContent, document.getElementById('main').hidden];")
                raise AssertionError(f"timed out waiting for {what}; refusal {state[0]!r}, main hidden {state[1]}")
            time.sleep(0.02)

    def text(self, css):
        return self.js("const e = document.querySelector(arguments[0]); return e ? e.textContent : null;", css)

    def settle(self):
        self.call("POST", "/execute/async", {"script": "requestAnimationFrame(() => requestAnimationFrame(arguments[0]));", "args": []})

    def logs(self):
        return self.call("POST", "/se/log", {"type": "browser"})

    def outbound(self):
        """Every request the page made or attempted since the last call, except loading its own file:// document."""
        out = []
        for entry in self.call("POST", "/se/log", {"type": "performance"}):
            msg = json.loads(entry["message"])["message"]
            params = msg.get("params", {})
            if msg["method"] == "Network.requestWillBeSent":
                req = params["request"]
                if not (params.get("type") == "Document" and req["url"].startswith("file:")):
                    out.append(req["url"])
            elif msg["method"] in ("Network.webSocketCreated", "Network.webTransportCreated"):
                out.append(params.get("url", msg["method"]))
        return out

    def stored(self):
        return self.call("POST", "/execute/async", {"script": """
            const done = arguments[0];
            const dbs = indexedDB.databases ? indexedDB.databases() : Promise.resolve([]);
            dbs.then((list) => done([localStorage.length, sessionStorage.length, document.cookie, list.length]));
        """, "args": []})


def check(cond, message):
    if not cond:
        raise AssertionError(message)


def readout_ns(d):
    text = d.text("#readout")
    m = re.search(r"\(([0-9.]+) (ns|µs|ms|s)\)$", text)
    check(m, f"unreadable readout {text!r}")
    return float(m[1]) * {"ns": 1, "µs": 1e3, "ms": 1e6, "s": 1e9}[m[2]]


def details_title(d):
    return d.text("#details h2")


def select_hash(d, key):
    d.js("location.hash = '#sel=' + encodeURIComponent(arguments[0]);", key)
    d.settle()


def case_network_control(d, pages, _):
    d.go(pages["raw"])
    d.wait("return !document.getElementById('landing').hidden;", what="landing")
    probes = {"fetch": "http://127.0.0.1:9/fetch", "image": "http://127.0.0.1:9/image", "beacon": "http://127.0.0.1:9/beacon"}
    d.js("""
        fetch(arguments[0].fetch).catch(() => {});
        new Image().src = arguments[0].image;
        try { navigator.sendBeacon(arguments[0].beacon, 'x'); } catch (e) {}
    """, probes)
    d.settle()
    d.settle()
    seen = " ".join(d.outbound() + [e["message"] for e in d.logs()])
    missed = [k for k, url in probes.items() if url not in seen]
    check(not missed, f"the request detector missed attempted {missed}")


def case_landing_and_file_picker(d, pages, tmp):
    d.go(pages["raw"])
    d.wait("return !document.getElementById('landing').hidden && document.getElementById('main').hidden;", what="landing")
    path = d.js("return location.pathname + location.search;")
    check(d.text("#landing h2") == "Open a profile timeline", "raw asset did not open on the landing state")
    check(d.text("#cmd") == "hirsel prof timeline capture.hprof --json > timeline.json", f"command {d.text('#cmd')!r}")
    check("never uploaded" in d.text("#landing .local"), "local processing statement")
    check(d.js("return [...document.querySelectorAll('header .actions')].every(e => e.offsetParent === null);"),
          "timeline controls shown on the landing")
    picked = tmp / "secret-name.json"
    picked.write_text(json.dumps(incident_profile()))
    d.send_file(d.find("#file"), picked)
    d.wait("return !document.getElementById('main').hidden;", what="picked file to render")
    d.settle()
    check(details_title(d) == "Frame 7", f"picked file did not open on the trigger: {details_title(d)!r}")
    check(d.text("#source") == "secret-name.json" and "example" not in d.js("return document.getElementById('source').className;"),
          f"file mode chip {d.text('#source')!r}")
    check("Example." not in d.text("#notices"), "file mode labelled as the example")
    href = d.js("return location.href;")
    check(d.js("return location.pathname + location.search;") == path and "secret-name" not in href, f"file name or data in the URL: {href}")
    check(d.stored() == [0, 0, "", 0], f"the viewer stored something: {d.stored()}")
    bad = tmp / "bad.json"
    bad.write_text("{\"version\": 1")
    d.send_file(d.find("#file"), bad)
    d.wait("return document.querySelector('#landing-error [role=alert]');", what="picked malformed file to refuse")
    check("bad.json: not valid JSON" in d.text("#landing-error"), d.text("#landing-error"))


def case_raw_capture(d, pages, tmp):
    for name, body, word in (("capture.hprof", b"\0" * 64, "capture.hprof"),
                             ("it's a capture", b"HIRSOBS5" + bytes(range(256)), "'it'\\''s a capture'")):
        d.go(pages["raw"])
        d.wait("return !document.getElementById('landing').hidden;", what="landing")
        raw = tmp / name
        raw.write_bytes(body)
        d.send_file(d.find("#file"), raw)
        d.wait("return document.querySelector('#landing-error .guide');", what=f"{name} guidance")
        check(f"{name} is a raw capture." in d.text("#landing-error"), d.text("#landing-error"))
        check(d.text("#landing-error .guide code") == f"hirsel prof timeline {word} --json > timeline.json",
              f"{name}: command {d.text('#landing-error .guide code')!r}")
        check(d.js("return document.getElementById('main').hidden;"), f"{name} rendered as a timeline")


def case_example(d, pages, tmp):
    d.go(pages["raw"])
    d.wait("return !document.getElementById('landing').hidden;", what="landing")
    d.js("document.getElementById('landing-example').focus();")
    d.press("\ue007")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 10';", what="example opens on its hitch")
    d.settle()
    check(d.js("return location.hash;") == "#example&sel=event%3Aapp%3Amain%3A10", d.js("return location.hash;"))
    check(d.text("#source") == "Example · synthetic data", f"example chip {d.text('#source')!r}")
    check(d.text("#notices").startswith("Example. A synthetic timeline"), d.text("#notices"))
    check("trigger" in d.text("#details .kicker"), "example trigger badge")
    check("Presented 33.33 ms after the expected time." in d.text("#details"), "example hitch is two frames late")
    check("Partial CPU samples. 5 CPU samples dropped by the sampler." in d.text("#notices"), d.text("#notices"))
    labels = d.js("return [...document.querySelectorAll('#rows .label .name')].map(e => e.textContent);")
    check({"app", "gpu", "Worker 1", "Worker 2", "Task 1", "Task 2"} <= set(labels), f"example tracks {labels}")
    d.click(d.find('#rows [data-key="wait:1"]'))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Wait 1';", what="example wait")
    check(d.js("return location.hash;") == "#example&sel=wait%3A1", "selection left example mode")
    check(d.text("#details .subtitle") == "await decoded thumbnail", d.text("#details .subtitle"))
    d.click(d.js("return [...document.querySelectorAll('#details a')].find(a => a.textContent === 'Task 2');"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 2';", what="wait links to the decode task")
    body = d.text("#details")
    check("+161.40 ms ready4.10 ms" in body, "decode queued for a worker")
    leaves = d.js("""
        const h = [...document.querySelectorAll('#details h3')].find(e => e.textContent === 'Hottest leaf frames');
        return [...h.nextElementSibling.querySelectorAll('li')].map(li => li.textContent);
    """)
    check(leaves and leaves[0].startswith("inflate_fast"), f"decode stacks {leaves}")
    shared = d.js("return location.href;")
    d.go(shared)
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 2';", what="example link reopens")
    check(d.text("#source") == "Example · synthetic data", "reopened link lost the example label")
    d.click(d.find("#home-btn"))
    d.wait("return !document.getElementById('landing').hidden;", what="close example")
    check(d.js("return document.activeElement.id;") == "landing-open", "focus after closing the example")
    check(d.js("return location.hash;") == "", d.js("return location.hash;"))
    d.call("POST", "/back", {})
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 2';", what="back reopens the example")
    picked = tmp / "after-example.json"
    picked.write_text(json.dumps(incident_profile()))
    d.send_file(d.find("#file"), picked)
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="file replaces the example")
    check(d.text("#source") == "after-example.json" and "Example." not in d.text("#notices"), "file mode kept the example label")
    check(not d.js("return location.hash;").startswith("#example"), d.js("return location.hash;"))
    check(d.stored() == [0, 0, "", 0], f"the viewer stored something: {d.stored()}")
    d.go(pages["incident"] + "#example")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="embedded report ignores #example")
    check(d.text("#source") == "Report" and d.js("return document.getElementById('home-btn').hidden;"), "embedded report chrome")
    check("Example." not in d.text("#notices"), "embedded report labelled as the example")


def case_opens_on_trigger(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2');", what="details")
    d.settle()
    check(d.js("return location.hash;") == "#sel=event%3Astudio%3Amain%3A7", d.js("return location.hash;"))
    check(details_title(d) == "Frame 7", details_title(d))
    body = d.text("#details")
    check("studio · main" in body, "trigger subtitle")
    check("trigger" in d.text("#details .kicker"), "trigger badge")
    check(f"+60.000000 ms{grouped(B + 60 * MS)} ns" in body, "exact long start timestamp")
    check(f"+143.000000 ms{grouped(B + 143 * MS)} ns" in body, "exact application finish")
    check("Application work (start → finish)83.00 ms" in body, "application phase")
    check("Submission → application finish200.00 µs" in body, "submission phase")
    check("Submission → presentation17.20 ms" in body, "presentation phase")
    check("Presented 85.00 ms after the expected time." in body, "deadline comparison from the reported expectation")
    check("Callback arrival is when the producer heard back" in body, "callback is not scanout")
    lane = d.js("""
        const el = document.querySelector('#rows .mark.sel[data-key="event:studio:main:7"]');
        const lane = el.parentElement.getBoundingClientRect(), r = el.getBoundingClientRect();
        return [r.left - lane.left, r.right - lane.left, lane.width];
    """)
    check(0 <= lane[0] < lane[1] <= lane[2], f"trigger not inside the opening view: {lane}")
    check(lane[1] - lane[0] > lane[2] * 0.3, f"trigger not zoomed to: {lane}")
    flags = d.js("return [...document.querySelectorAll('#ruler .flag span')].map(e => e.textContent);")
    check({"crossing", "cut", "finalized"} <= {n for f in flags for n in f.split(", ")}, f"incident flags {flags}")
    other = d.js("return document.querySelector('[data-key=\"event:studio:inspector:7\"]')?.className || '';")
    check("rel" not in other and "sel" not in other, "same sequence in another window was paired with the trigger")


def case_presentation_states(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2');", what="details")
    expect = {
        "event:studio:main:8": ("Pending", "Submitted, but no presentation was reported before the cut."),
        "event:studio:main:9": ("No timestamp", "The presentation callback arrived without a usable timestamp."),
        "event:loader:-:1": ("Unavailable", "This event kind has no presentation evidence."),
        "event:studio:main:10": ("Pending", "Not submitted: the application was still working at the cut."),
        "event:studio:main:0": ("Presented", "Clipped: start_ns."),
    }
    for key, (badge, text) in expect.items():
        select_hash(d, key)
        d.wait("return document.querySelector('#details .badge')?.textContent === arguments[0];", badge, what=f"{key} badge")
        check(text in d.text("#details"), f"{key}: {text!r} missing")
    select_hash(d, "event:studio:main:10")
    check("in flight" in d.text("#details .kicker") and "not submitted" in d.text("#details .kicker"), "in-flight badges")
    check(d.js("return document.querySelector('#rows .mark.sel').classList.contains('open');"), "in-flight frame not drawn open")
    select_hash(d, "event:studio:main:0")
    check(d.js("return document.querySelector('#rows .mark.sel').classList.contains('clip-l');"), "clipped start not drawn")
    select_hash(d, "event:studio:main:8")
    check("submitted" in d.text("#details .kicker"), "submitted pending badge")
    check(d.js("return !!document.querySelector('#rows .pl.p-pending');"), "pending presentation not drawn")


def case_linked_drilldown(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="trigger")
    body = d.text("#details")
    check("Task 1 ran 49.00 ms of 83.00 ms in 3 slices." in body, "linked task running time")
    conc = d.js("""
        const h = [...document.querySelectorAll('#details h3')].find(e => e.textContent.startsWith('Concurrent'));
        return [...h.parentElement.querySelectorAll('a')].map(a => a.textContent);
    """)
    check(conc == ["Task 3"], f"concurrent context {conc}")
    check("rel" not in d.js("return document.querySelector('#rows [data-key=\"slice:4\"]').className;"),
          "overlapping unrelated work highlighted as linked")
    check("rel" in d.js("return document.querySelector('#rows [data-key=\"slice:1\"]').className;"), "linked slice not highlighted")
    d.click(d.js("return [...document.querySelectorAll('#details a')].find(a => a.textContent === 'Task 1');"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 1';", what="task drilldown")
    check(d.js("return location.hash;") == "#sel=task%3A1", "task link is not addressable")
    d.click(d.js("return [...document.querySelectorAll('#details a')].find(a => a.textContent.includes('channel recv on Task 2'));"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Wait 1';", what="wait drilldown")
    check("Waiting onTask 2" in d.text("#details"), "explicit dependency link")
    d.call("POST", "/back", {})
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 1';", what="back to task")
    d.call("POST", "/back", {})
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="back to trigger")
    d.click(d.find("#rows [data-key=\"slice:4\"]"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'running slice 4';", what="clicked slice")
    check("WorkerWorker 3" in d.text("#details"), "slice worker link")
    select_hash(d, "slice:5")
    check("Workertid 101; no worker recorded" in d.text("#details"), "worker inferred from a bare tid")
    check("rel" not in d.js("return document.querySelector('#rows [data-key=\"worker:2\"]')?.className || '';"),
          "bare tid paired with a recycled worker")
    select_hash(d, "slice:2")
    check("Workernot reported" in d.text("#details"), "slice without thread identity attributed")


def case_cpu_samples(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="trigger")
    body = d.text("#details")
    check("5 samples; incomplete unwinds: 1 truncated_stack" in body, "sample status summary")
    leaves = d.js("""
        const h = [...document.querySelectorAll('#details h3')].find(e => e.textContent === 'Hottest leaf frames');
        return [...h.nextElementSibling.querySelectorAll('li')].map(li => li.textContent);
    """)
    check(leaves == ["parse_row4 · 80%", "memcpy1 · 20%"], f"leaf frames {leaves}")
    check(d.js("return document.querySelector('#details .tree summary').textContent;") == "main 5", "call tree root")
    d.click(d.js("return [...document.querySelectorAll('#details a')].find(a => a.textContent.endsWith('memcpy'));"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Sample 4';", what="sample drilldown")
    frames = d.js("return [...document.querySelectorAll('#details .stack li')].map(li => li.textContent);")
    check(frames == ["memcpy", "render_frame", "main"], f"stack order {frames}")
    d.press("\ue00c")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Session S1';", what="window details")
    check("CPU samplesrecorded" in d.text("#details") and "dropped" not in d.text("#details"), "unreported CPU counts shown")
    d.go(pages["partial"])
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="partial trigger")
    notices = d.text("#notices")
    check(notices.count("5 CPU samples dropped") == 1 and "10" not in notices and "samples_lost" not in notices,
          f"CPU loss counted twice: {notices!r}")
    check("40 CPU samples evicted from the rolling buffer." in notices and "3 application events evicted" in notices
          and "1 CPU stack truncated" in notices, notices)
    d.press("\ue00c")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Session S1';", what="partial window details")
    evidence = d.js("""
        const sec = [...document.querySelectorAll('#details h3')].find(e => e.textContent === 'Evidence').parentElement;
        return Object.fromEntries([...sec.querySelectorAll('dt')].map(dt => [dt.textContent, dt.nextElementSibling.textContent]));
    """)
    check(evidence.get("CPU samples") == "partial: samples were dropped or the sampler degraded", f"CPU status {evidence}")
    check(evidence.get("CPU samples dropped") == "5" and evidence.get("Application events evicted") == "3", f"counts {evidence}")
    check("Runtime events evicted" not in evidence and "Runtime events lost" not in evidence, f"absent counts shown {evidence}")
    check(evidence.get("CPU evicted through", "").startswith("+0.000000 ms"), f"eviction horizon {evidence}")
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="trigger")
    select_hash(d, "task:2")
    check("No CPU samples fall in this task. Sampling was on, but a missing sample does not prove a wait." in d.text("#details"),
          "absent samples under sampling")


def case_zoom_pan_range(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2');", what="details")
    d.press("0")
    d.settle()
    check(d.text("#readout") == "+0 ns – +200.00 ms (200.00 ms)", d.text("#readout"))
    d.press("w")
    d.settle()
    check(abs(readout_ns(d) - 100 * MS) < 1, d.text("#readout"))
    d.press("s", "s")
    d.settle()
    check(abs(readout_ns(d) - 300 * MS) < 1, d.text("#readout"))
    d.press("0")
    d.settle()
    lane = d.find("#ruler")
    d.actions({"type": "key", "id": "kbd", "actions": [{"type": "keyDown", "value": ""}, {"type": "pause"}, {"type": "keyUp", "value": ""}]},
              {"type": "wheel", "id": "wheel", "actions": [{"type": "pause"}, {"type": "scroll", "origin": lane, "x": 0, "y": 0, "deltaX": 0, "deltaY": -300}, {"type": "pause"}]})
    d.settle()
    width = readout_ns(d)
    check(width < 200 * MS * 0.7, f"ctrl+wheel did not zoom: {d.text('#readout')}")
    mid = d.text("#readout")
    check(mid.startswith("+") and "100" not in mid.split("–")[0][:3], mid)
    before = d.text("#readout")
    row = d.find("#rows .lane[aria-label='studio main']")
    d.actions({"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": [
        {"type": "pointerMove", "origin": row, "x": 0, "y": 0}, {"type": "pointerDown", "button": 0},
        {"type": "pointerMove", "origin": "pointer", "x": 120, "y": 0, "duration": 80}, {"type": "pointerUp", "button": 0}]})
    d.settle()
    check(d.text("#readout") != before and abs(readout_ns(d) - width) < 2, f"drag did not pan: {before} -> {d.text('#readout')}")
    d.press("0")
    d.settle()
    d.actions({"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": [
        {"type": "pointerMove", "origin": lane, "x": -100, "y": 0}, {"type": "pointerDown", "button": 0},
        {"type": "pointerMove", "origin": "pointer", "x": 160, "y": 0, "duration": 80}, {"type": "pointerUp", "button": 0}]})
    d.wait("return location.hash.startsWith('#range=');", what="ruler range selection")
    check(d.js("return document.querySelector('#details .kicker').textContent;") == "range", "range details")
    check("Running tasks" in d.text("#details"), "range summary")
    a, b = map(int, d.js("return location.hash.slice(7);").split(".."))
    check(B <= a < b <= B + 200 * MS, f"range bounds {a}..{b}")
    d.press("")
    d.wait("return !location.hash && document.querySelector('#details .kicker').textContent === 'window';", what="escape clears")


def case_keyboard_tracks(d, pages, _):
    d.go(pages["incident"])
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what="trigger")
    lane = d.js("return [...document.querySelectorAll('#rows .lane[role=listbox]')].find(l => l.getAttribute('aria-label') === 'studio main');")
    d.click(lane)
    d.press("")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 8';", what="arrow to next frame")
    check(d.js("return document.activeElement.getAttribute('aria-activedescendant');") == "mk-2-event:studio:main:8" or
          d.js("return document.activeElement.getAttribute('aria-activedescendant');").endswith("event:studio:main:8"),
          "active descendant follows selection")
    d.press("")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 0';", what="home")
    d.press("")
    check(d.js("return document.activeElement.getAttribute('aria-label');") == "loader -", "arrow down to next track")


def case_overview_keeps_outlier(d, pages, _):
    d.go(pages["dense"])
    d.wait("return document.querySelector('#overview .ob');", what="overview")
    d.settle()
    tallest = d.js("""
        const bars = [...document.querySelectorAll('#overview .ob')];
        const top = bars.reduce((a, b) => (b.getBoundingClientRect().height > a.getBoundingClientRect().height ? b : a));
        return [top.getAttribute('data-max'), top.getBoundingClientRect().height, bars.length];
    """)
    check(tallest[0] == "event:studio:main:1500", f"overview lost the outlier: {tallest}")
    check(d.text("#overview .ov-max") == "max 80.00 ms", d.text("#overview .ov-max"))
    groups = d.js("return [...document.querySelectorAll('#rows .grp')].map(g => +g.getAttribute('data-count')).reduce((a, b) => a + b, 0);")
    check(groups > 2000, f"narrow frames not grouped: {groups}")
    d.click(d.js("return [...document.querySelectorAll('#overview .ob')].find(b => b.getAttribute('data-max') === 'event:studio:main:1500');"))
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 1500';", what="overview click selects the exact outlier")
    check(readout_ns(d) < 400 * MS, f"overview click did not zoom: {d.text('#readout')}")
    d.press("0")
    d.settle()
    before = d.js("return location.hash;")
    grp = d.js("return document.querySelector('#rows .grp[data-count]');")
    d.click(grp)
    d.wait("return location.hash.startsWith('#sel=event') && location.hash !== arguments[0];", before, what="group click")
    d.settle()
    check(readout_ns(d) < 100 * MS, f"group click did not zoom in: {d.text('#readout')}")
    d.press("l")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 1500';", what="longest")


def case_empty(d, pages, _):
    d.go(pages["empty"])
    d.wait("return document.querySelector('#rows .empty-rows');", what="empty rows")
    check("No records between +0 ns and +1 ns. The window is empty." == d.text("#rows .empty-rows"), d.text("#rows .empty-rows"))
    check(d.text("#overview .ov-none") == "No events in this window", "empty overview")
    check(d.js("return document.querySelector('[data-act=trigger]').disabled && document.querySelector('[data-act=longest]').disabled;"), "disabled actions")
    check("Not recorded: events, tasks, CPU samples." in d.text("#notices"), d.text("#notices"))
    d.press("w", "a", "l", "t", "")
    d.settle()


def case_truncated_and_missing(d, pages, _):
    d.go(pages["truncated"])
    d.wait("return document.querySelector('#details h2');", what="details")
    notices = d.text("#notices")
    check("Truncated. The query stopped at 5000 rows." in notices, notices)
    check("Not recorded: CPU samples." in notices, notices)
    check("Trigger missing. The incident names event studio:main:7, which is not in this window." in notices, notices)
    check("Loss. 1 gap with 12 records lost, omitted or evicted." in notices, notices)
    check(details_title(d) == "Session S1", details_title(d))
    select_hash(d, "task:1")
    check("CPU samples were not recorded in this capture." in d.text("#details"), "absent sample evidence")
    select_hash(d, "task:999")
    check("Link target not found. task:999 is not in this timeline." in d.text("#notices"), d.text("#notices"))
    select_hash(d, "gap:1")
    check("Records12" in d.text("#details") and "Empty tracks here do not mean idle." in d.text("#details"), "gap details")


def case_deep_link(d, pages, _):
    d.go(pages["incident"] + "#sel=task%3A3")
    d.wait("return document.querySelector('#details h2')?.textContent === 'Task 3';", what="deep link")
    check("unknown (before the window)" in d.text("#details"), "unknown task start")


def case_malformed(d, pages, _):
    for i, (_, expected) in enumerate(malformed_cases()):
        d.go(pages[f"malformed-{i}"])
        d.wait("return document.querySelector('#landing-error [role=alert]');", what=f"refusal {i}")
        text = d.text("#landing-error")
        check(f"embedded timeline: {expected}" in text, f"case {i}: {text!r} lacks {expected!r}")
        check(d.js("return document.getElementById('main').hidden;"), f"case {i} rendered")


def case_hostile_text(d, pages, tmp):
    for how in ("embedded", "picked"):
        if how == "embedded":
            d.go(pages["hostile"])
        else:
            d.go(pages["raw"])
            picked = tmp / "hostile.json"
            picked.write_text(json.dumps(hostile_profile(), ensure_ascii=False))
            d.send_file(d.find("#file"), picked)
        d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what=f"{how} hostile trigger")
        d.settle()
        check(d.js("return window.__pwned === undefined;"), f"{how}: hostile text executed")
        check(d.js("return document.querySelectorAll('img, svg, iframe, b').length;") == 0, f"{how}: hostile markup became elements")
        check(d.js("return document.querySelectorAll('script').length;") == 2, f"{how}: extra script elements")
        labels = d.js("return [...document.querySelectorAll('#rows .label .name')].map(e => e.textContent);")
        check(HOSTILE["source"] in labels, f"{how}: hostile source not shown literally {labels}")
        check(d.text("#details .subtitle") == f"{HOSTILE['source']} · {HOSTILE['window']}", f"{how}: subtitle")
        check(f"Warning. {HOSTILE['warning']}" in d.text("#notices"), f"{how}: warning text")
        check(HOSTILE["frame"] in d.text("#details"), f"{how}: correlation text")
        select_hash(d, "wait:1")
        check(d.text("#details .subtitle") == HOSTILE["reason"], f"{how}: wait reason")
        select_hash(d, "sample:0")
        check(d.js("return document.querySelector('#details .stack li').textContent;") == HOSTILE["frame"], f"{how}: stack frame")
        check(d.js("return document.title;") == f"Hirsel timeline · {HOSTILE['window']}", f"{how}: title")
        check(d.js("return performance.getEntriesByType('resource').length;") == 0, f"{how}: network request")


def case_responsive(d, pages, _):
    for width, height in ((390, 844), (768, 1024), (1440, 900)):
        d.call("POST", "/window/rect", {"width": width, "height": height})
        d.go(pages["raw"])
        d.wait("return !document.getElementById('landing').hidden;", what=f"{width}px landing")
        m = d.js("""
            const r = (s) => document.querySelector(s).getBoundingClientRect();
            return {scroll: document.documentElement.scrollWidth, inner: innerWidth, open: r('#landing-open'), ex: r('#landing-example'), cmd: r('.cmd')};
        """)
        check(m["scroll"] <= m["inner"] and m["cmd"]["right"] <= m["inner"], f"{width}px: landing overflows {m}")
        side = m["ex"]["top"] < m["open"]["bottom"]
        check(side == (width > 640), f"{width}px: entry cards {'not ' if width > 640 else ''}side by side")
        check(min(m["open"]["height"], m["ex"]["height"]) >= 32, f"{width}px: entry buttons too small")
        d.go(pages["incident"])
        d.wait("return document.querySelector('#details h2')?.textContent === 'Frame 7';", what=f"{width}px")
        d.settle()
        m = d.js("""
            const r = (s) => document.querySelector(s).getBoundingClientRect();
            return {scroll: document.documentElement.scrollWidth, inner: innerWidth, tl: r('.timeline'), det: r('#details'),
                    lane: r('#ruler').width, sel: r('#rows .mark.sel')};
        """)
        check(m["scroll"] <= m["inner"], f"{width}px: horizontal page scroll {m['scroll']} > {m['inner']}")
        check(m["lane"] > 150, f"{width}px: lane too narrow {m['lane']}")
        check(m["det"]["height"] > 100 and m["det"]["width"] > 250, f"{width}px: details collapsed {m['det']}")
        stacked = m["det"]["top"] >= m["tl"]["bottom"] - 1
        check(stacked == (width <= 1000), f"{width}px: layout {'not ' if width <= 1000 else ''}stacked")
        check(m["sel"]["width"] > 20, f"{width}px: trigger too narrow {m['sel']}")
    d.call("POST", "/window/rect", {"width": 1280, "height": 900})


CASES = [case_network_control, case_landing_and_file_picker, case_raw_capture, case_example, case_opens_on_trigger, case_presentation_states, case_linked_drilldown,
         case_cpu_samples, case_zoom_pan_range, case_keyboard_tracks, case_overview_keeps_outlier, case_empty,
         case_truncated_and_missing, case_deep_link, case_malformed, case_hostile_text, case_responsive]


def pages_in(tmp, asset):
    docs = {"incident": json.dumps(incident_profile()), "dense": json.dumps(dense_profile()),
            "empty": json.dumps(empty_profile()), "hostile": json.dumps(hostile_profile(), ensure_ascii=False),
            "truncated": json.dumps(truncated_profile()), "partial": json.dumps(partial_cpu_profile())}
    for i, (text, _) in enumerate(malformed_cases()):
        docs[f"malformed-{i}"] = text
    pages = {}
    for name, text in docs.items():
        path = tmp / f"{name}.html"
        path.write_text(embed(asset, text), encoding="utf-8")
        pages[name] = path.as_uri()
    raw = tmp / "raw.html"
    raw.write_text(asset, encoding="utf-8")
    pages["raw"] = raw.as_uri()
    return pages


def scope_show(unit):
    out = subprocess.run(["systemctl", "--user", "show", unit, "-p", ",".join([*LIMITS, "MemoryPeak", "TasksCurrent"])],
                         capture_output=True, text=True, check=True).stdout
    return dict(line.split("=", 1) for line in out.splitlines() if "=" in line)


def real_report(d, report, timeline, tmp, summary):
    doc = json.loads(timeline.read_text(encoding="utf-8"))
    inc = doc.get("incident") if isinstance(doc, dict) else None
    check(isinstance(inc, dict) and inc.get("event_id"), "--timeline names no incident trigger")
    trigger = next((ev for ev in doc["events"] if ev["id"] == inc["event_id"]), None)
    check(trigger is not None, f"--timeline lacks its trigger event {inc['event_id']!r}")
    d.go(report.resolve().as_uri())
    d.wait("return document.querySelector('#details h2') || document.querySelector('#landing-error [role=alert]');",
           what="the report to render", timeout=30.0)
    check(not d.js("return document.getElementById('main').hidden;"), f"report refused: {d.text('#landing-error')!r}")
    embedded = d.js("return document.getElementById('hirsel-timeline').textContent;")
    check(json.loads(embedded) == doc, "the report embeds a different timeline than --timeline")
    d.settle()
    key = f"event:{inc['event_id']}"
    selected = lambda: d.js("return new URLSearchParams(location.hash.slice(1)).get('sel');")
    check(selected() == key, f"report opened on {selected()!r}, not the trigger {key!r}")
    check("trigger" in d.text("#details .kicker"), "trigger badge")
    check(d.js("return !!document.querySelector('#rows .mark.sel[data-key=\"' + CSS.escape(arguments[0]) + '\"]');", key),
          "trigger not selected in the timeline")
    trigger_text = d.text("#details")
    for field in ("start_ns", "submitted_ns", "end_ns", "presented_ns"):
        if trigger.get(field) is not None:
            check(f"{grouped(int(trigger[field]))} ns" in trigger_text, f"trigger {field} {trigger[field]} not shown exactly")
    readout_ns(d)
    ticks = d.js("return [...document.querySelectorAll('#ruler .tick span')].map(e => e.textContent);")
    bad = [t for t in ticks if not re.fullmatch(r"[+−][0-9]+(\.[0-9]+)? (ns|µs|ms|s)", t)]
    check(ticks and not bad, f"ruler labels are not numeric: {bad or ticks}")
    page = d.js("return document.body.innerText;")
    for word in ("NaN", "undefined", "Infinity", "[object"):
        check(word not in page, f"page shows {word!r}")
    d.press("")
    d.wait("return !new URLSearchParams(location.hash.slice(1)).get('sel');", what="selection to clear")
    check(inc["id"] in d.text("#details"), f"incident {inc['id']!r} not shown")
    d.call("POST", "/back", {})
    d.wait("return new URLSearchParams(location.hash.slice(1)).get('sel') === arguments[0];", key, what="back to the trigger")
    link = d.js("return [...document.querySelectorAll('#details a[href^=\"#sel=\"]')].find(a => a.getAttribute('href') !== location.hash) || null;")
    if link is not None:
        d.click(link)
        d.wait("return new URLSearchParams(location.hash.slice(1)).get('sel') !== arguments[0];", key, what="the linked record")
    else:
        other = next((ev for ev in doc["events"] if ev["id"] != trigger["id"]), None)
        check(other is not None, "no second record to select")
        select_hash(d, f"event:{other['id']}")
    d.settle()
    linked, linked_hash = selected(), d.js("return location.hash;")
    check(d.js("return !!document.querySelector('[data-key=\"' + CSS.escape(arguments[0]) + '\"]');", linked)
          or not linked.startswith("event:"), f"linked {linked!r} has no mark")
    linked_text = d.text("#details")
    d.call("POST", "/back", {})
    d.wait("return new URLSearchParams(location.hash.slice(1)).get('sel') === arguments[0];", key, what="back from the link")
    d.press("\ue00c")
    d.wait("return !new URLSearchParams(location.hash.slice(1)).get('sel');", what="selection to clear before picking")
    d.send_file(d.find("#file"), timeline.resolve())
    d.wait("return new URLSearchParams(location.hash.slice(1)).get('sel') === arguments[0] && document.querySelector('#details .kicker');",
           key, what="--timeline to open in the report", timeout=30.0)
    d.settle()
    check(d.text("#details") == trigger_text, "the picked --timeline shows the trigger differently from the report")
    d.js("location.hash = arguments[0];", linked_hash)
    d.settle()
    check(selected() == linked and d.text("#details") == linked_text,
          f"shared link {linked_hash} shows different details for the picked --timeline")
    summary.update(incident=inc["id"], trigger=key, linked=linked, notices=d.text("#notices"))


def run_cases(cases):
    for tool in ("chrome", "chromedriver"):
        if not (BROWSER / tool).is_file():
            sys.exit(f"viewer_browser: {BROWSER / tool} is missing; the host's Chrome for Testing pair is required")
    unit = f"hirsel-prof-viewer-{secrets.token_hex(6)}"
    command = ["systemd-run", "--user", "--scope", "--quiet", f"--unit={unit}", "-p", "TasksMax=256",
               "-p", "MemoryMax=4G", "-p", "MemorySwapMax=0", "-p", "RuntimeMaxSec=300", "-p", "AllowedCPUs=0-3",
               str(BROWSER / "chromedriver"), "--port=0"]
    results, failures = [], []
    driver = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    try:
        port = None
        for line in driver.stdout:
            m = re.search(r"started successfully on port (\d+)", line)
            if m:
                port = m[1]
                break
        if port is None:
            sys.exit("viewer_browser: ChromeDriver exited before listening")
        limits = scope_show(f"{unit}.scope")
        mismatch = {k: (limits.get(k), v) for k, v in LIMITS.items() if limits.get(k) != v}
        if mismatch:
            sys.exit(f"viewer_browser: scope limits differ from the host profile: {mismatch}")
        base = f"http://127.0.0.1:{port}"
        req = Request(base + "/session", method="POST", headers={"Content-Type": "application/json"}, data=json.dumps(
            {"capabilities": {"alwaysMatch": {"browserName": "chrome", "goog:loggingPrefs": {"browser": "ALL", "performance": "ALL"},
                                              "goog:chromeOptions": {"binary": str(BROWSER / "chrome"),
                                                                     "args": ["--headless=new", "--no-proxy-server", "--window-size=1280,900"]}}}}).encode())
        with urlopen(req, timeout=60) as r:
            session = json.load(r)["value"]
        d = Driver(base, session["sessionId"])
        try:
            for name, case in cases:
                try:
                    case(d)
                    errors = [e for e in d.logs() if e.get("level") == "SEVERE"]
                    if errors:
                        raise AssertionError(f"browser errors: {errors}")
                    sent = d.outbound()
                    if sent:
                        raise AssertionError(f"outbound requests: {sent}")
                    results.append(name)
                except Exception as e:  # noqa: BLE001
                    failures.append(f"{name}: {e}")
                    d.logs()
                    d.outbound()
        finally:
            d.call("DELETE", "")
        peaks = scope_show(f"{unit}.scope")
    finally:
        driver.terminate()
        driver.wait(timeout=20)
        subprocess.run(["systemctl", "--user", "stop", f"{unit}.scope"], capture_output=True)
    return {"chrome": session["capabilities"]["browserVersion"], "passed": results, "failed": failures,
            "memory_peak": peaks.get("MemoryPeak"), "tasks": peaks.get("TasksCurrent")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path, help="an HTML report written by the CLI, checked instead of the fixtures")
    parser.add_argument("--timeline", type=Path, help="the timeline JSON the report was written from")
    args = parser.parse_args()
    if (args.report is None) != (args.timeline is None):
        parser.error("--report and --timeline go together")
    with tempfile.TemporaryDirectory(prefix="hirsel-prof-viewer-") as tmp_name:
        tmp = Path(tmp_name)
        if args.report:
            summary = {}
            out = run_cases([("real_report", lambda d: real_report(d, args.report, args.timeline, tmp, summary))])
            out.update(summary)
            expected = 1
        else:
            pages = pages_in(tmp, asset_path().read_text(encoding="utf-8"))
            only = os.environ.get("VIEWER_CASE")
            out = run_cases([(c.__name__, lambda d, c=c: c(d, pages, tmp)) for c in CASES if not only or c.__name__ == only])
            expected = 1 if only else len(CASES)
    print(json.dumps(out, indent=1, ensure_ascii=False))
    if out["failed"] or len(out["passed"]) != expected:
        sys.exit(1)


if __name__ == "__main__":
    main()
