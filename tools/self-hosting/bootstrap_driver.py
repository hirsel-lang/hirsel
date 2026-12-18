"""Check both hosted clients and the no-driver refusal in an offline kit."""

import hashlib
import json
from pathlib import Path
import subprocess
from typing import Any

from bootstrap import BWRAP, sha256 as sha256_file

DRV6_SPEC_REV = "f9b19570d0e495e18918f77fe815094a24c89a1a"
DRV6_CLIENTS = (("alpha", 11), ("beta", 22))
DRV6_SHAPE_DEP = '("shape", Path(package: "local/shape", major: 1, path: "../shape", authority: []))'


def _drv6_manifest(name: str, fields: str) -> str:
    return (
        f'pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.6.0", '
        f"charge: ChargeV1, {fields})\n"
    )


def _drv6_fixture_files() -> dict[str, str]:
    files = {
        "hirsel.hcfg": 'pkg_v1.Workspace(members: ["shape", "driver", "alpha", "beta"])',
        "shape/hirsel.hcfg": _drv6_manifest(
            "local/shape",
            'sources: [("shape.hirsel", "shape")], dependencies: [],\n'
            '        provider: Some(Provider(version: 1, phases: ["describe", "prepare", "serve"], resources: [])),',
        ),
        "shape/shape.hirsel": (
            "pub type Config { tag: u8 }\n\n"
            "pub fn make(tag: u8) -> Config { Config(tag: tag) }\n\n"
            "pub type Stamped { clock: Clock, bump: own fn(u8) -> u8 }\n\n"
            "pub fn stamp(clock: Clock, by: u8) -> Stamped { Stamped(clock: clock, bump: fn(x: u8) -> u8 { x + by }) }\n"
        ),
        "driver/hirsel.hcfg": _drv6_manifest(
            "local/driver",
            f'sources: [("main.hirsel", "main")], dependencies: [{DRV6_SHAPE_DEP}, ("client", Open)], '
            "program: Some(Program(\n"
            '            entry: Some(Hosted(key: "serve", produce: Some("client.main.configure"))),\n'
            '            protocol: Some(Protocol(provider: "shape", version: 1,\n'
            '                references: [("code", "client.main.code")])),\n'
            "            exports: Some([\n"
            '                ("serve", Export(role: Host, function: "serve")),\n'
            '                ("prepare", Export(role: Host, function: "prepare")),\n'
            '                ("describe", Export(role: Host, function: "describe")),\n'
            "            ]),\n"
            "        )),",
        ),
        "driver/main.hirsel": (
            "pub fn serve(clock: Clock, take config: shape.Config) -> Result[(), Exit] {\n"
            "    let _ = host.wall_ms(clock)\n"
            "    if config.tag == client.main.code() { Ok(()) } else { Error(Exit(status: 1u8)) }\n"
            "}\n\n"
            "pub fn describe() -> u8 { client.main.code() }\n\n"
            "pub fn prepare(clock: Clock) -> Result[(), Exit] {\n"
            "    let _ = host.wall_ms(clock)\n"
            "    let _ = client.main.code()\n"
            "    Ok(())\n"
            "}\n"
        ),
    }
    for name, code in DRV6_CLIENTS:
        files[f"{name}/hirsel.hcfg"] = _drv6_manifest(
            f"local/{name}",
            f'sources: [("main.hirsel", "main")], dependencies: [{DRV6_SHAPE_DEP}],\n'
            "                program: Some(Program(grants: Some([Clock, Random]), driver: Some(Path(\n"
            '                    package: "local/driver", major: 1, path: "../driver", authority: [Clock, Random])))),',
        )
        files[f"{name}/main.hirsel"] = (
            f"pub fn code() -> u8 {{ {code}u8 }}\n\n"
            "pub fn configure(random: Random) -> Result[shape.Config, Exit] {\n"
            "    Ok(shape.make(code()))\n"
            "}\n"
        )
    return files


