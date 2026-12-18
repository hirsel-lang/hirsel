"""Signed generation cases in the upgrade apply harness."""
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tarfile

if __name__ == "__main__":
    sys.path[:0] = [str(Path(__file__).resolve().parents[2]),
                    str(Path(__file__).resolve().parents[1] / "toolchain-dist" / "fixtures")]

from synthetic_releases import RESOURCE, write_release
from upgrade_read import snapshot
from product import installer, inventory_v1, load, minimum_roles


def signed_launcher_law(root, target, launcher, fault, worker, versions):
    """A qualification grant must never authorize the installed production launcher."""
    import base64
    import shlex
    import signal
    import time
    A, B, C = versions

    assets = root / "assets"
    catalog = root / "catalog"
    prefix = root / "managed"
    bin_dir = root / "bin"
    for path in (assets, catalog / "tags", catalog / "records", bin_dir):
        path.mkdir(parents=True)
    environment = dict(HOME=str(root), HIRSEL_HOME=str(prefix), XDG_RUNTIME_DIR=str(root / "runtime"),
                       PATH=f"{bin_dir}:/usr/bin:/bin", LC_ALL="C")
    def openssl(*args):
        return subprocess.check_output(["openssl", *map(str, args)], cwd=root)
    def key(name):
        secret = root / name
        openssl("genpkey", "-algorithm", "ED25519", "-out", secret)
        der = openssl("pkey", "-in", secret, "-pubout", "-outform", "DER")
        assert der[:-32] == bytes.fromhex("302a300506032b6570032100")
        return secret, der[-32:]
    def signed(domain, payload, keypair):
        raw = json.dumps(payload, separators=(",", ":")).encode()
        message = root / "signing-input"
        message.write_bytes(b"hirsel.release." + domain + b".v2\0" + raw)
        signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", keypair[0], "-in", message)
        return sha256(raw).hexdigest(), json.dumps(dict(key_id=sha256(keypair[1]).hexdigest(),
            payload=base64.b64encode(raw).decode(), signature=base64.b64encode(signature).decode()))
    root_key, delegate = key("qualification-root.pem"), key("qualification-delegate.pem")
    public = root / "qualification-root.pub"
    public.write_bytes(root_key[1])
    keys = catalog / "keys.json"
    def authorization(sequence, grants):
        return signed(b"keys", dict(schema=2, sequence=sequence, keys=grants), root_key)[1]
    grant = dict(role="record", scope="*", public_key=base64.b64encode(delegate[1]).decode())
    embedded = root / "qualification-grants.json"
    helper = assets / f"hirsel-launcher-{target}"
    shutil.copyfile(launcher, helper)
    worker_name = f"hirsel-install-{target}"
    shutil.copyfile(worker, assets / worker_name)
    helpers = [dict(role=role, host=target, name=path.name, sha256=sha256(path.read_bytes()).hexdigest())
               for role, path in (("launcher",helper),("worker", assets / worker_name))]
    projects = {}
    digests = {}
    records = {}
    # A distribution may replace its launcher independently of the selected project.
    first_image = helper.read_bytes()
    update_image = first_image + b"qualified-test-image"
    pointer_key = key("qualification-pointer.pem")
    def publish_pointers(**slots):
        now = int(time.time())
        def pointer(name):
            version = slots.get(name)
            return version and json.loads(signed(b"pointer", dict(schema=2,sequence=1,valid_from=now-60,
                expires=now+3600,selector=name,tag="v"+version,record_sha256=digests[version]),pointer_key)[1])
        (catalog / "channels.json").write_text(json.dumps({name: pointer(name) for name in ("latest","stable","pre")}))
    pointer_grant = dict(role="pointer",scope="*",public_key=base64.b64encode(pointer_key[1]).decode())
    keys.write_text(authorization(1,[grant,pointer_grant]))
    embedded.write_bytes(keys.read_bytes())
    # Certificate role in the v1 product that shipped the package-based host.
    bundled_packages = [f"core-packages/{name}-1.hpkg" for name in
                        ("certs", "acme", "dns_cloudflare", "dns_route53")]
    def bundled_files(archive):
        for name in bundled_packages:
            archive.addfile(tarfile.TarInfo(name))
    def bundled_role(inventory):
        roles = inventory["roles"]
        roles["certificates"] = sorted([*roles["certificates"], *bundled_packages])
    for version in (A, B, C):
        solo = root / version
        def native(archive):
            source = Path(os.environ["HIRSEL_UPGRADE_TEST_DRIVER"])
            member = tarfile.TarInfo("native/hirsel")
            member.mode, member.size = 0o755, source.stat().st_size
            with source.open("rb") as stream:
                archive.addfile(member, stream)
            manifest = b"InvalidLateSibling(\n"
            member = tarfile.TarInfo("late-project/hirsel.hcfg")
            member.mode, member.size = 0o644, len(manifest)
            archive.addfile(member, io.BytesIO(manifest))
        changes = {}
        if version in (A, B):
            changes["extra"] = native
        if version == C:
            # A different v1 release can ship a different LLVM soname and extra role members.
            host = load()["hosts"][target]
            llvm = "lib/libLLVM.so.99" if "linux_floor" in host else "lib/libLLVM.99.dylib"
            def extended_inventory(inventory):
                assembly = inventory["roles"]["assembly"]
                assembly.remove(host["llvm_library"])
                inventory["roles"]["assembly"] = sorted([*assembly, llvm])
                inventory["roles"]["platform"] = sorted([*inventory["roles"]["platform"], RESOURCE])
                inventory["roles"]["fleet"].remove("libexec/hirsel/fleet_redeem")
                bundled_role(inventory)
            def library(archive):
                data = b"Synthetic LLVM for a different release"
                member = tarfile.TarInfo(llvm)
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))
                bundled_files(archive)
            changes.update(omit=[host["llvm_library"], "libexec/hirsel/fleet_redeem"], edit_inventory=extended_inventory, extra=library)
        sums = write_release(solo, version, (target,), **changes)
        tag = f"v{version}"
        archive = next(solo.glob("*.tar.gz"))
        host = dict(name=archive.name, size=archive.stat().st_size, host=target, targets=[target],
                    assets=helpers, sha256=sha256(archive.read_bytes()).hexdigest())
        shutil.copyfile(archive, assets / archive.name)
        if version == C:
            host["assets"] = [{**a,"sha256":sha256(update_image).hexdigest()} if a["role"] == "launcher"
                              else a for a in helpers]
        record = dict(schema=3, tag=tag, commit="0"*40, published_at=1700000000,
                      sums_sha256=sha256(sums).hexdigest(), hosts=[host],
                      **{"class": "pre" if "-" in version else "stable"})
        records[version] = record
        digest, envelope = signed(b"record",record,delegate)
        (catalog / "tags" / f"{tag}.json").write_text(envelope)
        (catalog / "records" / f"{digest}.json").write_text(envelope)
        project = root / f"project-{version}"
        project.mkdir()
        (project / "hirsel.hcfg").write_text(f'pkg_v1.Package(future: Extension(42), toolchain: '
            f'Some(ToolchainPin(request: "{version}", release: "{version}", record_sha256: "{digest}")))')
        projects[version], digests[version] = project, digest

    qualification = [fault, "qualify", public, embedded, catalog, assets, "--"]
    def command(args, code=0, cwd=root, input=None, pass_fds=(), **env):
        done = subprocess.run(args,cwd=cwd,env={**environment, **env},input=input,capture_output=True,text=True,timeout=120,
                              pass_fds=pass_fds)
        assert done.returncode == code, (args,done.returncode,done.stdout,done.stderr)
        return done
    def run(*args, **kwargs):
        return command(["hirsel",*args],**kwargs)
    installed = prefix / "bin/hirsel"
    def install(home, *args, code=0, base=qualification, **env):
        return command([*base,"--as-worker","install","--prefix",home,"--no-modify-path",*args],code=code,**env)
    # Run hosted validation through the shell, worker, managed link and
    # compiler under a fixture-only root.
    validation = root / "validate-release"
    tag = "v9.3.0"
    write_release(validation, tag[1:], (target,))
    archive = validation / f"hirsel-{tag}-{target}.tar.gz"
    image = validation / f"hirsel-launcher-{target}"
    launcher_call = shlex.join(map(str, [*qualification, "--as-launcher"]))
    image.write_text(f'#!/bin/sh\nexec {launcher_call} "$HOME/.hirsel/bin/hirsel" "$@"\n')
    bootstrap = validation / worker_name
    worker_call = shlex.join(map(str, [*qualification, "--as-worker"]))
    bootstrap.write_text(f"""#!/bin/sh
set -eu
{worker_call} "$@"
public=$HOME/.hirsel/bin/hirsel
image=$HOME/.hirsel/bin/$(readlink "$public")
case "${{VALIDATION_DAMAGE-}}" in
    absent) rm "$image" ;;
    escape) mv "$image" "$HOME/outside"; ln -sf "$HOME/outside" "$public" ;;
    substitute) printf '\n# substituted launcher\n' >> "$image" ;;
    substituted-link) cp "$image" "$image.other"; ln -sf "$(readlink "$public").other" "$public" ;;
    wrong-record) printf '{{"record":"%064d","previous":null}}\n' 0 > "$HOME/wrong"
        mv "$HOME/wrong" "$HOME/.hirsel/.install/default.json" ;;
    missing-archive) mv "$HOME/.hirsel/toolchains" "$HOME/missing" ;;
esac
""")
    # Use the same signed archive and launcher bytes the worker will fetch.
    for path in (archive, image):
        shutil.copyfile(path, assets / path.name)
    script = validation / "install.sh"
    script.write_text(installer({target: load()["hosts"][target]}, tag, validation))
    checks = {path.name: sha256(path.read_bytes()).hexdigest() for path in (archive, image, bootstrap, script)}
    body = "".join(f"{digest}  {name}\n" for name, digest in checks.items()).encode()
    (validation / "SHA256SUMS").write_bytes(body)
    entry = dict(records[A]["hosts"][0], name=archive.name, size=archive.stat().st_size,
                 sha256=checks[archive.name],
                 assets=[dict(asset, sha256=checks[asset["name"]]) for asset in helpers])
    record = dict(schema=2, tag=tag, commit="0" * 40, published_at=1700000000,
                  sums_sha256=sha256(body).hexdigest(), hosts=[entry], **{"class": "stable"})
    validation_digest, wire = signed(b"record", record, delegate)
    (catalog / "tags" / f"{tag}.json").write_text(wire)
    (catalog / "records" / f"{validation_digest}.json").write_text(wire)

    gh = bin_dir / "gh"
    gh.write_text("""#!/bin/sh
set -eu
[ "$1 $2 $3 $4 $5 $6" = "release download v9.3.0 --repo hirsel-lang/hirsel --dir" ]
out=$7
shift 7
while [ "$#" -gt 0 ]; do
    [ "$1" = -p ]
    cp "$VALIDATION_ASSETS/$2" "$out/$2"
    shift 2
done
""")
    curl = bin_dir / "curl"
    curl.write_text("""#!/bin/sh
set -eu
for url do :; done
[ "$url" = "https://github.com/hirsel-lang/hirsel/releases/download/v9.3.0/$VALIDATION_WORKER" ]
cat "$VALIDATION_ASSETS/$VALIDATION_WORKER"
""")
    gh.chmod(0o755)
    curl.chmod(0o755)
    validator = Path(__file__).resolve().parents[1] / "toolchain-dist/validate-install"
    for damage, reason in (
        ("", ""),
        ("absent", "expected a regular file"),
        ("escape", "public command does not link to the signed launcher"),
        ("substituted-link", "public command does not link to the signed launcher"),
        ("substitute", "installed launcher differs from the signed launcher digest"),
        ("wrong-record", "expected a regular file"),
        ("missing-archive", "no verified generation"),
    ):
        home = validation / (damage or "valid")
        home.mkdir()
        receipt = home / "receipt.json"
        result = command(["sh", validator, tag], code=bool(damage), HOME=str(home), VALIDATION_DAMAGE=damage,
                         VALIDATION_ASSETS=str(validation), VALIDATION_WORKER=worker_name,
                         HIRSEL_VALIDATION_RECEIPT=str(receipt))
        if damage:
            assert reason in result.stderr and not result.stdout and not receipt.exists(), result
        else:
            assert result.stdout == tag + "\n", result
            assert json.loads(receipt.read_bytes()) == dict(
                tag=tag, target=target, archive_sha256=checks[archive.name],
                sums_sha256=sha256(body).hexdigest(), managed=True, record_sha256=validation_digest)
    gh.unlink()
    curl.unlink()
    helper.write_bytes(first_image)

    proof_home = root / "proof-home"
    install(proof_home, "--version", A)
    default_record = proof_home / ".install/default.json"
    before_proof = default_record.read_bytes()
    # The signed catalog alone locates a core's tag; no forge is reachable here.
    # B's core has no stable or -pre tag (C's is withdrawn), so `latest` names it.
    proof = [*qualification, "--use-tagged-compiler", B.split("-", 1)[0], "--version"]
    signed_b, signed_c = (catalog / "tags" / f"v{v}.json" for v in (B, C))
    valid_record, stable_c = signed_b.read_bytes(), signed_c.read_bytes()
    signed_c.unlink()
    try:
        missing = command(proof, HIRSEL_HOME=str(proof_home), code=1)
        assert "release_missing" in missing.stderr and not missing.stdout, missing.stderr
        publish_pointers(latest=B)
        signed_b.write_bytes((catalog / "tags" / f"v{A}.json").read_bytes())
        denied = command(proof, HIRSEL_HOME=str(proof_home), code=1)
        assert "integrity_failure" in denied.stderr and not denied.stdout, denied.stderr
        signed_b.write_bytes(valid_record)
        observed = command(proof, HIRSEL_HOME=str(proof_home))
        assert observed.stdout.splitlines()[0] == f"hirsel {B}", observed.stdout
        # The leased fixture dispatches to a real compiler carried in the signed
        # archive. Its native binary is unregistered and supplies its own libraries.
        package = root / "proof-package"
        package.mkdir()
        (package / "hirsel.hcfg").write_text('pkg_v1.Package(name: "fixture.test/proof", version: "1.0.0", '
            'min_hirsel: "0.6.0", charge: ChargeV1, sources: [("api.hirsel", "api")], dependencies: [])\n')
        (package / "api.hirsel").write_text("pub fn word() -> u64 { 7 }\n")
        proof_env = dict(HIRSEL_HOME=str(proof_home), XDG_CONFIG_HOME=str(root / "proof-config"),
                         HIRSEL_NO_RESIDENT="1")
        driver = Path(os.environ["HIRSEL_UPGRADE_TEST_DRIVER"]).resolve(strict=True)
        command([driver, "pack", ".", "-o", root / "proof.hpkg"], cwd=package, **proof_env)
        command([*proof[:-1], "check", "proof.hpkg", "--store", "compiler"], **proof_env)
    finally:
        signed_b.write_bytes(valid_record)
        signed_c.write_bytes(stable_c)
        (catalog / "channels.json").unlink(missing_ok=True)
    assert not (root / "hirsel.lock").exists()
    assert default_record.read_bytes() == before_proof

    install(prefix,"--version",A)
    def missing_memberships():
        for number, (role, path) in enumerate(
            (role, path) for role, entries in minimum_roles(inventory_v1()).items() for path in entries
            if role != "serving-pack"
        ):
            def remove(inventory, role=role, path=path):
                inventory["roles"][role].remove(path)
            yield f"9.1.{number}", dict(edit_inventory=remove), f"incomplete {role} host inventory at {path}"

        for number, path in enumerate(bundled_packages):
            def remove_package(inventory, path=path):
                bundled_role(inventory)
                inventory["roles"]["certificates"].remove(path)
            yield f"9.2.{number}", dict(extra=bundled_files, edit_inventory=remove_package), "incomplete bundled certificate packages"

    for version, changes, reason in (
        ("9.0.0", dict(omit=("libexec/hirsel/pack_host",)), "incomplete serving-pack host payload"),
        ("9.0.1", dict(edit_inventory=lambda inventory: inventory["roles"]["serving-pack"].append("hirsel")),
         "serving pack host overlaps another role"),
        ("9.0.2", dict(omit=("hirsel-host.json",)), "release is missing hirsel-host.json"),
        ("9.0.3", dict(edit_inventory=lambda inventory: inventory.update(version=255)), "unsupported host inventory"),
        ("9.0.4", dict(extra=lambda archive: archive.addfile(tarfile.TarInfo("core-packages/certs-1.hpkg"))),
         "incomplete bundled certificate packages"),
        *missing_memberships(),
    ):
        sums = write_release(assets, version, (target,), **changes)
        name = f"hirsel-v{version}-{target}.tar.gz"
        image = assets / name
        record = dict(records[A], tag=f"v{version}", sums_sha256=sha256(sums).hexdigest(),
                      hosts=[dict(records[A]["hosts"][0], name=name, size=image.stat().st_size,
                                  sha256=sha256(image.read_bytes()).hexdigest())])
        _, envelope = signed(b"record", record, delegate)
        (catalog / "tags" / f"v{version}.json").write_text(envelope)
        refused = root / f"host-refused-{version}"
        result = install(refused, "--version", version, code=1)
        assert reason in result.stderr, result
        assert not (refused / ".install/default.json").exists(), result
    assert installed.read_bytes() == launcher.read_bytes()
    production = command([installed,"--version"],code=1,HIRSEL_OFFLINE="1")
    assert "integrity_failure" in production.stderr and "unauthorized signer" in production.stderr, production

    shim = bin_dir / "hirsel"
    shim.write_text("#!/bin/sh\nexec " + shlex.join([str(p) for p in qualification]
                        + ["--as-launcher",str(installed)]) + ' "$@"\n')
    shim.chmod(0o755)
    edit = root / "edit"
    edit.mkdir()
    manifest = edit / "hirsel.hcfg"
    opaque = "future: Extension(42)"
    original = f"pkg_v1.Package({opaque})"
    manifest.write_text(original)
    run("toolchain","pin",A,"--offline",cwd=edit)
    first_pin = manifest.read_text()
    assert first_pin.replace(f'toolchain: Some(ToolchainPin(request: "v{A}", release: "{A}", record_sha256: "{digests[A]}")), ', "") == original
    run("toolchain","pin","--update","--offline",cwd=edit)
    assert manifest.read_text() == first_pin
    manifest.write_text(original.replace(opaque,
        f'toolchain: Some(ToolchainPin(request: "0.4.2-pre", release: "0.4.2-pre", record_sha256: "{"0"*64}")), {opaque}'))
    invalid = run("toolchain","show","--json",cwd=edit,code=2)
    assert json.loads(invalid.stdout)["error"]["code"] == "unsupported_inline_toolchain"
    old = (prefix / ".install/default.json").read_bytes()
    def upgrade(version, mode, status, code=0):
        output = run("upgrade","--version",version,*mode,"--json",code=code,cwd=projects[A])
        result = json.loads(output.stdout)
        assert (result["exit"],result["result"]["status"],result["result"]["selected"]) == (code,status,version), result
    upgrade(A,(),"current")
    upgrade(B,("--check",),"available",1)
    upgrade(B,("--dry-run",),"planned")
    assert (prefix / ".install/default.json").read_bytes() == old
    bad = assets / f"hirsel-v{B}-{target}.tar.gz"
    good = bad.read_bytes()
    bad.write_bytes(good[:len(good)//2])
    refusal = run("toolchain","default",B,code=1)
    assert "integrity_failure" in refusal.stderr and (prefix / ".install/default.json").read_bytes() == old
    bad.write_bytes(good)
    for invocation, (barrier, point) in enumerate((("extract", 5), ("publish", 7)), start=1):
        # HFL1, invocation, point, Kill, first occurrence.
        plan = struct.pack("<4sQBBH", b"HFL1", invocation, point, 3, 1)
        controller, subject = socket.socketpair()
        with controller, subject:
            controller.sendall(plan)
            fd = subject.fileno()
            command([fault, "--hirsel-fault-controller", str(fd), *qualification[1:],
                     "--as-launcher", installed, "toolchain", "default", B],
                    code=-signal.SIGKILL, pass_fds=(fd,))
            subject.close()
            with controller.makefile("rb") as receipts:
                # Acknowledgement, Reached, Distribution, then the consumed rule.
                assert receipts.read() == bytes((0, 1, 3)) + plan, barrier
        assert (prefix / ".install/default.json").read_bytes() == old
    upgrade(B,(),"upgraded")
    upgrade(A,(),"downgraded")
    upgrade(B,(),"upgraded")
    run("toolchain","default",C)
    readers = []
    for version in (A,B):
        proc = subprocess.Popen(["hirsel","synthetic-read-after"], cwd=projects[version], env=environment,
                                stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        physical = Path(proc.stdout.readline().strip())
        assert physical.parent.parent.name == "v" + version, physical
        readers.append((proc,physical,version))
    # Maintenance has an explicit quiescence declaration for raw historical
    # consumers. The manager must still protect the readers it can see.
    command([worker,"prune","--quiesced","--prefix",prefix])
    for proc, physical, version in readers:
        stdout,_ = proc.communicate("read\n",timeout=30)
        assert proc.returncode == 0 and stdout == (physical / RESOURCE).read_text(), (stdout,version)
    # Once those children exit, hold A solely through a real resident. Its
    # first build after prune must still read the archived project's manifest.
    physical = readers[0][1]
    resident = subprocess.Popen(["hirsel","serve"],cwd=projects[A],env=environment)
    try:
        deadline = time.monotonic() + 30
        while not list((root/"runtime/hirsel").glob("*.sock")):
            if resident.poll() is not None or time.monotonic() > deadline:
                raise AssertionError("resident did not start")
            time.sleep(.02)
        command([worker,"prune","--quiesced","--prefix",prefix])
        output = subprocess.run(["hirsel","build",physical/"late-project"],cwd=projects[A],env=environment,
                                capture_output=True,text=True,timeout=60)
        expected = f"{physical}/late-project/hirsel.hcfg:1:19: data syntax\n  InvalidLateSibling(\n"
        assert output.returncode == 2 and expected in output.stderr, output
        run("serve","--stop",cwd=projects[A])
        assert resident.wait(timeout=10) == 0
    finally:
        if resident.poll() is None:
            resident.terminate()
            resident.wait(timeout=10)
    command([worker,"prune","--quiesced","--prefix",prefix])
    assert not readers[0][1].exists() and readers[1][1].exists()
    run("toolchain","install",A,"--offline")
    assert readers[0][1].is_dir()
    assert run("--version",cwd=projects[A]).stdout.splitlines()[0] == "hirsel " + A
    candidate = prefix / ".install" / f"record-{digests[A]}.json"
    authentic = candidate.read_bytes()
    candidate.write_bytes(base64.b64decode(json.loads(authentic)["payload"]))
    assert "integrity_failure" in run("--version",cwd=projects[A],code=1).stderr
    candidate.write_bytes(authentic)
    publish_pointers(latest=A)
    setup_law(root,target,command,catalog,assets,projects,digests,A,B)

    # Publish a new signed digest for A through the channel while the old
    # project pin and its installed generation still name the first record.
    macos = "aarch64-apple-darwin"
    attachment = dict(host=macos, name=f"hirsel-v{A}-{macos}.tar.gz",
                      sha256="1"*64, size=1, targets=[macos], assets=[])
    prior_digest = digests[A]
    envelope_path = catalog / "records" / f"{prior_digest}.json"
    prior_envelope = envelope_path.read_bytes()
    revision = dict(records[A], sums_sha256="2"*64, hosts=[*records[A]["hosts"], attachment])
    revised, wire = signed(b"record", revision, delegate)
    (catalog / "tags" / f"v{A}.json").write_text(wire)
    (catalog / "records" / f"{revised}.json").write_text(wire)
    digests[A] = revised
    publish_pointers(latest=A)
    run("toolchain", "default", "latest")
    state = prefix / ".install"
    assert json.loads((state / "default.json").read_bytes())["record"] == revised
    assert (state / f"record-{prior_digest}.json").read_bytes() == prior_envelope
    command([worker,"prune","--quiesced","--prefix",prefix])
    pinned = run("--version", cwd=projects[A], HIRSEL_OFFLINE="1")
    assert pinned.stdout.splitlines()[0] == "hirsel " + A and readers[0][1].is_dir()
    assert envelope_path.read_bytes() == prior_envelope
    run("toolchain", "default", C)
    publish_pointers(stable=C)
    helper.write_bytes(b"damaged update")
    rejected = run("toolchain","self-update",code=1)
    assert "integrity_failure" in rejected.stderr and installed.read_bytes() == first_image
    helper.write_bytes(update_image)
    run("toolchain","self-update")
    assert installed.read_bytes() == update_image
    pre_launcher_laws(root,command,install,qualification,C,
                      lambda payload: signed(b"record",payload,delegate),records[C],catalog)
    # A newly learned revocation also covers stored exact releases during frozen use.
    keys.write_text(authorization(2,[pointer_grant]))
    assert "integrity_failure" in run("toolchain","install","stable",code=1).stderr
    assert "unauthorized signer" in run("--version",cwd=projects[A],code=1,HIRSEL_OFFLINE="1").stderr
    marker = readers[0][1] / "private-notes"
    marker.write_text("keep me")
    command([worker,"uninstall","--quiesced","--prefix",prefix])
    assert not installed.is_symlink() and marker.read_text() == "keep me"
    assert not (marker.parent / "hirsel").exists()
    native_project_services(root / "native-services",launcher,Path(os.environ["HIRSEL_UPGRADE_TEST_DRIVER"]))
    print("Signed bootstrap and two-project launch passed. Production refused the candidate; "
          "truncation, two killed writers, exact downgrade, late child reads, cached reinstall and "
          "automation setup (bounded pin, five refusals, exported archive into an offline home) passed.")


def setup_law(root, target, command, catalog, assets, projects, digests, A, B):
    """An automation job installs exactly the release its checkout or its argument names."""
    asset = assets / f"hirsel-v{A}-{target}.tar.gz"
    archive = sha256(asset.read_bytes()).hexdigest()
    def setup(job, *args, code=0, cwd=root, stdin="", **env):
        done = command(["hirsel","toolchain","setup",*args,"--json"],code=code,cwd=cwd,input=stdin,
                       HIRSEL_HOME=str(job),**env)
        out = json.loads(done.stdout)
        assert (out["exit"],out["command"]) == (code,"toolchain setup " + args[0]), out
        return out["error"] if code else out["result"]
    job = root / "job"
    checkout = (root / "runner/checkout").resolve()
    (checkout / "sub").mkdir(parents=True)
    # Discovery that walks past the checkout adopts a pin left in the runner's own directories.
    shutil.copyfile(projects[B] / "hirsel.hcfg", checkout.parent / "hirsel.hcfg")
    stray = setup(job,"resolve","--checkout-root",checkout,code=2,cwd=checkout / "sub")
    assert stray["field"] == "toolchain", stray
    shutil.copyfile(projects[A] / "hirsel.hcfg", checkout / "hirsel.hcfg")
    pinned = setup(job,"resolve","--checkout-root",checkout,cwd=checkout / "sub")
    assert (pinned["source"],pinned["record_sha256"],pinned["archive_sha256"],pinned["installed"]) \
        == ("project",digests[A],archive,False), pinned
    assert pinned["pin"]["path"] == str(checkout / "hirsel.hcfg"), pinned
    # An explicit version must win over the pin without hiding the pin from the job.
    chosen = setup(job,"resolve","--version",B,"--checkout-root",checkout,cwd=checkout)
    assert (chosen["source"],chosen["record_sha256"],chosen["pin"]["record_sha256"]) \
        == ("argument",digests[B],digests[A]), chosen
    # `latest` read as another channel's slot would find that slot empty here.
    assert setup(job,"resolve","--version","latest")["tag"] == "v" + A
    assert not (job / "toolchains").exists()

    # Each refusal below must leave no generation: a job that ignores the exit
    # status would otherwise run a compiler that failed its check.
    refused = root / "job-refused"
    setup(refused,"resolve","--version",A)
    record = ("install","--record",digests[A])
    def refuse(field, *args, code=1, **env):
        error = setup(refused,*record,*args,code=code,**env)
        assert (error["code"],error["field"]) == ("invalid_input" if code == 2 else "integrity_failure",field), error
        assert not (refused / "toolchains").exists(), field
    refuse("targets","--targets","mips-unknown-none",code=2)
    refuse("checksum","--checksum",digests[A])
    tampered = root / "tampered.tar.gz"
    data = bytearray(asset.read_bytes())
    data[len(data) // 2] ^= 1
    tampered.write_bytes(data)
    refuse("archive","--archive",tampered,HIRSEL_OFFLINE="1")
    assert not (refused / ".install/archives").exists()
    statement = assets / (asset.name + ".attestation.json")
    attested = ("--verify","signature+attestation")
    refuse("verify",*attested)
    for invalid in (dict(sha256=archive,commit="1"*40), dict(sha256=digests[A],commit="0"*40)):
        statement.write_text(json.dumps(invalid))
        refuse("verify",*attested)
    statement.write_text(json.dumps(dict(sha256=archive,commit="0"*40)))
    exported = root / "exported.tar.gz"
    first = setup(refused,*record,*attested,"--checksum",archive,"--export-archive",exported)
    assert first["installed"] and exported.read_bytes() == asset.read_bytes(), first

    # An empty offline home takes its decision from published statements and
    # its compiler from the exported bytes, and ends with the same tree.
    def tree(path):
        return {str(p.relative_to(path)): os.readlink(p) if p.is_symlink() else p.is_file() and sha256(p.read_bytes()).hexdigest()
                for p in path.rglob("*") if p.name != "install-receipt.json"}
    seeded = root / "job-seeded"
    offline = dict(HIRSEL_OFFLINE="1")
    assert setup(seeded,"resolve","--catalog",catalog,"--checkout-root",checkout,cwd=checkout,**offline)["record_sha256"] == digests[A]
    second = setup(seeded,*record,"--archive",exported,**offline)
    assert second["reused"] == "archive" and tree(Path(second["root"])) == tree(Path(first["root"])), second
    selected = command(["hirsel","--version"],cwd=root,HIRSEL_HOME=str(seeded),HIRSEL_TOOLCHAIN="record:" + digests[A],**offline)
    assert selected.stdout.splitlines()[0] == "hirsel " + A


def pre_launcher_laws(root, command, install, qualification, selected, sign, record, catalog):
    """Prefixes of the installers from before the launcher, and records without a launcher."""
    def pre_launcher(name, records):
        # The layout those installers wrote: the public link through `current`,
        # one compiler per release under `versions/`, and an optional owner
        # record in `.install/`.
        home = root / name
        tree = home / "versions/0.9.0"
        tree.mkdir(parents=True)
        (tree/"hirsel").write_text("#!/bin/sh\necho 'hirsel 0.9.0'\n")
        (tree/"hirsel").chmod(0o755)
        (home/"bin").mkdir()
        (home/"bin/hirsel").symlink_to("../current/hirsel")
        (home/"current").symlink_to("versions/0.9.0")
        if records:
            (home/".install").mkdir(mode=0o700)
            (home/".install/owner.json").write_text(json.dumps(dict(v=1, install_id="a" * 32)))
        return home

    for home in (pre_launcher("unrecorded prefix",False),pre_launcher("recorded prefix",True)):
        before = snapshot(home)
        for mode in ((),("--check",),("--dry-run",)):
            refused = install(home,"--version",selected,*mode,code=1)
            assert f"unowned_prefix: {home} holds a Hirsel installation from before the launcher" \
                in refused.stderr, refused
            assert refused.stderr.splitlines()[-1] == ("next curl -fsSL https://hirsel.ai/install.sh | "
                f"env HIRSEL_INSTALL_DIR='{home}-hirsel' sh"), refused
        assert snapshot(home) == before
        assert command([home/"bin/hirsel"]).stdout == "hirsel 0.9.0\n"

    bare = root / "bare-catalog"
    shutil.copytree(catalog,bare)
    host = record["hosts"][0]
    payload = dict(record,hosts=[dict(host,assets=[a for a in host["assets"] if a["role"] != "launcher"])])
    digest, envelope = sign(payload)
    (bare/"tags"/f"{record['tag']}.json").write_text(envelope)
    (bare/"records"/f"{digest}.json").write_text(envelope)
    unbound = [*qualification[:4],bare,*qualification[5:]]
    fresh = root / "unbound fresh"
    for mode in ((),("--check",),("--dry-run",)):
        refused = install(fresh,"--version",selected,*mode,code=1,base=unbound)
        assert "release_missing" in refused.stderr and "launcher" in refused.stderr, refused
    assert not (fresh/"bin").exists()


def native_project_services(directory, launcher, source):
    """Identical compiler builds at different physical roots must have independent residents."""
    import time

    bin_dir = directory / "bin"
    bin_dir.mkdir(parents=True)
    shutil.copy2(launcher, bin_dir / "hirsel")
    env = dict(PATH=f"{bin_dir}:/usr/bin:/bin", HOME=str(directory),
               HIRSEL_HOME=str(directory/"home"), XDG_RUNTIME_DIR=str(directory/"runtime"))

    def run(cwd, *args):
        return subprocess.run(["hirsel",*args], cwd=cwd, env=env, check=True, capture_output=True,timeout=30)

    def send(proc, method, ident, params=None):
        message = dict(jsonrpc="2.0",method=method)
        if ident is not None:
            message["id"] = ident
        if params is not None:
            message["params"] = params
        data = json.dumps(message).encode()
        proc.stdin.write(f"Content-Length: {len(data)}\r\n\r\n".encode()+data)
        proc.stdin.flush()

    def receive(proc):
        length = None
        while line := proc.stdout.readline():
            if line == b"\r\n":
                break
            if line.lower().startswith(b"content-length:"):
                length = int(line.split(b":")[1])
        assert length is not None, proc.poll()
        return json.loads(proc.stdout.read(length))

    services = []
    try:
        for name in ("a","b"):
            project = directory / f"project-{name}"
            project.mkdir()
            compiler = directory / name / "hirsel"
            compiler.parent.mkdir()
            shutil.copy2(source,compiler)
            run(project,"toolchain","override","set",str(compiler))
            daemon = subprocess.Popen(["hirsel","serve"],cwd=project,env=env)
            editor = subprocess.Popen(["hirsel","lsp"],cwd=project,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
            services.append((project,daemon,editor))
            send(editor,"initialize",1,{"processId":None,"rootUri":project.as_uri(),"capabilities":{}})
            assert "capabilities" in receive(editor)["result"]
            if sys.platform == "linux":
                assert Path(f"/proc/{editor.pid}/exe").resolve() == compiler
        # Both listeners have passed startup once both sockets exist.
        deadline = time.monotonic()+30
        while len(list((directory/"runtime/hirsel").glob("*.sock"))) != 2:
            if time.monotonic() > deadline or any(daemon.poll() is not None for _,daemon,_ in services):
                raise AssertionError("resident compilers did not start independently")
            time.sleep(.02)
        for i,(project,daemon,editor) in enumerate(services):
            run(project,"serve","--stop")
            assert daemon.wait(timeout=10) == 0
            if i == 0:
                assert services[1][1].poll() is None
            send(editor,"shutdown",2)
            assert receive(editor)["id"] == 2
            send(editor,"exit",None)
            assert editor.wait(timeout=10) == 0
    finally:
        for _,daemon,editor in services:
            for process in (daemon,editor):
                if process.poll() is None:
                    process.terminate()
                    process.wait(timeout=10)


def startup_laws(root, launch, target):
    """Physical discovery order, registration-v12 invariants and release precedence."""
    from upgrade_read import register

    name = "hirsel-core-toolchain.json"
    base = root / "distribution"
    binary = base / "bin" / "hirsel"
    helper = base / "libexec" / "hirsel" / "tool"
    for image in (binary, helper):
        image.parent.mkdir(parents=True)
        image.touch()
    record = base / "hirsel-build.json"
    compiler = "compiler " + "ab" * 32 + "\ndocs https://hirsel.ai\n"
    runtime = f"runtime {target} " + "00" * 32 + "\n"
    failures = []
    checks = 0

    def check(label, image=binary, stamp="", version=None, rows="", error=None, named=True):
        nonlocal checks
        checks += 1
        with launch(image, stamp=stamp, named=named) as child:
            out, err = child.communicate("!!!")
            expected = (f"hirsel: {error}\n" if error else
                        f"hirsel {version}\n{compiler}{rows}")
            expected = "ShowVersion\n" + expected + "dispatch\nfinished\n"
            if (child.returncode, out, err) != (0, expected, ""):
                failures.append((label, child.returncode, out, err, expected))

    check("dev", version="0.0.0-dev")
    check("standalone stamp", stamp="1.2.3", version="1.2.3")
    deleted = binary.with_name("hirsel (deleted)")
    check("anonymous", deleted, "unread", named=False,
          error="compiler was launched from an anonymous file with no install prefix")
    check("named suffix", deleted, "1.0.0", version="1.0.0")
    register(base, target)
    defaults = json.loads((base / name).read_bytes())
    check("bin prefix", version="0.0.0-dev", rows=runtime)
    check("libexec prefix", helper, version="0.0.0-dev", rows=runtime)
    check("missing stamped record", stamp="1.2.3",
          error=f"{record}: No such file or directory (os error 2)")
    record.write_text('{"version":"1.0.0","build":true}')
    check("record only", version="1.0.0", rows=runtime)
    check("same release", stamp="1.0.0", version="1.0.0", rows=runtime)
    check("mismatch", stamp="1.2.3",
          error=f"embedded Hirsel version 1.2.3 differs from {record} version 1.0.0")
    record.write_text('{"extra":1,"extra":2,"version":"1.0.0"}')
    check("ignored record fields", version="1.0.0", rows=runtime)
    for value in ('{}', '{"version":"v1.0.0"}', '{"version":"1.0.0","version":"2.0.0"}', '{'):
        record.write_text(value)
        check("bad record " + value,
              error=f"{record} does not stamp a version MAJOR.MINOR.PATCH[-PRE][+BUILD]")
    check("stamp before record", stamp="bad", error="invalid embedded Hirsel release version")
    local = binary.parent / name
    local.write_text('{"version":11}')
    check("header before body and stamp", stamp="unread", error=(
        f"unsupported core toolchain registration version 11 in {local}; "
        "reinstall the toolchain in a fresh prefix"))
    row, = defaults["runtimes"]
    other = row | dict(observation="prof", record=True, path=row["path"].replace("00" * 32, "12" * 32))
    local.write_text(json.dumps(defaults | dict(runtimes=[other, row])))
    (binary.parent / record.name).write_text('{"version":"2.1.0"}')
    check("local wins, sort slots", version="2.1.0",
          rows=runtime + f"profiling recording runtime {target} " + "12" * 32 + "\n")
    side = dict(triple=target, origin=[0]*32, abi=[1]*32, inventory=[2]*32, grants=[1, 2],
                operation_table=[3], approved=[[4, [1, 2]]], inputs=[[5, [3]*32]])
    kit = dict(role=4, producer=side, target=None)
    good = defaults | dict(native_kits=[kit], prepared={target: [dict(
        directory="prepared", image=[1]*32, record=[2]*32)]}, platform={target: dict(
            image=[1]*32, signature=[1], public=[2]*32, root=[3]*32, index_bytes=9)})
    local.write_text(json.dumps(good))
    check("complete registration", version="2.1.0", rows=runtime)
    local.write_text('{"extra":1,"extra":2,' + json.dumps(good)[1:])
    check("ignored registration fields", version="2.1.0", rows=runtime)
    repeated = json.dumps(good | dict(products={})).replace(
        '"products": {}', '"products": {"one":"old","one":"new"}')
    local.write_text(repeated)
    check("repeated map entry", version="2.1.0", rows=runtime)
    for change, why in [
        (dict(source_targets=[]), "installed source target table differs from the compiler"),
        (dict(native_kits=[kit, kit]), "duplicate native kit role and targets"),
        (dict(native_kits=[kit | dict(producer=side | dict(inputs=[]))]), "invalid native kit registration"),
        (dict(native_kits=[kit | dict(target=side | dict(grants=[1, 1]))]), "invalid native kit registration"),
        (dict(runtimes=[row, row]), "duplicate runtime in core toolchain registration"),
        (dict(runtimes=[row, row | dict(record=True)]),
         f"one runtime archive registered under two slots: {row['path']}"),
        (dict(runtimes=[row | dict(target="bad")]), "unsupported installed runtime target"),
        (dict(runtimes=[row | dict(target="aarch64-apple-ios")]), "iOS targets have only an embed runtime slot"),
        (dict(runtimes=[other | dict(embedded=True)]), "the embed runtime slot has no recording or observation flavour"),
        (dict(runtimes=[row | dict(path="other")]),
         f"runtime archive other is not at runtime/{target}/<digest>/libhirsel_core_rt.a"),
    ]:
        local.write_text(json.dumps(good | change))
        check(why, stamp="unread", error=why)
    for change in (
        dict(platform={target: good["platform"][target] | dict(public=[0])}),
        dict(prepared={target: [dict(directory="bad", image=[], record=[])]}),
        dict(products={"bad": 1}), dict(links=[]), dict(exec_helpers={"bad": False}),
        dict(native_kits=[kit | dict(extra=1)]),
        dict(native_kits=[kit | dict(producer=side | dict(abi=[0]))]),
        dict(runtimes=[row | dict(observation="other")]),
        dict(source_targets=[], runtimes=[row | dict(observation="other")]),
        dict(source_targets=[], native_kits=[kit | dict(producer=side | dict(grants=[256]))]),
    ):
        local.write_text(json.dumps(good | change))
        check("registration shape " + str(list(change)), stamp="unread",
              error="invalid core toolchain registration")
    assert not failures, (len(failures), checks, failures[:2])
    print(f"checked startup passed, {checks} cases")


def generation_law(driver):
    import fcntl
    import tempfile

    repo = Path(__file__).resolve().parents[2]
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        root = Path(tmp)
        home = root / "home"
        home.mkdir(mode=0o700)
        environment = dict(os.environ, HIRSEL_HOME=str(home))
        package = root / "startup"
        package.mkdir()
        cli = repo / "compiler/hirsel-cli-args"
        sources = []

        def unit(path, module):
            shutil.copyfile(path, package / path.name)
            sources.append(f'("{path.name}", "{module}")')

        unit(repo / "tools/self-hosting/cli_generation.hirsel", "generation")
        for stem in ("generation_laws", "startup", "version_dispatch", "registration", "version", "version_request"):
            unit(repo / f"tools/self-hosting/cli_{stem}.hirsel", "main")
        for stem in ("types", "commands", "flags", "tool_flags", "operate_commands", "profile_commands"):
            unit(cli / f"{stem}.hirsel", "table")
        for stem in ("parse", "render"):
            unit(cli / f"{stem}.hirsel", stem)
        for stem in ("docs_library", "environment_plan"):
            unit(repo / f"compiler/hirsel-guest-eval/{stem}.hirsel", f"evaluator.{stem}")
        (package / "hirsel.hcfg").write_text(f"""pkg_v1.Package(
    name: "local/startup", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(sources)}],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), grants: Some([Dir("."), Stdin, Stdout]))),
)
""")
        program = root / "check"
        subprocess.run([driver, "build", package, "--backend", "cranelift", "-o", program],
                       env=environment, check=True)

        target = "x86_64-unknown-linux-gnu"
        archive = "ab" * 32
        tag = "v1.2.3-rc.2+001"
        folder = home / "toolchains" / tag / target / archive
        folder.mkdir(parents=True)
        executable = folder / "hirsel"
        executable.touch()
        from upgrade_read import register
        (root / "dev").mkdir()
        for directory in (root / "dev", folder):
            register(directory, target)
            entry = directory / "hirsel-core-toolchain.json"
            entry.write_text(entry.read_text().replace("00" * 32, bytes(range(32)).hex()))
            (directory / "hirsel-build.json").write_text(json.dumps(dict(version=tag[1:])))
        state = home / ".install"
        owner = state / "owner.json"
        history = state / f"generation-{sha256(tag.encode()).hexdigest()}.json"
        receipt = folder / "install-receipt.json"
        lease = state / f"lease-{archive}"
        files = (owner, history, receipt, lease)
        identity = "12" * 16
        records = {
            owner: dict(v=2, install_id=identity),
            history: dict(tag=tag, archive=archive, record="34" * 32,
                          inventory="56" * 32, compiler_leases=True),
            receipt: dict(v=1, product="hirsel", install_id=identity, method="standalone",
                          installed_by="hirsel toolchain", version=tag[1:], target=target,
                          archive_sha256=archive, prefix=str(home),
                          path=dict(policy="no-modify", status="skipped")),
        }

        def facts(path):
            stat = path.lstat()
            return [int(stat.st_uid == os.geteuid()), stat.st_mode, stat.st_nlink]

        def launch(path, foreign=None, inherit=True, stamp=tag[1:], named=True, words=("--version",)):
            args = [path, target, home, lease.stat().st_ino if inherit and lease.exists() else 0,
                    *facts(home), *(facts(state) if state.exists() else [0, 0, 0])]
            for entry in files:
                if entry.exists():
                    match, mode, links = facts(entry)
                    args.extend([entry.lstat().st_ino, 0 if entry == foreign else match, mode, links])
            args.extend([*words, len(words), stamp, int(named)])
            return subprocess.Popen([program, *map(str, args)], cwd=root, env=environment,
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

        def collect(held):
            with lease.open("rb") as probe:
                fcntl.flock(probe, fcntl.LOCK_SH | fcntl.LOCK_NB)
                fcntl.flock(probe, fcntl.LOCK_UN)
                try:
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    assert held
                else:
                    assert not held

        def admitted(path, managed, words=("--version",), bad_stamp=False):
            with launch(path, words=words, stamp="bad" if bad_stamp else tag[1:]) as child:
                def step(expected, held):
                    line = child.stdout.readline()
                    assert line == expected + "\n", (line, expected)
                    if lease.exists():
                        collect(held)
                    child.stdin.write("!")
                    child.stdin.flush()

                if managed:
                    step("leased", True)
                if words == ("--version",):
                    step("ShowVersion", managed)
                    expected = ["hirsel: invalid embedded Hirsel release version\n"] if bad_stamp else [
                        f"hirsel {tag[1:]}\n", "compiler " + "ab" * 32 + "\n", "docs https://hirsel.ai\n",
                        f"runtime {target} {bytes(range(32)).hex()}\n"]
                    assert [child.stdout.readline() for _ in expected] == expected
                step("dispatch", managed)
                step("finished", False)
                assert child.communicate() == ("", "") and child.returncode == 0

        refused = 0

        def refuse(message, path=executable, busy=False, **options):
            nonlocal refused
            before = snapshot(home)
            with launch(path, **options) as child:
                out, err = child.communicate()
                assert (child.returncode, out, err) == (0, message + "\n", ""), (out, err, message)
            assert snapshot(home) == before
            if not busy and lease.exists() and lease.is_file():
                collect(False)
            refused += 1

        startup_laws(root, launch, target)
        admitted(executable, False)
        state.mkdir(mode=0o700)
        for path, data in records.items():
            path.write_text(json.dumps(data))
            path.chmod(0o600)
        lease.touch(mode=0o400)
        admitted(root / "dev" / "hirsel", False)
        admitted(executable, True)
        admitted(executable, True, bad_stamp=True)
        controls = [("--version", "x"), ("--json", "--version"), ("--version", "--json"),
                    ("help",), ("version",), ("version", "--json")]
        for words in controls:
            admitted(executable, True, words)
        print(f"leased dispatch passed, bad stamp and {len(controls)} commands without version discovery")
        registration = (folder / "hirsel-core-toolchain.json").rename(root / "held")
        with lease.open("rb") as collector:
            fcntl.flock(collector, fcntl.LOCK_EX)
            refuse("busy", busy=True)

        invalid_owner = "integrity_failure invalid manager owner record"
        binding = "integrity_failure installer receipt does not bind this installation, generation and host"
        mismatch = "integrity_failure physical compiler differs from generation history"
        refuse(mismatch, folder.with_name("cd" * 32) / "hirsel")
        refuse("invalid_input", str(executable).replace(tag, "v1.2.3-01"))
        for path, changes, message in (
            (owner, dict(v=1), invalid_owner),
            (owner, dict(install_id="AA" * 16), invalid_owner),
            (history, dict(tag="v1.2.4"), mismatch),
            (history, dict(archive="cd" * 32), mismatch),
            (receipt, dict(install_id="78" * 16), binding),
            (receipt, dict(version="1.2.2"), binding),
            (receipt, dict(target="aarch64-unknown-linux-gnu"), binding),
            (receipt, dict(prefix=str(root)), binding),
            (receipt, dict(method="external"), binding),
            (receipt, dict(installed_by="other"), binding),
            (receipt, dict(archive_sha256="cd" * 32),
             "integrity_failure generation receipt differs from signed archive"),
        ):
            path.write_text(json.dumps(records[path] | changes))
            refuse(message)
            path.write_text(json.dumps(records[path]))
        for path, message in ((owner, invalid_owner), (history, "integrity_failure missing generation history"),
                              (receipt, "integrity_failure generation has no receipt"),
                              (lease, "filesystem open generation lease")):
            saved = path.rename(root / "saved")
            refuse(message)
            saved.rename(path)
        for path in records:
            invalid = f"unowned_prefix invalid install record {path.name}"
            original = path.read_text()
            for corrupt in (original[:-1] + ', "extra": 0}', original[:-1] + ', ' + original[1:],
                            original.ljust(1048577)):
                path.write_text(corrupt)
                refuse(invalid)
            path.write_text(original)
            path.chmod(0o666)
            refuse(invalid)
            path.chmod(0o600)
        for path, label in ((home, "manager home"), (state, ".install"), (lease, "generation lease")):
            mode = path.stat().st_mode
            path.chmod(mode | 0o020)
            refuse(f"unowned_prefix {label} has an unexpected owner or is group/world writable")
            path.chmod(mode)
        refuse("filesystem inherit compiler generation lease", inherit=False)
        refuse("unowned_prefix generation lease has an unexpected owner or is group/world writable",
               foreign=lease)
        refuse(f"unowned_prefix invalid install record {receipt.name}", foreign=receipt)
        alias = root / "alias"
        alias.hardlink_to(lease)
        refuse("integrity_failure invalid generation lease file")
        alias.unlink()
        lease.chmod(0o600)
        lease.write_bytes(b"x")
        refuse("integrity_failure invalid generation lease file")
        lease.write_bytes(b"")
        for path in (lease, receipt):
            saved = path.rename(path.with_suffix(".saved"))
            path.symlink_to(saved.name)
            refuse("filesystem open generation lease" if path == lease else "filesystem open install record")
            saved.replace(path)
        registration.rename(folder / "hirsel-core-toolchain.json")
        admitted(executable, True)
        print(f"generation admission passed, 2 unmanaged, 2 managed, {refused} refusals")


if __name__ == "__main__" and sys.argv[1:2] == ["--generation"]:
    generation_law(sys.argv[2])
