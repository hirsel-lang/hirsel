"""Run a sandboxed browser against the Runner's loopback Front and live birth directory."""
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/toolchain-dist"))
sys.path.insert(0, str(ROOT / "tools/tests"))
from stranger_browser import browser, check
from land_combined_tree import stage_libraries

LAW = "runner@1/runner/browser_births"


def origin(url):
    address = urlsplit(url)
    check(address.scheme == "http" and address.hostname.endswith(".localhost")
          and address.path == "/hirsel" and address.port, f"invalid Reach {url!r}")
    return f"http://{address.netloc}"


def exercise(control):
    reader = control.makefile("r")
    first, sibling = map(origin, reader.readline().split())
    check(first != sibling, "two births shared an origin")
    address = urlsplit(first)
    shared = f"http://127.0.0.1:{address.port}/place/{address.hostname.split('.')[0]}/"
    with browser() as (call, version):
        def visit(url):
            call("url", {"url": url})
            return call("execute/sync", {"script": """
                return [location.origin, document.body.innerText.trim(), document.body.id,
                        performance.getEntriesByType('navigation')[0].responseStatus]
            """, "args": []})

        def script(js, *args):
            return call("execute/sync", {"script": js, "args": args})

        check(visit(first) == [first, "first cookie=-", "active", 200], "first child did not serve")
        script("localStorage.setItem('test','a'); document.cookie='a=1; Path=/'")
        check(visit(sibling) == [sibling, "b cookie=-", "", 200], "sibling received first child's cookie")
        check(script("return localStorage.getItem('test')") is None, "shared sibling storage")
        blocked = call("execute/async", {"script": """
            const [url, done] = arguments;
            const frame = document.createElement('iframe');
            frame.onload = () => {
                try { void frame.contentWindow.document; done(false); }
                catch (e) { done(e.name === 'SecurityError'); }
            };
            frame.src = url;
            document.body.appendChild(frame);
        """, "args": [first]})
        check(blocked, "sibling could read first child's DOM")
        check(visit(sibling + "/place/" + address.hostname.split('.')[0] + "/")[3] == 404,
              "birth accepted a relayed path")
        check(visit(shared)[1:] == ["first cookie=-", "", 200], "shared relay executed child script")
        control.sendall(b"+")
        renewed = origin(reader.readline().strip())
        check(renewed not in (first, sibling), "rebirth reused an origin")
        withdrawn = visit(first)
        check(withdrawn[3] == 404, f"withdrawn birth responded {withdrawn!r}")
        check(visit(renewed) == [renewed, "first cookie=-", "active", 200], "new birth did not serve")
        check(script("return localStorage.getItem('test')") is None, "rebirth inherited storage")
        check(visit(sibling)[1].startswith("b") and script("return document.cookie") == "own=1",
              "sibling was damaged")
        control.sendall(b"+")
        print(f"Chrome {version} passed birth isolation, inert relay, withdrawal and rebirth")


def main(command_prefix):
    with tempfile.TemporaryDirectory() as work, socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(1)
        root = Path(work)
        stage_libraries(ROOT / "core", root, ["claim_rule", "store", "explore", "runner"])
        runner = root / "programs/runner"
        fixture = Path(__file__).with_suffix(".hirsel.in").read_text()
        with (runner / "runner-front-origin-law.hirsel").open("a") as out:
            out.write("\n" + fixture.replace("CONTROL_PORT", f"{listener.getsockname()[1]}u16"))
        manifest = runner / "hirsel.hcfg"
        manifest.write_text(manifest.read_text().replace("runs: [", f'runs: [("{LAW}", TestRun(root_limit: Some(536870912))),', 1))
        command = [*command_prefix, "test", runner, "--libraries", root, "--offline", "--exact", LAW,
                   "--backend", "cranelift", "--test-timeout", "300", "--rerun", "--json"]
        with tempfile.TemporaryFile(mode="w+") as output, subprocess.Popen(command, stdout=output) as process:
            while process.poll() is None:
                try:
                    control, _ = listener.accept()
                except TimeoutError:
                    continue
                with control:
                    control.settimeout(60)
                    exercise(control)
                break
            process.wait()
            output.seek(0)
            result = output.read()
            print(result if process.returncode else "Runner fixture finished")
            check(process.returncode == 0, "Runner browser fixture failed")
            rows = [row for row in json.loads(result)["result"]["tests"] if not row.get("refusal")]
            check(len(rows) == 1 and rows[0]["definition"] == LAW and rows[0]["passed"]
                  and rows[0]["source"] == "executed", "expected one executed browser fixture")


if __name__ == "__main__":
    main(sys.argv[1:])