DRV6_FIXTURE_SHA256 = "d95e1eab1289db129efabd2579aebcaa909ea9a6c930cd974397baddc0b53e34"


def _drv6_expected(client: str) -> dict[str, Any]:
    """Expected identities for one hosted client."""
    return {
        "status": "checked",
        "target": f"local/{client}@1",
        "driver": {"package": "local/driver@1", "client_alias": "client"},
        "entry": {"kind": "hosted", "key": "serve", "definition": "local/driver@1/main/serve"},
        "uses": [
            {
                "key": "code",
                "selector": "client.main.code",
                "evidence": "checked",
                "definition": f"local/{client}@1/main/code",
                "signature": "pub fn code() -> u8",
                "line": 1,
            }
        ],
        "producer": {
            "selector": "client.main.configure",
            "evidence": "checked",
            "definition": f"local/{client}@1/main/configure",
            "signature": "pub fn configure(random: Random) -> Result[shape.Config, Exit]",
            "line": 3,
        },
        "exports": [
            {"key": "describe", "call": "host", "phase": "offline"},
            {"key": "prepare", "call": "host", "phase": "launch"},
            {"key": "serve", "call": "host", "phase": "primary"},
        ],
        "grant_slots": [
            {"function": "local/driver@1/main/serve", "parameter": "clock", "ordinal": 0},
            {"function": f"local/{client}@1/main/configure", "parameter": "random", "ordinal": 0},
        ],
        "projections": [{"key": "prepare", "receives": ["clock"]}],
        "protocol": {"provider": "shape", "registration": "awaiting_host_describe"},
    }


def _get(obj: Any, *path: Any) -> Any:
    for key in path:
        if isinstance(key, int):
            if not isinstance(obj, list) or key >= len(obj):
                return None
        elif not isinstance(obj, dict):
            return None
        obj = obj[key] if isinstance(key, int) else obj.get(key)
    return obj


def _drv6_project(view: Any) -> dict[str, Any]:
    """Project an `inspect --driver --json` result onto the law's asserted fields.

    Absent fields project to None, so a missing identity never matches."""
    uses = _get(view, "uses")
    exports = _get(view, "exports")
    slots = _get(view, "grants", "slots")
    return {
        "status": _get(view, "status"),
        "target": _get(view, "target"),
        "driver": {
            "package": _get(view, "driver", "package"),
            "client_alias": _get(view, "driver", "client_alias"),
        },
        "entry": {
            "kind": _get(view, "entry", "kind"),
            "key": _get(view, "entry", "key"),
            "definition": _get(view, "entry", "function", "definition"),
        },
        "uses": None
        if not isinstance(uses, list)
        else [
            {
                "key": _get(u, "key"),
                "selector": _get(u, "selector"),
                "evidence": _get(u, "evidence"),
                "definition": _get(u, "resolved", "definition"),
                "signature": _get(u, "resolved", "signature"),
                "line": _get(u, "resolved", "site", "line"),
            }
            for u in uses
        ],
        "producer": {
            "selector": _get(view, "producer", "selector"),
            "evidence": _get(view, "producer", "evidence"),
            "definition": _get(view, "producer", "resolved", "definition"),
            "signature": _get(view, "producer", "resolved", "signature"),
            "line": _get(view, "producer", "resolved", "site", "line"),
        },
        "exports": None
        if not isinstance(exports, list)
        else sorted(
            ({"key": _get(e, "key"), "call": _get(e, "call"), "phase": _get(e, "phase")} for e in exports),
            key=lambda e: str(e["key"]),
        ),
        "grant_slots": None
        if not isinstance(slots, list)
        else [
            {"function": _get(s, "function"), "parameter": _get(s, "parameter"), "ordinal": _get(s, "ordinal")}
            for s in slots
        ],
        "projections": _get(view, "grants", "projections"),
        "protocol": {
            "provider": _get(view, "protocol", "provider"),
            "registration": _get(view, "protocol", "registration"),
        },
    }


