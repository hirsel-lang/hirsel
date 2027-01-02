"""Build a release record payload from a sealed asset directory.

The candidate that CI qualifies and the record the signing host signs both
come from this producer, so the two differ only in `published_at`. A rolling
candidate already carries the instant its tag binds, so it equals the record.
"""
from functools import lru_cache
import hashlib
import json
import re
import subprocess
import tarfile
from pathlib import Path
from hdata import ROOT, inventory_inputs, load_json_unique, release_product, query

HOST_INVENTORY = 'hirsel-host.json'

# Keep the release producer within the signed catalog's admission bounds.
MAX_HOST_ARCHIVE_BYTES = 2 << 30
MAX_HOST_EXPANDED_BYTES = 8 << 30

TAG = r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?(?:\+[A-Za-z0-9.-]+)?"
# A tagged candidate has no publication time. Signing replaces this value.
CANDIDATE_PUBLISHED_AT = 1


def check(ok, message):
    if not ok:
        raise ValueError(message)


def decode(data):
    return load_json_unique(data, "duplicate field")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def checksums(body):
    """Parse a sealed SHA256SUMS inventory into {name: digest}."""
    check(len(body) <= 1 << 20, "invalid checksum inventory")
    return query("checksums", body=body.decode("ascii"))


def archive_notices(commit):
    """Read the actual blobs, including when the controller is on a different commit."""
    check(re.fullmatch('[0-9a-f]{40}', commit), "expected a full source commit")
    required = {'LICENSE', 'NOTICES.md', 'NOTICES-aarch64.md', 'licenses/NOTICES.md',
                'licenses/LICENSE.byte-search', 'licenses/LICENSE.crc32c', 'licenses/vendor/README.md',
                'licenses/vendor/git/NOTICE', 'licenses/vendor/iroh/licenses/iroh-MIT',
                'licenses/vendor/iroh/licenses/noq-MIT'}
    native = 'tools/toolchain-dist/licenses/'
    listing = subprocess.check_output(['git', 'ls-tree', '-rz', commit, '--', 'LICENSE',
                                       'NOTICES.md', 'NOTICES-aarch64.md', 'licenses', native], cwd=ROOT)
    paths = {}
    for row in listing.rstrip(b'\0').split(b'\0'):
        info, path = row.decode().split('\t', 1)
        mode, kind, oid = info.split()
        check(mode == '100644' and kind == 'blob', f"invalid notice source {path}")
        name = path.replace(native, 'licenses/native/', 1) if path.startswith(native) else path
        check(name not in paths, f"duplicate notice source {name}")
        paths[name] = oid
    check(required <= paths.keys(), f"missing notice sources: {sorted(required - paths.keys())}")
    check(any(name.startswith('licenses/native/') for name in paths), "missing native licences")
    blobs = subprocess.check_output(['git', 'cat-file', '--batch'], cwd=ROOT,
                                    input=''.join(oid + '\n' for oid in paths.values()).encode())
    result = {}
    offset = 0
    for name, oid in paths.items():
        end = blobs.index(b'\n', offset)
        actual, kind, size = blobs[offset:end].decode().split()
        check(actual == oid and kind == 'blob' and int(size) > 0, f"invalid notice blob {name}")
        result[name] = blobs[end + 1:end + 1 + int(size)]
        offset = end + 2 + int(size)
    return result


def _normalize_member_name(name):
    while name.startswith('./'):
        name = name[2:]
    return '.' if name == '' else name


def _check_normalized_member_mode(member, name):
    check(member.uid == 0 and member.gid == 0 and member.uname == '' and member.gname == '',
          f"archive member {name} has non-normalized ownership ({member.uid}:{member.gid} {member.uname!r}:{member.gname!r})")
    mode = member.mode & 0o7777
    if member.isdir():
        check(mode == 0o755, f"archive directory {name} has mode {mode:04o}, expected 0755")
    elif member.issym():
        check(mode in (0o755, 0o777), f"archive symlink {name} has mode {mode:04o}, expected 0755 or 0777")
    elif member.isreg():
        expected = 0o755 if (mode & 0o111) else 0o644
        check(mode == expected, f"archive file {name} has mode {mode:04o}, expected {expected:04o}")


def check_archive_executables(path, required_executables):
    expected = set(required_executables)
    seen = set()
    seen_members = set()
    with tarfile.open(path, 'r|gz') as archive:
        for member in archive:
            name = _normalize_member_name(member.name)
            check(name not in seen_members, f"duplicate archive member: {name}")
            seen_members.add(name)
            _check_normalized_member_mode(member, name)
            if name in expected:
                check(member.isreg() and (member.mode & 0o100) != 0,
                      f"required executable {name} must be an executable regular file in archive")
                seen.add(name)
    check(seen == expected,
          f"archive missing required executables: {', '.join(sorted(expected - seen))}")


