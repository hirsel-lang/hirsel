"""Private compiler-worker inputs. The command stages the reference package for hirsel test."""

from pathlib import Path
import hashlib
import re
import shutil
import sys

import bootstrap


def worker_sources(compiler=bootstrap.PACKAGE):
    """The reader program itself requires Args and standard streams."""
    reader = compiler.parent / "hirsel-read-source"
    declared = bootstrap._list((reader / "hirsel.hcfg").read_text(), "sources")
    modules = [("content.hirsel", "content"), ("archive.hirsel", "package_archive")]
    selected = [(name, unit) for name, unit in re.findall(r'\("([^"]+)", "([^"]+)"\)', declared)
                if unit in {"content", "package_archive"}]
    if selected != modules:
        raise bootstrap.Refused("guest archive input differs from the reader inventory")
    paths = [(reader / name, unit) for name, unit in selected]
    for name in ("guest_worker.hirsel", "guest_overlay.hirsel", "guest_installed.hirsel", "guest_resolve.hirsel"):
        paths.append((compiler / name, "guest_worker"))
    return tuple((path.relative_to(compiler.parent), unit, path.read_bytes()) for path, unit in paths)


def stage_reference(root, compiler=bootstrap.PACKAGE):
    """Use the compiler's existing test dependencies without granting the reader program."""
    sources = worker_sources(compiler)
    producer = bootstrap.guest_producer(compiler)
    shutil.copytree(compiler.parent, root, ignore=shutil.ignore_patterns(compiler.name))
    package = root / compiler.name
    producer.write_package(package)
    rows = []
    for path, unit, data in sources:
        name = path.name
        with (package / name).open("xb") as dest:
            dest.write(data)
        rows.append(f'            ("{name}", "{unit}"),')
    for name in ("guest_inputs.hirsel", "guest_overlay_laws.hirsel"):
        shutil.copyfile(compiler / "tests" / name, package / name)
        rows.append(f'            ("{name}", "laws"),')
    std = compiler.parents[1] / "core/std"
    declared = bootstrap._list((std / "hirsel.hcfg").read_text(), "sources")
    modules = {"codec", "codec_mismatch", "codec_sink", "codec_storage", "utf8", "int",
               "key_sink", "sha256", "float", "crc64avro", "guest"}
    inputs = []
    found = set()
    for path, module in re.findall(r'\("([^"]+)", "([^"]+)"\)', declared):
        if module not in modules:
            continue
        found.add(module)
        data = (std / path).read_bytes()
        literal = "".join(f"\\x{b:02x}" for b in data)
        digest = ", ".join(str(b) for b in hashlib.sha256(data).digest())
        inputs.append(f'    guest_worker.StandardSource(path: "{path}", module: "{module}", '
                      f'digest: [{digest}], text: b"{literal}"),')
    if found != modules:
        raise bootstrap.Refused(f"missing std inputs for guest laws: {sorted(modules - found)}")
    identity = ", ".join(str(b) for b in producer.identity)
    (package / "installation.hirsel").write_text(
        'fn guest_library() -> List[guest_worker.StandardSource] {\n    [\n'
        + "\n".join(inputs) + '\n    ]\n}\n'
        + f'fn producer_identity() -> Inline[u8, 32] {{ [{identity}] }}\n')
    rows.append('            ("installation.hirsel", "laws"),')
    text = (compiler / "hirsel.hcfg").read_text()
    deps = text[text.index("        dependencies: Some(["):text.index("    program: Some(")]
    header = producer.manifest.rstrip().removesuffix(")").rstrip()
    manifest = header + "\n    tests: Some(Tests(\n        sources: [\n" + "\n".join(rows)
    (package / "hirsel.hcfg").write_text(manifest + "\n        ],\n" + deps + ")\n")


if __name__ == "__main__":
    stage_reference(Path(sys.argv[1]))