def _drv6_diff(expected: Any, actual: Any, path: str = "") -> list[str]:
    if isinstance(expected, dict) and isinstance(actual, dict):
        out: list[str] = []
        for key in expected:
            out += _drv6_diff(expected[key], actual.get(key), f"{path}.{key}")
        return out
    if isinstance(expected, list) and isinstance(actual, list) and len(expected) == len(actual):
        out = []
        for i, (e, a) in enumerate(zip(expected, actual)):
            out += _drv6_diff(e, a, f"{path}[{i}]")
        return out
    return [] if expected == actual else [f"{path or '.'}: expected {expected!r}, got {actual!r}"]


def materialize_drv6_fixture(root: Path) -> str:
    """Write the pinned DRV-6 fixture under root and return its verified digest."""
    for rel, text in _drv6_fixture_files().items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    h = hashlib.sha256()
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        h.update(f"{path.relative_to(root).as_posix()}\0{sha256_file(path)}\n".encode("utf-8"))
    digest = h.hexdigest()
    if digest != DRV6_FIXTURE_SHA256:
        raise ValueError(f"DRV-6 fixture digest {digest} != pinned {DRV6_FIXTURE_SHA256}")
    (root / "packages").mkdir()
    return digest



def probe_drv6(kit, probe_dir, runtime):
    ws = probe_dir / "fixture"
    fixture = materialize_drv6_fixture(ws)
    runs = []
    sandbox = [BWRAP, "--unshare-all", "--clearenv", "--die-with-parent", "--new-session",
               "--ro-bind", kit, "/kit", "--bind", ws, "/fixture", "--chdir", "/fixture",
               "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--setenv", "HOME", "/tmp",
               "--setenv", "HIRSEL_NO_RESIDENT", "1", "--setenv", "HIRSEL_OFFLINE", "1"]
    for path, dest in runtime:
        sandbox.extend(["--ro-bind", path, dest])

    def run(package):
        argv = ["/kit/hirsel", "inspect", package, "--driver", "--json",
                "--package-store", "/fixture/packages", "--offline"]
        proc = subprocess.run([*sandbox, "--", *argv], env={}, stdin=subprocess.DEVNULL,
                              capture_output=True, text=True)
        try:
            envelope = json.loads(proc.stdout)
        except json.JSONDecodeError:
            envelope = None
        runs.append({"argv": argv, "rc": proc.returncode,
                     "stdout_sha256": hashlib.sha256(proc.stdout.encode()).hexdigest()})
        return proc, envelope

    def fail(code, reason):
        raise ValueError(f"{code}: {reason}")

    for client, _ in DRV6_CLIENTS:
        proc, envelope = run(client)
        combined = f"{proc.stdout}\n{proc.stderr}"
        if "unknown option `--driver`" in combined or "unknown option '--driver'" in combined:
            fail("missing_drv6_support", f"seed rejects `inspect {client} --driver` (rc={proc.returncode})")
        if proc.returncode != 0 or not isinstance(envelope, dict):
            fail("missing_drv6_support",
                 f"`inspect {client} --driver --json` rc={proc.returncode}: {proc.stderr.strip()[-400:]}")
        if envelope.get("command") != "inspect" or envelope.get("exit") != 0:
            fail("drv6_identity_mismatch", f"{client}: envelope is not a successful inspect")
        diffs = _drv6_diff(_drv6_expected(client), _drv6_project(envelope.get("result")))
        runs[-1]["identity_diffs"] = diffs
        if diffs:
            fail("drv6_identity_mismatch", f"{client}: " + "; ".join(diffs[:6]))

    proc, envelope = run("shape")
    message = str(_get(envelope, "error", "message") or proc.stderr)
    if proc.returncode != 2 or "local/shape@1 selects no driver" not in message:
        fail("drv6_identity_mismatch",
             f"package selecting no driver was not refused (rc={proc.returncode}): {message[-300:]}")
    return {"spec_rev": DRV6_SPEC_REV, "fixture_sha256": fixture, "runs": runs}
