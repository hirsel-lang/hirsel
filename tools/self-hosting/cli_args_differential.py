"""Compare the Hirsel command line against the installed `hirsel` on help and refusals."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess
import tempfile

from registered_shell import standalone

UNSERVED = 70
HEX = "0123456789abcdef" * 2
WELL_FORMED = ("store/" + HEX, "@r", f"host/{HEX}/{HEX.upper()}")
MALFORMED = ("store/" + HEX.upper(), "store/1", "@", f"host/{HEX}/{HEX[:-1]}", f"x/{HEX}/{HEX}")
BARE = ("one", "one_or_pair", "many", "guest_tail")
SERVED = ("help", "toolchain", "lock inspect")
SUPPLIED = "--stdin"
PACKAGE = Path("compiler/hirsel-cli-args")
STD = ("string-find", "string-unicode", "string", "char", "list", "int", "net",
       "float", "float-ieee", "float-math", "cursor")


def layout(compiler, kit, work):
    """Lay the command line package out as one Direct program."""
    units = [(f"std.{stem.partition('-')[0]}", Path(f"core/std/{stem}.hirsel").read_bytes()) for stem in STD]
    for module in ("docs_library", "environment_plan"):
        units.append((f"evaluator.{module}", Path(f"compiler/hirsel-guest-eval/{module}.hirsel").read_bytes()))
    manifest = (PACKAGE / "hirsel.hcfg").read_text()
    units.extend((module, (PACKAGE / file).read_bytes())
                 for file, module in re.findall(r'\("([^"]+\.hirsel)", "(\w+)"\)', manifest))
    return standalone(compiler, kit, units, [], work / "cli-args", 8 << 20)


def run(program, argv, timeout=60):
    with tempfile.TemporaryDirectory() as home:
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1"}
        result = subprocess.run([program, *argv], cwd=home, env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=timeout)
        return result.returncode, result.stdout, result.stderr


def declarations(oracle):
    code, out, err = run(oracle, ["help", "--json"])
    if code:
        raise SystemExit(f"help --json failed: {code} {err!r}")
    return json.loads(out)["result"]["commands"]


def misspellings(word):
    yield word[:-1]
    yield word + word[-1]
    if len(word) > 2:
        yield word[1] + word[0] + word[2:]


def typos(words, known):
    for typo in misspellings(words[-1]):
        if typo and " ".join([*words[:-1], typo]) not in known:
            yield [*words[:-1], typo]


def declared(command):
    return {name for option in command["options"] for name in option["names"]}


def takes(command, tail):
    """Whether `command WORD *tail` parses as a request by the command's declared operands and options."""
    return command is not None and command["operands"] in BARE and set(tail) <= declared(command)


def value_forms(option):
    """Spellings that consume this option and leave the parser expecting more."""
    name = option["names"][0]
    syntax = option["syntax"]
    if syntax == "value":
        return [[name, "v"], [name, "-"], [name, "-5"], [name, "1e3"]]
    if syntax == "optional_equals":
        return [[name], [name + "=5s"], [name + "=250ms"]]
    if syntax == "optional_value":
        return [[name], [name + "=exact"], [name, "sampled"]]
    return [[name]]


def accepted_operand(command):
    """The shortest operand list the command accepts, so option checks are reached."""
    if command["operands"].startswith("host/"):
        return [f"host/{HEX}/{HEX}"]
    if command["operands"] == "one_or_pair":
        return ["a"]
    return []