def check_notices(path, notices, *, seed=False, required_executables=()):
    seen = set()
    seen_members = set()
    expected_execs = set(required_executables)
    seen_execs = set()
    with tarfile.open(path, 'r|gz') as archive:
        for member in archive:
            name = _normalize_member_name(member.name)
            check(name not in seen_members, f"duplicate archive member: {name}")
            seen_members.add(name)
            check(member.offset_data + member.size <= MAX_HOST_EXPANDED_BYTES, "oversized archive")
            check(member.isdir() or member.isreg(), f"unexpected archive member: {name}")
            _check_normalized_member_mode(member, name)
            if name in expected_execs:
                check(member.isreg() and (member.mode & 0o100) != 0,
                      f"required executable {name} must be an executable regular file in archive")
                seen_execs.add(name)
            if name in notices:
                check(name not in seen and member.isreg() and member.size == len(notices[name])
                      and archive.extractfile(member).read() == notices[name], f"invalid notice {name}")
                seen.add(name)
            elif name.startswith('licenses/') or name == 'licenses':
                check(member.isdir(), f"unexpected notice {name}")
            else:
                check('..' not in Path(name).parts and not name.startswith('/'), f"unsafe member {name}")
    check(seen == notices.keys(), f"missing notices: {sorted(notices.keys() - seen)}")
    check(seen_execs == expected_execs,
          f"archive missing required executables: {', '.join(sorted(expected_execs - seen_execs))}")


def git_material(commit):
    check(re.fullmatch('[0-9a-f]{40}', commit), "expected a full source commit")

    def blob(path):
        return subprocess.check_output(['git', 'cat-file', 'blob', f'{commit}:{path}'], cwd=ROOT)

    roots = set()
    for path in ('compiler/hirsel.lock', 'compiler/hirsel-cli-args/hirsel.hdata'):
        start = (r'package:\s*"hirsel\.ai/git",\s*major:\s*1,' if path.endswith('.hdata') else
                 r'\("hirsel\.ai/git@1",\s*LockRow\(\s*kind:\s*Published\(\s*version:\s*"[^"]+",')
        pins = re.findall(start + r'\s*root:\s*"sha256:([a-f0-9]{64})"', blob(path).decode())
        check(len(pins) == 1, f"missing or ambiguous Git library in {path}")
        roots.add(pins[0])
    check(len(roots) == 1, "compiler Git roots differ")
    root, = roots
    shard = f'vendor/{root[:2]}/{root[2:]}'
    data = blob('core/' + shard)
    check(data[5:5 + data[4]] == b'hirsel.ai/git', "wrong vendored Git package")
    return dict(root=root, path='core-packages/' + shard, sha256=hashlib.sha256(data).hexdigest())


def hosts(tag, commit, directory, sums, qualified):
    """Host entries for `qualified` ({host: archive digest}) and the asset names they use."""
    plan = query("qualified-hosts", tag=tag, sums=sums, qualified=qualified)
    product = release_product()
    notices = archive_notices(commit)
    expected = {name: hashlib.sha256(body).hexdigest() for name, body in notices.items()}
    if tag_class(tag) == "canary":
        git = git_material(commit)
        expected[git["path"]] = git["sha256"]
    for entry in plan["hosts"]:
        entry.update(query("archive-targets", directory=directory, tag=tag, commit=commit,
                           path=entry["name"], digest=entry["sha256"], notices=expected,
                           **inventory_inputs(product, entry["host"])))
        companion = f"hirsel-fixtures-{tag}-{entry['host']}.tar.gz"
        if companion in sums:
            check(sha(directory / companion) == sums[companion], f"changed fixture {companion}")
            check_notices(directory / companion, notices)
    return plan["hosts"], set(plan["used"])


@lru_cache(maxsize=256)
def tag_fields(tag):
    return query("tag-fields", tag=tag)


def prerelease(tag):
    return tag_class(tag) != "stable"


def tag_class(tag):
    return tag_fields(tag)["class"]


def rolling_instant(tag):
    instant = tag_fields(tag)["instant"]
    check(instant is not None, f"{tag} is not a rolling tag")
    return instant


def candidate_published_at(tag):
    return tag_fields(tag)["instant"] or CANDIDATE_PUBLISHED_AT


def payload(tag, commit, published_at, sums_sha256, host_entries):
    kind = tag_class(tag)
    return dict(schema=3, tag=tag, commit=commit, published_at=published_at, sums_sha256=sums_sha256,
                hosts=host_entries, **{"class": kind})


def encode(record):
    return json.dumps(record, sort_keys=True, separators=(",", ":")).encode()
