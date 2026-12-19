"""Check the real trust member and build a package with the pinned development shell."""
from hashlib import sha256
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import cli_dev_loop
from package_capture import capture
from package_shell_laws import FILES
from source_tools import ROOT, _read_regular_nofollow
from tools.compiler_cycle import development, session as producer
from tools.compiler_cycle.cache import NativeBuildCache
from tools.compiler_cycle.session import isolated_command


def verify_der(driver, kit, digest, work):
    """The core contract's Wycheproof DER corpus plus two independent mutations."""
    core = ROOT / "core/core"
    fixture = subprocess.check_output([sys.executable, "-B", core / "tests/vectors/p256/generate.py"])
    laws = (core / "tests/p256.hirsel").read_bytes().split(b"// SV10.", 1)[0]
    entry = b"""
fn main() -> i64 {
    assert(sv6_wycheproof_der() == 0)
    assert(sv8_strict_der())
    let (key, msg, take sig) = wycheproof_der_tc5()
    let mut bad = take sig
    bad[69] = bad[69] ^ 1u8
    assert(!p256.verify_der(key, msg, bad))
    assert(!p256.verify_der(key, msg, b"0"))
    42
}
"""
    units = [("core." + module, (core / (module + ".hirsel")).read_bytes())
             for module in ("verify_hash", "verify_field", "verify_ecdsa", "p256")]
    main = ("main", fixture + laws + entry)
    image = work / "der"
    result = producer.fresh_layout(driver, kit, [*units, main], image, expected_sha256=digest)
    assert result["rc"] == 0, result
    run = subprocess.run(isolated_command(image), capture_output=True, env={})
    assert (run.returncode, run.stdout, run.stderr) == (42, b"", b""), run
    module, body = units[-1]
    changed = (module, body.replace(b"DER signature", b"Der signature", 1))
    assert changed != units[-1]
    for i, rejected in enumerate(([main], [*units[:-1], changed, main])):
        dest = work / f"refused-{i}"
        result = producer.fresh_layout(driver, kit, rejected, dest, expected_sha256=digest)
        assert result["rc"] == (70 if i == 0 else 65) and not dest.exists(), result
    print("Wycheproof P-256 DER, flipped bit, malformed input, missing and changed verifier passed", flush=True)


def exercise(cache, work):
    driver = work / "driver"
    pin = producer.cached_driver(cache, ROOT / "compiler", driver)
    assert sha256(driver.read_bytes()).hexdigest() == pin.digest
    shell, descriptor = development.open_development(work)["kit"]
    verify_der(driver, (shell, descriptor), pin.digest, work)
    tools = cli_dev_loop.toolchain(work, (shell, descriptor))
    std = (tools / "std@1.capture").read_bytes()
    standard = (tools / "std@1.sha256").read_text().strip()
    assert sha256(std).hexdigest() == standard

    def request(mode, member, files, *flags, desc=None, status=0):
        raw = capture(files)
        args = ["--package", member, sha256(raw).hexdigest()]
        if mode != "capture-paths" and member == "trust":
            args.extend(["--std", str(len(std)), standard])
            raw = std + raw
        if desc is not None:
            args.extend(["--shell", str(len(shell)), "--descriptor", desc])
            raw = shell + raw
        result = subprocess.run([*isolated_command(driver), mode, *args, *flags],
                                input=raw, capture_output=True, env={})
        assert result.returncode == status, (mode, flags, result.returncode, result.stderr)
        assert not (result.stdout if status else result.stderr)
        return result.stderr if status else result.stdout

    def gather(*flags):
        root = ROOT / "core/hosts"
        files = {"hirsel.hcfg": _read_regular_nofollow(root / "hirsel.hcfg")}
        for header in ("manifests", "sources std@1"):
            tag, *paths = request("capture-paths", "trust", files, *flags).decode().splitlines()
            assert tag == header
            for name in paths:
                assert name not in files and set(name.split("/")).isdisjoint({"", ".", ".."})
                files[name] = _read_regular_nofollow(root / name)
        return files

    checked = request("check", "trust", gather())
    assert checked.startswith(b"accepted: 1 files, ")
    files = gather("--test")
    tests = request("test", "trust", files, "--list").decode().splitlines()
    declared = re.findall(r"^@test\s+fn\s+(\w+)\(", files["trust/laws.hirsel"].decode(), re.M)
    assert len(tests) == len(set(tests)) == len(declared) == 7
    assert tests == sorted("local/trust_host@1/trust_host/" + name for name in declared)

    source = b"""pub fn run() -> Result[(), Exit] {
    if target.os != (Linux : target.Os) { return Error(Exit(status: 1)) }
    if target.arch == (X86_64 : target.Arch) { return Error(Exit(status: 42)) }
    Error(Exit(status: 43))
}
"""
    app = {**FILES, "app/entry.hirsel": source}
    request("check", "app", app)
    assert request("standalone", "app", app, desc="0" * 64, status=70) == (
        b"standalone layout refused: shell descriptor differs from pin\n")
    image = work / "platform"
    image.write_bytes(request("standalone", "app", app, desc=descriptor))
    image.chmod(0o500)
    machine = int.from_bytes(shell[18:20], "little")
    assert image.read_bytes()[18:20] == shell[18:20]
    run = subprocess.run(isolated_command(image), input=b"", capture_output=True, env={})
    assert (run.returncode, run.stdout, run.stderr) == ({62: 42, 183: 43}[machine], b"", b"")
    print(pin.digest, checked.decode().strip(), len(tests), "trust tests listed, package exit", run.returncode)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open(Path(sys.argv[1])) as cache:
        exercise(cache, Path(tmp))
