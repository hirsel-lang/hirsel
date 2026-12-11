"""G-138 package staging and mixed-workspace publication through a deployed Hub."""

import os
from pathlib import Path
import re
import shutil
import tempfile
from urllib.parse import urlsplit

from deploy_e2e_golden_manifest import SECRET_NAME, render_stack_manifest
from deploy_e2e_golden_path import (
    FIXTURE_ROOT, SECRET_VALUE, approve_creation, free_address, product_env, run_cli, run_json,
    running_launcher, wait_ready, ws_granted, ws_query,
)

FIXTURE = Path("tools/tests/fixtures/supplied-pure")
GRANTS = ["Clock", "Random", "Tasks"]


def hirsel_bytes(raw):
    return 'b"' + "".join(f"\\x{b:02x}" for b in raw) + '"'


def inline_root(root):
    return "[" + ",".join(f"{n}u8" for n in bytes.fromhex(root)) + "]"


def entry_path(store, root):
    return store / root[:2] / root[2:]


def library(hirsel, env, work, name, source):
    directory = work / name
    directory.mkdir()
    (directory / "hirsel.hcfg").write_text(f'''pkg_v1.Package(
        name: "fixture.test/{name.split('-')[0]}", version: "1.0.0", min_hirsel: "0.5.0",
        charge: ChargeV1, sources: [("api.hirsel", "api")], dependencies: [])''')
    (directory / "api.hirsel").write_text(source)
    archive = work / f"{name}.hpkg"
    run_cli(hirsel, env, "pack", directory, "-o", archive)
    return archive


def mixed_tree(hirsel, env, work, version, guest, approved):
    directory = work / f"mixed-{version}"
    local = directory / "local"
    local.mkdir(parents=True)
    (local / "hirsel.hcfg").write_text('''pkg_v1.Package(
        name: "fixture.test/local", version: "1.0.0", min_hirsel: "0.5.0",
        charge: ChargeV1, sources: [("api.hirsel", "api")], dependencies: [])''')
    (local / "api.hirsel").write_text("pub const part: u64 = 20u64\n")
    shutil.copyfile(FIXTURE / "child.hirsel", directory / "main.hirsel")
    (directory / "parts.hirsel").write_text("pub fn part() -> u64 { 3u64 }\n")
    (directory / "laws.hirsel").write_text("""@test
fn all_members_link() -> Result[(), ()] {
    assert(parts.part() + local.api.part + guest.api.part + approved.api.part == 1123u64)
    Ok(())
}
""")
    manifest = (FIXTURE_ROOT / "sidecar/hirsel.hcfg").read_text().replace(
        'sources: [("main.hirsel", "main")]', 'sources: [("main.hirsel", "main"), ("parts.hirsel", "parts")]'
    ).replace('dependencies: [', '''dependencies: [
        ("local", Path(package: "fixture.test/local", major: 1, path: "local", authority: [])),''')
    manifest = manifest.replace(
        '    build:', '''    program: Some(Program(grants: Some([Dir("."), Clock, Random, Tasks]))),
    tests: Some(Tests(sources: [("laws.hirsel", "laws")], root_limit: Some(67108864), grants: [], runs: [])),
    build:'''
    )
    (directory / "hirsel.hcfg").write_text(
        f'pkg_v1.Workspace(members: ["local"], root_package: Some({manifest.strip().removeprefix("pkg_v1.")}))\n'
    )
    store = work / "packages"
    got = run_json(hirsel, env, "add", guest, approved, "--package-store", store,
                   "--json", cwd=directory)
    roots = {pin["alias"]: pin["root"] for pin in got["result"]["evidence"]["bindings"]}
    assert all(re.fullmatch(r"sha256:[0-9a-f]{64}", root) for root in roots.values()), got
    guest_root, approved_root = roots["guest"][7:], roots["approved"][7:]
    files = sorted(path for path in directory.rglob("*") if path.is_file())
    rows = ",\n".join(
        f'places.TreeFile(path: "{path.relative_to(directory)}", content: {hirsel_bytes(path.read_bytes())})'
        for path in files
    )
    tree = f'places.Tree(package: ".", grants: [], files: [{rows}], assets: None)'
    return tree, guest_root, entry_path(store, guest_root).read_bytes(), approved_root