def cases(commands):
    """Requests whose stdout, stderr and status must equal the installed `hirsel`."""
    known = {command["name"]: command for command in commands}
    yield []
    yield ["--help"]
    yield ["-h"]
    yield ["--version", "x"]
    yield ["--version", "--json"]
    yield ["help", "--json", "nowhere"]
    yield ["help", "--json"]
    yield ["--json", "--help"]
    for command in commands:
        words = command["name"].split(" ")
        yield [*words, "--help"]
        yield [*words, "-h"]
        yield ["help", *words]
        yield ["help", *words, "--json"]
        yield ["--json", "help", *words]
        yield [*words, "--help", "--json"]
        yield ["help", *words[:-1], "zz" + words[-1]]
        for refusal in (["--zz"], ["--zz", "--json"], ["-"], ["--mem", "--help"],
                        ["--mem=exact", "--help"], ["--mem=bad"], ["--seed", "--help"],
                        ["--seed=1"], ["--wait=5x"], ["--wait=", "--zz"], ["--wait=99999999999999999999s"]):
            yield [*words, *refusal]
        if command["operands"] != "guest_tail":
            yield [*words, "--", "--zz"]
        yield ["--json", *words, "--zz"]
        yield ["-C", "dir", *words, "--zz"]
        for count in range(1, 4):
            yield [*words, *["a"] * count, "--help"]
            yield [*words, *["a"] * count, "--zz", "--json"]
        parent = known.get(" ".join(words[:-1]))
        for typo in typos(words, known):
            for tail in ([], ["--json"]):
                if not takes(parent, tail):
                    yield [*typo, *tail]
        if command["operands"] == "namespace":
            yield [*words, "nowhere"]
            yield [*words, "nowhere", "--json"]
        if command["operands"].startswith("host/"):
            for operand in MALFORMED:
                yield [*words, operand]
                yield [*words, operand, "--json"]
            if "--json" not in declared(command):
                for operand in WELL_FORMED:
                    yield [*words, operand, "--json"]
        words = [*words, *accepted_operand(command)]
        once = [option for option in command["options"] if option["multiplicity"] == "once"]
        for first, second in zip(once, once[1:]):
            for a, b in ((first, second), (second, first)):
                twice = [*value_forms(a)[0], *value_forms(a)[0], *value_forms(b)[0], *value_forms(b)[0]]
                yield [*words, *twice]
                yield [*words, *twice, "--json"]
        for option in command["options"]:
            name = option["names"][0]
            if name == "--help":
                continue
            for form in value_forms(option):
                yield [*words, *form, "--help"]
                yield [*words, *form, "--zz"]
                if option["multiplicity"] == "once":
                    yield [*words, *form, *form]
                    yield [*words, *form, *form, "--json"]
            if option["syntax"] == "value":
                yield [*words, name]
                yield [*words, name, "--json"]
                yield [*words, name, "--zz"]
                for short in option["names"]:
                    if len(short) == 2 and short != "--":
                        yield [*words, short + "v", "--zz"]
                        yield [*words, short + "=v", "--zz"]


def served(name, argv):
    """Requests the Direct command line dispatches, so they must match hirsel; reading supplied input is not yet served."""
    return (name.split(" ")[0] in SERVED or name in SERVED) and SUPPLIED not in argv


def invocations(commands):
    """Well-formed requests and the command each reaches."""
    known = {command["name"]: command for command in commands}
    yield ("--version",), "--version"
    for command in commands:
        words = command["name"].split(" ")
        if command["operands"] not in ("namespace", "one_or_pair") and not command["operands"].startswith("host/"):
            yield tuple(words), command["name"]
            if "--json" in declared(command):
                yield (*words, "--json"), command["name"]
                yield ("--json", *words), command["name"]
            if SUPPLIED in declared(command):
                yield (*words, SUPPLIED), command["name"]
                if "--json" in declared(command):
                    yield (*words, SUPPLIED, "--json"), command["name"]
                    yield ("--json", *words, SUPPLIED), command["name"]
        if command["operands"] == "one_or_pair":
            yield (*words, "a"), command["name"]
        if command["operands"] == "guest_tail":
            yield (*words, "--", "--zz"), command["name"]
        if command["operands"].startswith("host/"):
            for operand in WELL_FORMED:
                yield (*words, operand), command["name"]
                if "--json" in declared(command):
                    yield (*words, operand, "--json"), command["name"]
        parent = known.get(" ".join(words[:-1]))
        for typo in typos(words, known):
            for tail in ([], ["--json"]):
                if takes(parent, tail):
                    yield (*typo, *tail), parent["name"]


