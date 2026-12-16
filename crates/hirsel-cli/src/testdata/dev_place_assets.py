"""Exercise the Dir handles of a serving App Place, before HTTP attenuation."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from urllib.request import urlopen


PROBE = '''
    let Error(Denied) = host.open(static, "new", CreateNew) else {
        return Error(Exit(status: 41u8))
    }
    let mut output = result.unwrap(host.open(directory, "written", CreateNew))
    result.unwrap(host.write(mut output, b"separate"))
    result.unwrap(host.close(take output))
    for path in ["../sibling", "../../.hirsel-dev/private", "../../.hirsel/private",
                 ".hirsel-dev/private", ".hirsel/private", "sibling", "escape", "written"] {
        if let Ok(take file) = host.open(static, path, Read) {
            let _ = host.close(take file)
            return Error(Exit(status: 42u8))
        }
    }
'''

APP = '''pub fn compose() -> app.App {
    let site = app.place("site", "member")
    app.new("demo", [
        app.host(site),
        app.limits(site, 3221225472u64),
        app.place_assets(site, "static", "assets/static"),
    ])
}
'''


def exercise(cli, host, root):
    env = dict(os.environ, XDG_RUNTIME_DIR=str(root / "run"), XDG_CACHE_HOME=str(root / "cache"))
    (root / "run").mkdir(mode=0o700)
    subprocess.run([cli, "new", "member", "--place"], cwd=root, env=env, check=True)
    member = root / "member"
    manifest = member / "hirsel.hcfg"
    manifest.write_text(manifest.read_text().replace('ReadOnlyDir("web")', 'ReadOnlyDir("static")'))
    main = member / "main.hirsel"
    source = re.sub(r"\bweb\b", "static", main.read_text())
    assert source.count("runner.serve_main(") == 1
    main.write_text(source.replace("runner.serve_main(", PROBE + "    runner.serve_main("))
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["member"])')
    app = root / "app.hirsel"
    assets = root / "assets/static"
    for base, content in [(assets, "workspace sentinel"), (member / "static", "wrong member")]:
        (base / "dist").mkdir(parents=True)
        (base / "dist/index.html").write_text(content)
    for private in [".hirsel-dev", ".hirsel"]:
        (root / private).mkdir(mode=0o700, exist_ok=True)
        (root / private / "private").write_text("private")
    sibling = root / "assets/sibling"
    sibling.write_text("outside")
    command = [cli, "dev", app, "--platform-host", host, "--backend", "cranelift",
               "--no-reload", "--json"]

    def refused(why, *options):
        result = subprocess.run([*command, *options], cwd=root, env=env, capture_output=True, text=True, timeout=60)
        assert result.returncode and why in result.stdout + result.stderr, result

    app.write_text(APP.replace("app.host(site),", 'app.host(site), app.workdir(site, "."),'))
    refused("bad component")
    app.write_text(APP.replace("assets/static", "assets/../member"))
    refused("bad component")
    app.write_text(APP)
    grants = manifest.read_text()
    manifest.write_text(grants.replace('ReadOnlyDir("static")', 'ReadOnlyDir("web")'))
    refused("app.place_assets needs ReadOnlyDir")
    manifest.write_text(grants)
    refused("overlaps", "--store", assets)
    for private in [".hirsel-dev", ".hirsel"]:
        hidden = assets / private
        hidden.mkdir()
        (hidden / "private").write_text("private")
        refused("private Place asset path")
        (hidden / "private").unlink()
        hidden.rmdir()
    escape = assets / "escape"
    escape.symlink_to(sibling)
    refused("unexpected file in asset tree")
    escape.unlink()
    with subprocess.Popen(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, text=True) as dev:
        try:
            for line in dev.stdout:
                event = json.loads(line)["payload"]
                assert not event.get("error") and not event.get("cause"), event
                if event.get("state") == "Building":
                    # Swap the source after the App check. The serving snapshot
                    # must not acquire either a new link or a changed page.
                    escape.symlink_to(sibling)
                    (assets / "dist/index.html").write_text("changed after review")
                if event.get("state") == "Serving":
                    assert escape.is_symlink()
                    with urlopen("http://" + event["listen"] + "/", timeout=10) as page:
                        body = page.read()
                        assert body == b"workspace sentinel", body
                    break
            else:
                raise AssertionError(dev.wait())
        finally:
            if dev.poll() is None:
                dev.terminate()
            dev.communicate()
    assert dev.returncode == 0
    written, = (root / ".hirsel-dev").rglob("app/written")
    assert written.read_bytes() == b"separate"
    assert not (assets / "written").exists() and not (assets / "new").exists()


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path.cwd())