def supplied_pure(hirsel, work, platform_host):
    state = work / "host"
    state.mkdir(mode=0o700)
    runtime = work / "runtime"
    runtime.mkdir(mode=0o700)
    env = dict(os.environ, XDG_CONFIG_HOME=str(work / "config"), XDG_RUNTIME_DIR=str(runtime))
    checked = product_env(env)
    guest = library(hirsel, checked, work, "guest", "pub const part: u64 = 100u64\n")
    mutable = library(hirsel, checked, work, "guest-mut",
                      "pub const part: u64 = 100u64\npub fn replace(mut x: u64) -> () { x = 7u64 }\n")
    unencoded = library(hirsel, checked, work, "guest-type",
                        "pub const part: u64 = 100u64\npub type Value { value: u64 }\n")
    approved = library(hirsel, checked, work, "approved", "pub const part: u64 = 1000u64\n")
    fixtures = [mixed_tree(hirsel, checked, work, i, variant, approved)
                for i, variant in enumerate((guest, mutable, unencoded))]
    _, root, encoded, approved_root = fixtures[0]
    target = entry_path(state / "packages", approved_root)
    target.parent.mkdir(parents=True)
    shutil.copyfile(entry_path(work / "packages", approved_root), target)
    expected_entry = entry_path(state / "packages", root)
    hub_dir = work / "hub-src"
    shutil.copytree(FIXTURE_ROOT / "hub", hub_dir)
    hub = (hub_dir / "main.hirsel").read_text()
    hub = hub.replace(
        "    runner.hub_entry(mut reg", '''    runner.granted(mut reg, code.describe(staged_root_law), 1048576u64, runner.DEFAULT_STEPS)?
    runner.hub_entry(mut reg''',
    ).replace(
        "    runner.Grants(\n", '''    result.unwrap(runner.triggers.allow(mut entries,
        result.unwrap(runner.triggers.granted(code.describe(staged_root_law)))))
    runner.Grants(
''', 1,
    ).replace("session.n_granted = 131072u64", "session.n_granted = 2097152u64")
    cases = "\n".join(
        f'{i}u8 => ({tree}, {inline_root(pin)}, {hirsel_bytes(data)}, {inline_root(approved_pin)}),'
        for i, (tree, pin, data, approved_pin) in enumerate(fixtures)
    )
    inline_path = f"vendor/packages/{root[:2]}/{root[2:]}"
    fixture_functions = f'''
fn mixed_fixture(which: u8) -> (places.Tree, Inline[u8, 32], Bytes, Inline[u8, 32]) {{
    match which {{
        {cases}
        _ => fail("unknown fixture"),
    }}
}}
fn inline_package(content: Bytes) -> places.TreeFile {{
    places.TreeFile(path: "{inline_path}", content: clone(content))
}}
'''
    (hub_dir / "main.hirsel").write_text(hub + (FIXTURE / "publish.hirsel").read_text() + fixture_functions)
    hub_code = work / "code-hub"
    hub_recipe, _ = run_cli(
        hirsel, checked, "build", hub_dir, "--emit", "recipe", "--backend", "cranelift",
        "--code-store", hub_code, "--dir", ".",
        *(arg for grant in [*GRANTS, "Stdin", "Stderr", f"Secret:api_key=sealed:{SECRET_NAME} mac"]
          for arg in ("--grant", grant)),
    )
    placeholder = "00" * 32
    stack = render_stack_manifest(
        hub_recipe.strip(), "1.0.0", placeholder, "1.0.0", placeholder, "1.0.0", placeholder,
    )
    hub, _ = stack.split('        ("sidecar", StackMember(', 1)
    item = stack.split('        ("item_worker", StackMember(', 1)[1]
    hub = hub.replace('Pinned("item_worker")', 'Published("item_worker", 4)')
    hub = hub.replace('Pinned("session_worker")', 'Published("item_worker", 4)')
    item = item.replace(f'            recipe: Some("{placeholder}"),\n', '')
    item = item.replace('                    Hub(parameter: "vendor", entry: "attest"),\n', '')
    item = item.replace('                    Places(parameter: "sessions", class: "sessions"),\n', '')
    # The class policy approves each external dependency of the installed runner
    # and Store, as well as the fixture's approved library.
    lock = (work / "mixed-0/hirsel.lock").read_text()
    pins = re.findall(
        r'\("([^"]+)", LockRow\(\s+kind: Published\(\s+version: "[^"]+",\s+root: "(sha256:[0-9a-f]{64})",',
        lock,
    )
    approvals = []
    for identity, pin in pins:
        if identity == "fixture.test/guest@1":
            continue
        name, _, major = identity.rpartition("@")
        approvals.append(f'("approved_{len(approvals)}", Published(package: "{name}", '
                         f'major: {major}, root: "{pin}", locator: Store, authority: [])),')
    assert any("fixture.test/approved" in row for row in approvals)
    assert any("hirsel.ai/aws_sigv4" in row for row in approvals)
    dependencies = "\n                    ".join(approvals)
    manifest = work / "stack.hcfg"
    manifest.write_text(hub + '        ("item_worker", StackMember('
                        + item.replace("dependencies: [", f"dependencies: [\n                    {dependencies}", 1))

    addr = free_address()
    recovery, _ = run_cli(hirsel, env, "secret", "recovery-public", binary_stdin=os.urandom(32))
    run_cli(hirsel, env, "secret", "init", "--state", state, "--recovery-recipient", recovery.strip())
    log = work / "launcher.log"
    settings = (
        "host.places.publish.memory_bytes=2147483648",
        # Cranelift's edit-density module includes capacity for subsequent edits.
        "host.places.image_bytes=536870912",
    )
    with running_launcher(hirsel, state, env, log, extra_args=("--platform-host", str(platform_host)),
                          settings=settings):
        try:
            run_cli(hirsel, env, "secret", "set", SECRET_NAME, binary_stdin=SECRET_VALUE)
            issued = run_json(
                hirsel, env, "deploy", manifest, "--code-store", hub_code, "--approve", "held", "--wait", "--json",
                "--set", f"deploy.listen.hub={addr}", expected_code=75,
            )
            for deployment in issued["result"]["roots"]:
                approve_creation(hirsel, env, deployment)
            status = wait_ready(addr)
            modules = state / "objects/modules"
            hub_image = state / "objects/images" / status["digest"]

            def call(n, *, timeout_ms=90000):
                return ws_granted(hirsel, env, hub_image, f"ws://{addr}/hirsel",
                                  "main/staged_root_law", str(n), timeout_ms=timeout_ms)

            initial_modules = set(modules.iterdir())
            before = call(0)
            assert f"Invalid: SuppliedPure MissingPackageBytes for fixture.test/guest@1 sha256:{root}" in before, before
            assert not expected_entry.exists()
            assert call(1) == f"staged bytes do not match package root sha256:{root}"
            assert not expected_entry.exists()
            assert call(2) == "cold upload, warm skip, isolated Need"
            assert expected_entry.read_bytes() == encoded
            assert call(0) == before
            assert call(3) == "Invalid: inline vendor/packages is unsupported; stage package roots"
            assert not any((state / "assets/blobs").glob("*"))
            print("G-138 L7 passed on Cranelift", flush=True)

            for i, condition, member, detail in (
                (1, "FunctionBoundary", "replace", "parameter x has unsupported mode Mut"),
                (2, "TypeBoundary", "Value", "public type does not declare codec"),
            ):
                msg = call(i + 4)
                pin = fixtures[i][1]
                want = (f"SuppliedPure {condition} for fixture.test/guest@1 sha256:{pin} "
                        f"(production, fixture.test/guest@1/api/{member}): {detail}")
                assert msg.startswith("Uncompiled: ") and want in msg, msg
            assert set(modules.iterdir()) == initial_modules
            print("Compiler refused the mutable function and non-codec type by name", flush=True)

            answer = call(4, timeout_ms=300000)
            reach = urlsplit(answer)
            assert re.fullmatch(r"/place/[^/]+/hirsel", reach.path), answer
            wait_ready(addr, reach.path.removesuffix("/hirsel"))
            [module] = set(modules.iterdir()) - initial_modules
            version = ws_query(hirsel, env, module, f"ws://{addr}{reach.path}", "main/version")
            assert version == "mixed:1123", version
            print("G-138 mixed workspace publish, cold birth and call passed on Cranelift", flush=True)
        except Exception as error:
            error.add_note(log.read_text(errors="replace")[-6000:])
            raise
        finally:
            run_cli(hirsel, env, "serve", "--stop")


if __name__ == "__main__":
    hirsel = Path(os.environ["HIRSEL_PLACE_TEST_INSTALL"]).resolve() / "hirsel"
    host = Path(os.environ["HIRSEL_PLACE_TEST_HOST"]).resolve() / "platform_main"
    with tempfile.TemporaryDirectory(prefix="supplied-pure-", dir=os.environ.get("HIRSEL_OPERATOR_TEST_ROOT")) as temp:
        supplied_pure(hirsel, Path(temp), host)
