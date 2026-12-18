#!/usr/bin/env python3
import argparse
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
API = ROOT / "core" / "std" / "api"


def fences(path):
    lines = path.read_text().splitlines()
    found = []
    inside = False
    start = 0
    body = []
    for number, line in enumerate(lines, 1):
        if line.startswith("```"):
            if not inside and line.strip() == "```hirsel":
                inside = True
                start = number + 1
                body = []
            elif inside and line.strip() == "```":
                found.append((start, "\n".join(body)))
                inside = False
            elif inside:
                body.append(line)
        elif inside:
            body.append(line)
    return found


def first_line(source):
    for line in source.splitlines():
        stripped = line.strip()
        if stripped and not stripped.startswith("//"):
            return stripped
    return ""


def recipes():
    result = []
    for path in sorted(API.rglob("*.md")):
        for line, source in fences(path):
            first = first_line(source)
            if first.startswith("pub") or not first:
                continue
            result.append((path.relative_to(API).as_posix(), line, source))
    return result


FRAGMENTS = {
    "std.config.new": (
        "fn start(address: String, port: u16, timeout: u64) {}\n"
        "fn report(message: String) {}\n"
        "fn recipe(e: Env, a: Args) {\n",
        "\n}\n",
    ),
    "std.file.replace": (
        "fn recipe(d: Dir, payload: Bytes) -> Result[(), std.file.ReplaceError] waits {\n",
        "\nOk(())\n}\n",
    ),
    "std.http_client.pool": (
        "fn recipe(n: Net, c: Clock, tasks: Tasks, token: Secret[Bytes]) -> Result[(), std.http_client.FetchError] waits {\n",
        "\nOk(())\n}\n",
    ),
    "std.trace.logger": (
        "fn recipe(c: Clock, err: Stderr, level: telemetry.Level, scope: telemetry.Scope, n: i64) -> Result[(), core.WriteError] waits {\n",
        "\nOk(())\n}\n",
    ),
}


def recipe_fragment(document, source):
    if first_line(source).split(None, 1)[0] in {"type", "fn", "@test"}:
        return None
    calls = re.findall(r'//[^\n]*|"(?:\\.|[^"\\])*"|\b(std\.\w+\.\w+)\s*\(', source)
    contexts = set(calls).intersection(FRAGMENTS)
    if len(contexts) != 1:
        raise ValueError(f"std API recipe {document} needs one consumer context, found {sorted(contexts)}")
    return FRAGMENTS[contexts.pop()]


def config_main_body(source):
    opening = source.index("{")
    closing = source.rfind("}")
    return source[opening + 1:closing]


def consumer_module(document, source):
    first = first_line(source)
    if document == "dir.md" and first.startswith("fn visit_sources("):
        return (
            "fn visit(e: std.dir.Entry) {}\n"
            "fn report(problem: std.dir.WalkError) {}\n"
            + source + "\n"
        )
    if document == "config.md" and first.startswith("fn main("):
        return (
            "fn run(port: u16, verbose: bool, tags: List[String], level: telemetry.Level, inputs: List[String]) -> Result[(), String] { Ok(()) }\n"
            "fn recipe(e: Env, a: Args, err: Stderr) -> Result[(), String] waits {\n"
            "    let _ = stderr.write(err, \"\")\n"
            + config_main_body(source)
            + "\n}\n"
        )
    fragment = recipe_fragment(document, source)
    if fragment is None:
        return source + "\n"
    prefix, suffix = fragment
    return prefix + source + suffix


def module_name(index):
    return f"recipe_{index}"


def write_consumer(work, found):
    package = work / "consumer"
    package.mkdir()
    entries = ['("main.hirsel", "main")']
    (package / "main.hirsel").write_text("pub fn main() -> Result[(), u8] { Ok(()) }\n")
    for index, (document, line, source) in enumerate(found):
        name = module_name(index)
        filename = name + ".hirsel"
        try:
            text = consumer_module(document, source)
        except ValueError as error:
            raise ValueError(f"{error} (fence line {line})") from None
        (package / filename).write_text(text)
        entries.append(f'("{filename}", "{name}")')
    manifest = ('pkg_v1.Package(name: "local/std_api_recipes", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, '
                'dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))], '
                f'sources: [{", ".join(entries)}])\n')
    (package / "hirsel.hcfg").write_text(manifest)
    return package


def run(command, cwd):
    return subprocess.run(command, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def compile_recipes(compiler, work, found):
    package = write_consumer(work, found)
    checked = run(
        [compiler, "check", str(package), "--libraries", str(ROOT / "core"), "--source-std"],
        cwd=work,
    )
    if checked.returncode:
        output = checked.stdout + checked.stderr
        raise ValueError("std API consumer recipes do not check:\n" + output.strip())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--compiler", required=True)
    args = parser.parse_args()
    try:
        found = recipes()
        if len(found) < 9:
            raise ValueError(f"expected at least 9 std API usage recipes, found {len(found)}")
        with tempfile.TemporaryDirectory(prefix="hirsel-std_api_recipes-") as temporary:
            work = pathlib.Path(temporary)
            compile_recipes(args.compiler, work, found)
    except (OSError, ValueError) as error:
        sys.stderr.write(str(error) + "\n")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
