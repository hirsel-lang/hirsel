"""Private Exec preparation against a real offline installer lease. No child is run."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import installer_download as install
from installer_catalog_fixture import TARGET, build_synthetic_authority, pub_bytes

UNITS = [
    ("cli_generation", "generation"), ("hirsel_install", "installer"),
    ("hirsel_install_download", "installer"), ("hirsel_install_provenance", "provenance"),
    ("hirsel_install_statements", "catalog"), ("hirsel_install_catalog", "catalog"),
    ("hirsel_install_worker", "worker"), ("cli_publish_minimum", "minimum"),
    ("minimum_profile", "worker"), ("minimum_profile_laws", "worker"),
    ("minimum_profile_entry", "main"),
]


def fixture(work):
    home = work / "home"
    state = home / ".install"
    (state / "inventories").mkdir(parents=True)
    (work / "catalog/tags").mkdir(parents=True)
    auth = build_synthetic_authority(install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    (work / "root.pub").write_bytes(pub_bytes(auth["root"]))
    (work / "catalog/keys.json").write_bytes(auth["keys_env"])
    raw, record = auth["rec2"]
    (work / "catalog/tags/v1.2.3.json").write_bytes(raw)
    owner = "12" * 16
    (state / "owner.json").write_text(json.dumps(dict(v=2, install_id=owner)))
    (state / f"lease-{install.SHA}").touch(mode=0o400)
    folder = home / "toolchains" / install.TAG / TARGET / install.SHA
    folder.mkdir(parents=True)
    (folder / "install-receipt.json").write_text(json.dumps(dict(
        v=1, product="hirsel", install_id=owner, method="standalone",
        installed_by="hirsel toolchain", version="1.2.3", target=TARGET,
        archive_sha256=install.SHA, prefix="/work/home", path=dict(policy="no-modify", status="skipped"),
    )))
    image = folder / "hirsel"
    image.write_bytes(b"synthetic inventory image" * 4000)
    digest = sha256(image.read_bytes()).hexdigest()
    rows = json.dumps([dict(path="hirsel", kind="file", executable=73, sha256=digest)]).encode()
    (state / "inventories" / f"{install.SHA}.json").write_bytes(rows)
    history = state / f"generation-{sha256(install.TAG.encode()).hexdigest()}.json"
    history.write_text(json.dumps(dict(tag=install.TAG, archive=install.SHA,
                                      inventory=sha256(rows).hexdigest(), record=record, compiler_leases=True)))
    changed = json.loads(history.read_text())
    changed["record"] = "ee" * 32
    (state / "changed").write_text(json.dumps(changed))
    return image


def exercise(driver, root):
    image = fixture(root / "work")
    exe = install.build(driver, root, UNITS, 'Dir(".")', client=install.ROOT / "core/net_client")
    original = image.read_bytes()
    work = root / "work"
    before = set(work.iterdir())
    for mode in ["bound", "error", "version", "substituted", "stale"]:
        if mode == "substituted":
            image.write_bytes(b"!" + image.read_bytes()[1:])
        else:
            image.write_bytes(original)
        result = install.offline(exe, root / "work", mode)
        assert set(work.iterdir()) == before, mode
        assert (result.returncode, result.stdout, result.stderr) == (0, b"", b""), result
    print("minimum preparation verified lease lifetime, exact profile, stale record and substituted image refusals")
    replay_laws(driver, root)


def replay_laws(driver, root):
    expired = """fn expired(e: Exec, take tagged: TaggedCompiler, parent: Dir, platform: generation.Platform) waits {
    finish_tagged(take tagged)
    let _ = check_minimum(e, take tagged, parent, (1, 2, 3), b"proof", platform, b"/work/home")
}
"""
    reuse = """fn reused(e: Exec, take tagged: TaggedCompiler, parent: Dir, platform: generation.Platform) waits {
    let _ = check_minimum(e, take tagged, parent, (1, 2, 3), b"proof", platform, b"/work/home")
    let _ = check_minimum(e, take tagged, parent, (1, 2, 3), b"proof", platform, b"/work/home")
}
"""
    replay = """fn replay(e: Exec, take prepared: Minimum) waits {
    let _ = run_minimum(e, take prepared)
    let _ = run_minimum(e, take prepared)
}
"""
    for arg, bad in [("tagged", expired), ("tagged", reuse), ("prepared", replay)]:
        (root / "consumer/minimum_profile_laws.hirsel").write_text(
            (install.SOURCES / "minimum_profile_laws.hirsel").read_text() + bad)
        cli, flags = driver
        r = subprocess.run([cli, "build", root / "consumer", *flags, "-o", root / "replay"], capture_output=True)
        assert r.returncode and f"`{arg}`".encode() in r.stderr and b"moved" in r.stderr, r.stderr[:800]
    print("lease and prepared row replay rejected by ownership checking")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        exercise((sys.argv[1], sys.argv[2:]), Path(tmp))
