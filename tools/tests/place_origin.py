"""G-138 L3. Dial two issued class Reach bases through the development ingress."""

import argparse
from http.client import HTTPConnection
import os
from pathlib import Path
import re
import tempfile
from urllib.parse import urlsplit

from deploy_e2e_golden_manifest import SECRET_NAME, golden_deploy_args, stage_golden_app
from deploy_e2e_golden_path import (
    SECRET_VALUE, approve_creation, build_recipe, free_address, http_json, merge_code_stores,
    product_env, run_cli, run_json, running_launcher, wait_ready, ws_granted,
)


def get(addr, path, *, authority=None):
    client = HTTPConnection(addr, timeout=10)
    try:
        client.request("GET", path, headers={"Host": authority} if authority else {})
        response = client.getresponse()
        response.read()
        return response.status, response.headers
    finally:
        client.close()


def place_origin(hirsel, work):
    state = work / "host"
    state.mkdir(mode=0o700)
    env = dict(os.environ, XDG_CONFIG_HOME=str(work / "config"))
    recipes, stores = {}, []
    for name, entry, extra in (
        ("hub", "golden_hub", ["Stdin", "Stderr", f"Secret:api_key=sealed:{SECRET_NAME} mac"]),
        ("item", "golden_item", ["Hub:vendor=attest", "Places:sessions=sessions"]),
        ("sidecar", "golden_sidecar", []),
    ):
        _, recipes[name], store = build_recipe(
            hirsel, product_env(env), work, name, f"local/{entry}@1/main/main",
            ["Clock", "Random", "Tasks", *extra],
        )
        stores.append(store)
    code = work / "code"
    merge_code_stores(code, stores)
    app_dir = work / "app"
    stage_golden_app(app_dir, item_origin="*.apps.golden.test")
    deploy_args = golden_deploy_args(
        recipes["hub"], recipes["sidecar"], recipes["item"], recipes["sidecar"],
    )
    addr = free_address()
    port = int(addr.rsplit(":", 1)[1])
    recovery, _ = run_cli(hirsel, env, "secret", "recovery-public", binary_stdin=os.urandom(32))
    run_cli(hirsel, env, "secret", "init", "--state", state, "--recovery-recipient", recovery.strip())
    log = work / "launcher.log"
    with running_launcher(hirsel, state, env, log):
        try:
            run_cli(hirsel, env, "secret", "set", SECRET_NAME, binary_stdin=SECRET_VALUE)
            submitted = run_json(
                hirsel, env, "deploy", app_dir, *deploy_args, "--code-store", code, "--approve", "held", "--wait", "--json",
                "--set", f"deploy.listen.hub={addr}", "--set", f"deploy.listen.sidecar={free_address()}",
                "--set", 'deploy.arguments.hub=["--banner","origin-law"]',
                "--set", 'deploy.arguments.sidecar=["--tag","sidecar-stack"]', expected_code=75,
            )
            for root in submitted["result"]["roots"]:
                approve_creation(hirsel, env, root)
            wait_ready(addr)
            hub = run_json(hirsel, env, "status", "--group", "hub", "--json")["result"]
            item = next(row for row in hub["class_rollouts"] if row["param"] == "items")
            module = state / "objects/modules" / item["assembly"]

            births = []
            for key, seed in (("first", "seed-one"), ("second", "seed-two")):
                reach = http_json(f"http://{addr}/spawn", method="POST",
                                  headers={"X-Item-Key": key, "X-Item-Seed": seed})
                assert reach["status"] == "created", reach
                base = urlsplit(reach["base"])
                assert re.fullmatch(r"c[a-z2-7]{40}\.localhost", base.hostname or ""), reach
                assert reach["base"] == f"http://{base.hostname}:{port}/hirsel", reach
                birth = base.hostname.split(".")[0]
                wait_ready(base.netloc)
                reply = ws_granted(hirsel, env, module, base._replace(scheme="ws").geturl(),
                                   "main/get_seed")
                assert reply == ["v1", key, seed], (reach, reply)
                status, headers = get(base.netloc, "/hirsel/status")
                assert status == 200 and "sandbox" not in headers.get_all("Content-Security-Policy", []), headers
                births.append((birth, base.netloc))

            (first, origin), (second, _) = births
            assert first != second, births
            for path in (f"/place/{first}/hirsel/status", f"/place/{second}/hirsel/status"):
                status, _ = get(origin, path)
                assert status == 404, (origin, path, status)
            assert http_json(f"http://{addr}/info")["banner"] == "origin-law"
            # The Wire-only child refuses a plain GET before checking its path.
            status, _ = get(origin, "/info")
            assert status == 400, (origin, "/info", status)
            wrong_port = port - 1 if port == 65535 else port + 1
            assert get(origin, "/hirsel/status", authority=f"{first}.localhost:{wrong_port}")[0] == 404
            status, headers = get(addr, f"/place/{first}/hirsel/status")
            assert status == 200 and headers.get_all("Content-Security-Policy") == ["sandbox"], (status, headers)
            assert headers.get_all("X-Content-Type-Options") == ["nosniff"], headers
        except Exception as error:
            error.add_note(log.read_text(errors="replace")[-4000:])
            raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hirsel", nargs="?", type=Path)
    args = parser.parse_args()
    hirsel = args.hirsel or Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]) / "hirsel"
    with tempfile.TemporaryDirectory(prefix="place-origin-", dir=os.environ.get("HIRSEL_OPERATOR_TEST_ROOT")) as temp:
        place_origin(hirsel.resolve(), Path(temp))
    print("G-138 L3 passed for two class births through Catalog and ingress")


if __name__ == "__main__":
    main()
