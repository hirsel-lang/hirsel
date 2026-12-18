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
PACKAGE = Path("compiler/hirsel-cli-args")
STD = ("string-find", "string-unicode", "string", "char", "list", "int", "net",
       "float", "float-ieee", "float-math", "cursor")


def layout(compiler, kit, work):
    """Lay the command line package out as one Direct program."""
    units = [(f"std.{stem.partition('-')[0]}", Path(f"core/std/{stem}.hirsel").read_bytes()) for stem in STD]
    units.append(("evaluator.docs_library", Path("compiler/hirsel-guest-eval/docs_library.hirsel").read_bytes()))
    manifest = (PACKAGE / "hirsel.hcfg").read_text()
    units.extend((module, (PACKAGE / file).read_bytes())
                 for file, module in re.findall(r'\("([^"]+\.hirsel)", "(\w+)"\)', manifest))
    return standalone(compiler, kit, units, [], work / "cli-args", 8 << 20)


def run(program, argv, timeout=60):
    with tempfile.TemporaryDirectory() as home:
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1"}
        result = subprocess.run([program, *argv], cwd=home, env=env, capture_output=True,
                                timeout=timeout)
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
        return [f"host/{HEX[:32]}/{HEX[:32]}"]
    if command["operands"] == "one_or_pair":
        return ["a"]
    return []


def cases(commands):
    names = {command["name"] for command in commands}
    yield []
    yield ["--help"]
    yield ["-h"]
    yield ["--version"]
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
        for refusal in (["--zz"], ["--zz", "--json"], ["--", "--zz"], ["-"], ["--mem", "--help"],
                        ["--mem=exact", "--help"], ["--mem=bad"], ["--seed", "--help"],
                        ["--seed=1"], ["--wait=5x"], ["--wait=", "--zz"], ["--wait=99999999999999999999s"]):
            yield [*words, *refusal]
        yield ["--json", *words, "--zz"]
        yield ["-C", "dir", *words, "--zz"]
        for count in range(1, 4):
            yield [*words, *["a"] * count, "--help"]
            yield [*words, *["a"] * count, "--zz", "--json"]
        for typo in misspellings(words[-1]):
            written = " ".join([*words[:-1], typo])
            if written not in names and typo:
                yield [*words[:-1], typo]
                yield [*words[:-1], typo, "--json"]
        if command["operands"] == "namespace":
            yield [*words, "nowhere"]
            yield [*words, "nowhere", "--json"]
        if command["operands"].startswith("host/"):
            hexa = HEX[:32]
            for operand in ("store/" + hexa, "store/" + hexa.upper(), "store/1", "@r", "@",
                            f"host/{hexa}/{hexa.upper()}", f"host/{hexa}/{hexa[:-1]}", f"x/{hexa}/{hexa}"):
                yield [*words, operand]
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


def compare(candidate, oracle, workers=8):
    commands = declarations(oracle)
    unique = list(dict.fromkeys(tuple(case) for case in cases(commands)))
    with ThreadPoolExecutor(workers) as pool:
        ours = list(pool.map(lambda argv: run(candidate, argv), unique))
        compared = [(argv, mine) for argv, mine in zip(unique, ours) if mine[0] != UNSERVED]
        theirs = list(pool.map(lambda pair: run(oracle, pair[0]), compared))
    failures = [(argv, mine, actual) for (argv, mine), actual in zip(compared, theirs) if mine != actual]
    unserved = {}
    for argv, (code, _, err) in zip(unique, ours):
        if code == UNSERVED:
            name = re.fullmatch(rb"hirsel: (.+) is not served by the Hirsel command line yet\n", err)
            unserved.setdefault(name.group(1).decode() if name else repr(err), []).append(argv)
    return len(unique), len(compared), failures, unserved


def check(compiler, kit, work, oracle):
    """Require the Direct command line to answer every help and refusal case as `oracle` does."""
    total, compared, failures, unserved = compare(layout(compiler, kit, work), oracle)
    for argv, mine, actual in failures[:20]:
        print("argv", list(argv), "\n  hirsel:", actual, "\n  direct:", mine)
    if failures or compared < total // 2:
        raise SystemExit(f"command line differs: {compared} of {total} cases compared, {len(failures)} differ")
    if "help" in unserved or any(name.startswith("'") or name.startswith('"') for name in unserved):
        raise SystemExit(f"help or an unnamed request is unserved: {sorted(unserved)[:5]}")
    rows = sum(map(len, unserved.values()))
    print(f"command line: {compared} of {total} cases match hirsel; {rows} unserved over {len(unserved)} requests")