def plan(commands):
    """Map each request to the command it must report unserved, or None when it must match."""
    compared = dict.fromkeys(tuple(case) for case in cases(commands))
    unserved = {}
    for argv, name in invocations(commands):
        if served(name, argv):
            compared[argv] = None
        else:
            unserved[argv] = name
    if both := compared.keys() & unserved.keys():
        raise SystemExit(f"requests both compared and unserved: {sorted(both)[:5]}")
    return {**compared, **unserved}


def marker(name):
    return f"hirsel: {name} is not served by the Hirsel command line yet\n".encode()


def faults(rows):
    """Rows the gate rejects: a planned request without its exact marker, or any other row unequal to hirsel."""
    for argv, name, mine, actual in rows:
        if name is not None:
            if mine != (UNSERVED, b"", marker(name)):
                yield argv, name, mine, actual
        elif mine[0] == UNSERVED or mine != actual:
            yield argv, name, mine, actual


def compare(candidate, oracle, workers=8):
    planned = plan(declarations(oracle))
    with ThreadPoolExecutor(workers) as pool:
        ours = dict(zip(planned, pool.map(lambda argv: run(candidate, argv), planned)))
        asked = [argv for argv, name in planned.items() if name is None and ours[argv][0] != UNSERVED]
        theirs = dict(zip(asked, pool.map(lambda argv: run(oracle, argv), asked)))
    return [(argv, name, ours[argv], theirs.get(argv)) for argv, name in planned.items()]


def controls(rows):
    """Require the gate to reject an unserved claim on each request that must match or name another command."""
    index = {argv: position for position, (argv, *_) in enumerate(rows)}
    refused = next(argv for argv, name, mine, _ in rows
                   if name is None and len(argv) == 2 and argv[1] == "--zz" and mine[0] != UNSERVED)
    other = next(argv for argv, name, *_ in rows if name not in (None, "--version"))
    setup = ("toolchain", "setup", "install", "--json")
    swaps = [(("help", "--json"), (UNSERVED, b"", marker("help --json"))),
             (("--json", "--help"), (UNSERVED, b"", marker("help"))),
             (("--version", "x"), (UNSERVED, b"", marker("--version"))),
             (refused, (UNSERVED, b"", marker(refused[0]))),
             (("--version",), (UNSERVED, b"", marker("foo"))),
             (("--version",), (UNSERVED, b"", repr(b"unknown exit 70\n").encode())),
             (("--version",), (UNSERVED, b"hirsel\n", marker("--version"))),
             (("--version",), (2, b"", b"hirsel: --version failed\n")),
             (other, (UNSERVED, b"", marker("help"))),
             (("toolchain", "list"), (UNSERVED, b"", marker("toolchain list"))),
             (("lock", "inspect"), (UNSERVED, b"", marker("lock inspect"))),
             (("lock", "inspect", SUPPLIED), rows[index[("lock", "inspect")]][3]),
             (setup, (2, rows[index[setup]][3][1].replace(b'"contract":"read"', b'"contract":"submit"'), b""))]
    for argv, mine in swaps:
        row = rows[index[argv]]
        changed = [*rows[:index[argv]], (argv, row[1], mine, row[3]), *rows[index[argv] + 1:]]
        if [fault[0] for fault in faults(changed)] != [argv]:
            raise SystemExit(f"gate accepts {mine!r} for {list(argv)}")
    return len(swaps)


def check(compiler, kit, work, oracle):
    """Require the Direct command line to answer every help and refusal case as `oracle` does."""
    rows = compare(layout(compiler, kit, work), oracle)
    failed = list(faults(rows))
    for argv, name, mine, actual in failed[:20]:
        print("argv", list(argv), "\n  hirsel:", name or actual, "\n  direct:", mine)
    if failed:
        raise SystemExit(f"command line differs on {len(failed)} of {len(rows)} cases")
    rejected = controls(rows)
    unserved = [name for _, name, _, _ in rows if name is not None]
    print(f"command line: {len(rows) - len(unserved)} of {len(rows)} cases match hirsel; "
          f"{len(unserved)} unserved over {len(set(unserved))} commands; {rejected} controls rejected")
