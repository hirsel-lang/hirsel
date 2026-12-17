"""Private compiler-worker inputs. The command stages the reference package for hirsel test."""

from pathlib import Path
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
    for name in ("guest_worker.hirsel", "guest_overlay.hirsel", "guest_installed.hirsel"):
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
    text = (compiler / "hirsel.hcfg").read_text()
    deps = text[text.index("        dependencies: Some(["):text.index("    program: Some(")]
    header = producer.manifest.rstrip().removesuffix(")").rstrip()
    manifest = header + "\n    tests: Some(Tests(\n        sources: [\n" + "\n".join(rows)
    (package / "hirsel.hcfg").write_text(manifest + "\n        ],\n" + deps + ")\n")


if __name__ == "__main__":
    stage_reference(Path(sys.argv[1]))
