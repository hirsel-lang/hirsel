"""The identity of a checked CLI helper in an installed generation.

A libexec helper carries no identity of its own: a file beside it could not
authenticate the image it sits next to. The installer records every archive
member's sha256 in the generation inventory, and the generation history names
that inventory by digest. A helper is admitted only when it is the executable
regular file that the authenticated row records, in the generation installed
for the caller's target.

    python3 helper_registration.py GENERATION TARGET NAME...

GENERATION is <home>/toolchains/<tag>/<target>/<archive sha256>.
"""

import hashlib
import json
import os
import stat
import sys
from pathlib import Path

LIBEXEC = "libexec/hirsel"
STATE = ".install"
RECEIPT = "install-receipt.json"
RECORD_LIMIT = 1 << 20
INVENTORY_LIMIT = 64 << 20


class Refused(Exception):
    pass


def _read(directory: Path, name: str, limit: int, missing: str) -> bytes:
    try:
        fd = os.open(directory / name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except (FileNotFoundError, NotADirectoryError):
        raise Refused(missing) from None
    except OSError as error:
        raise Refused(f"{missing}: {error.strerror}") from None
    with os.fdopen(fd, "rb") as file:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise Refused(missing)
        data = file.read(limit + 1)
    if len(data) > limit:
        raise Refused(f"{name} exceeds its byte limit")
    return data


def _record(directory: Path, name: str, missing: str) -> dict:
    try:
        value = json.loads(_read(directory, name, RECORD_LIMIT, missing))
    except ValueError:
        raise Refused(f"invalid {name}") from None
    if not isinstance(value, dict):
        raise Refused(f"invalid {name}")
    return value


def _image_digest(image: Path, name: str) -> str:
    try:
        fd = os.open(image, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except (FileNotFoundError, NotADirectoryError):
        raise Refused(f"missing helper image {name}") from None
    except OSError as error:
        raise Refused(f"unreadable helper image {name}: {error.strerror}") from None
    with os.fdopen(fd, "rb") as file:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode):
            raise Refused(f"missing helper image {name}")
        if not before.st_mode & stat.S_IXUSR:
            raise Refused(f"helper {name} is not executable")
        digest = hashlib.sha256()
        for chunk in iter(lambda: file.read(1 << 20), b""):
            digest.update(chunk)
        after = os.fstat(fd)
    if (before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_size, after.st_mtime_ns, after.st_ctime_ns):
        raise Refused(f"helper {name} changed while it was verified")
    return digest.hexdigest()


def verify(generation: Path, target: str, names) -> dict:
    """Map each helper name to its image path, refusing any helper that is not
    the executable the generation's authenticated inventory records."""
    generation = Path(os.path.abspath(generation))
    archive, path_target, tag = generation.name, generation.parent.name, generation.parent.parent.name
    home = generation.parents[3]
    if generation.parents[2].name != "toolchains":
        raise Refused(f"{generation} is not an installed generation")
    if path_target != target:
        raise Refused(f"generation is installed for {path_target}, not {target}")
    receipt = _record(generation, RECEIPT, "missing install receipt")
    if receipt.get("target") != target or receipt.get("archive_sha256") != archive:
        raise Refused("install receipt names another target or archive")
    state = home / STATE
    history = _record(state, f"generation-{hashlib.sha256(tag.encode()).hexdigest()}.json",
                      f"missing generation history for {tag}")
    if history.get("tag") != tag or history.get("archive") != archive:
        raise Refused("generation history names another tag or archive")
    raw = _read(state / "inventories", f"{archive}.json", INVENTORY_LIMIT,
                f"missing generation inventory for {archive}")
    if hashlib.sha256(raw).hexdigest() != history.get("inventory"):
        raise Refused("generation inventory changed")
    rows = {row.get("path"): row for row in json.loads(raw) if isinstance(row, dict)}
    images = {}
    for name in names:
        if not name or "/" in name or name in (".", ".."):
            raise Refused(f"invalid helper name {name!r}")
        row = rows.get(f"{LIBEXEC}/{name}")
        if row is None or row.get("kind") != "file" or not row.get("executable", 0) & 0o100:
            raise Refused(f"helper {name} is not an executable in the generation inventory")
        image = generation / LIBEXEC / name
        if _image_digest(image, name) != row.get("sha256"):
            raise Refused(f"helper {name} differs from its generation inventory")
        images[name] = image
    return images


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    try:
        for name, image in verify(Path(sys.argv[1]), sys.argv[2], sys.argv[3:]).items():
            print(f"{name} {image}")
    except Refused as refusal:
        sys.exit(f"helper refused: {refusal}")
