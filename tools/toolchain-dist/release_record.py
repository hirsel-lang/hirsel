"""Build a release record payload from a sealed asset directory.

The candidate that CI qualifies and the record the signing host signs both
come from this producer, so the two differ only in `published_at`. A rolling
candidate already carries the instant its tag binds, so it equals the record.
"""
from datetime import datetime, timezone
import gzip
import hashlib
import json
import os
import re
import tarfile
from hcfg import host_inventory, release_product, query

DOCS_MAX_ENTRY_BYTES = 16 * 1024 * 1024
DOCS_PREFIX = 'share/hirsel/docs'
HOST_INVENTORY = 'hirsel-host.json'

# Keep the release producer within the signed catalog's admission bounds.
MAX_HOST_ARCHIVE_BYTES = 2 << 30
MAX_HOST_EXPANDED_BYTES = 8 << 30
MAX_HOST_MEMBERS = 500_000
MAX_HOST_MEMBER_BYTES = 1 << 30
MAX_HOST_HEADER_BYTES = 1 << 20
MAX_HOST_PATH_BYTES = 64 << 20

HEX = r"[0-9a-f]{64}"
TAG = r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?(?:\+[A-Za-z0-9.-]+)?"
# Every host binds both helpers. The bootstrap installs the launcher.
ROLES = (("worker", "hirsel-install"), ("launcher", "hirsel-launcher"))
# A tagged candidate has no publication time. Signing replaces this value.
CANDIDATE_PUBLISHED_AT = 1
# The builder fixes a rolling tag, and with it the record's publication instant, before building.
ROLLING = r"v[0-9]+\.[0-9]+\.[0-9]+-(canary|nightly)\.([0-9]{14})\.g([0-9a-f]{7})"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def unique(fields):
    result = {}
    for key, value in fields:
        check(key not in result, f"duplicate field {key}")
        result[key] = value
    return result


def decode(data):
    return json.loads(data, object_pairs_hook=unique)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def checksums(body):
    """Parse a sealed SHA256SUMS inventory into {name: digest}."""
    check(len(body) <= 1 << 20 and body.endswith(b"\n"), "invalid checksum inventory")
    sums = {}
    for line in body.decode("ascii").splitlines():
        match = re.fullmatch(rf"({HEX}) [ *]([A-Za-z0-9.+_-]+)", line)
        check(match and match[2] not in sums, "invalid checksum row")
        sums[match[2]] = match[1]
    return sums


class HostMember(tarfile.TarInfo):
    @classmethod
    def fromtarfile(cls, archive):
        # TarFile.next otherwise accepts an invalid header after a valid one as EOF.
        try:
            return super().fromtarfile(archive)
        except tarfile.InvalidHeaderError as error:
            raise ValueError(f"invalid host tar header: {error}") from error


class HostStream:
    """Bound tarfile's header reads before it allocates extended records."""

    def __init__(self, source):
        self.source = source
        self.end = MAX_HOST_HEADER_BYTES

    def read(self, size):
        limit = min(self.end, MAX_HOST_EXPANDED_BYTES)
        remaining = limit - self.source.tell()
        data = self.source.read(min(size, max(1, remaining)))
        check(self.source.tell() <= MAX_HOST_EXPANDED_BYTES, "expanded host archive exceeds byte limit")
        check(self.source.tell() <= self.end, "host archive headers exceed byte limit")
        return data

    def members(self, bundle):
        count = paths = 0
        while entry := bundle.next():
            bundle.members.clear()
            count += 1
            check(count <= MAX_HOST_MEMBERS, "host archive exceeds member count limit")
            check(0 <= entry.size <= MAX_HOST_MEMBER_BYTES, f"host member exceeds byte limit: {entry.name}")
            check(entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE) or ((entry.isdir() or entry.issym()) and not entry.size),
                  f"unsupported host member: {entry.name}")
            name = entry.name.removeprefix("./")
            parts = name.split("/")
            check((name == "." and entry.isdir()) or (not {"", ".", ".."}.intersection(parts)
                  and parts[0].lower() not in (".install", "install-receipt.json")),
                  f"invalid host path: {entry.name}")
            for path in (entry.name, entry.linkname):
                raw = path.encode()
                parts = raw.split(b"/")
                check(len(parts) <= 128 and len(raw) <= 4095 and all(len(p) <= 255 for p in parts),
                      f"host path exceeds limit: {path}")
            paths += len(name.encode()) + len(entry.linkname.encode())
            check(paths <= MAX_HOST_PATH_BYTES, "host inventory paths exceed byte limit")
            self.end = bundle.offset + MAX_HOST_HEADER_BYTES
            yield entry
        self.end = MAX_HOST_EXPANDED_BYTES
        check(bundle.fileobj.tell() == bundle.offset + 512, "missing host tar end marker")
        padding = 0
        while block := bundle.fileobj.read(1 << 16):
            check(not block.strip(b"\0"), "data after host tar end marker")
            padding += len(block)
        check(padding >= 512 and padding % 512 == 0, "truncated host tar end marker")


def host_members(archive):
    with archive.open("rb") as source, gzip.GzipFile(fileobj=source, mode="rb") as decoded:
        check(os.fstat(source.fileno()).st_size <= MAX_HOST_ARCHIVE_BYTES, "compressed host archive exceeds byte limit")
        stream = HostStream(decoded)
        with tarfile.open(fileobj=stream, mode="r|", bufsize=1 << 16, tarinfo=HostMember) as bundle:
            for entry in stream.members(bundle):
                yield bundle, entry


def targets(archive, tag, commit, host):
    files = {}
    docs = {}
    docs_sidecar = {}
    manifest = None
    link = f"link/{host}.json"
    product = release_product()
    pack, = product["host_payload"]["serving-pack"]
    identities = {}
    for bundle, entry in host_members(archive):
        name = entry.name.removeprefix("./")
        in_docs = name == DOCS_PREFIX or name.startswith(DOCS_PREFIX + "/")
        if entry.isfile():
            check(name not in files, f"duplicate archive member {name}")
            files[name] = entry.mode
            if in_docs:
                check(entry.size <= DOCS_MAX_ENTRY_BYTES, f"oversized {name}")
                with bundle.extractfile(entry) as stream:
                    if name == f"{DOCS_PREFIX}/manifest.v1":
                        raw = stream.read()
                        manifest = raw.decode()
                        digest = hashlib.sha256(raw).hexdigest()
                    else:
                        digest = hashlib.file_digest(stream, "sha256").hexdigest()
                    docs_sidecar[name] = dict(size=entry.size, sha256=digest)
            elif name in ("hirsel-core-toolchain.json", "hirsel-build.json", HOST_INVENTORY, link):
                check(entry.size <= 4 << 20, f"oversized {name}")
                body = bundle.extractfile(entry).read()
                docs[name] = decode(body)
                if entry.mode & 0o100:
                    identities[name] = hashlib.sha256(body).digest()
            elif entry.mode & 0o100:
                with bundle.extractfile(entry) as stream:
                    identities[name] = hashlib.file_digest(stream, "sha256").digest()
        elif in_docs and not entry.isdir():
            raise ValueError(f"{name}: docs sidecar member must be a regular file or directory")
    build = docs["hirsel-build.json"]
    check(build["commit"] == commit and build["patch_sha256"] == hashlib.sha256(b"").hexdigest(),
          "archive was built from a different source")
    check(build.get("version") == tag.removeprefix("v"), "archive stamps a different version")
    runtimes = docs["hirsel-core-toolchain.json"]["runtimes"]
    check(all(row["path"] in files for row in runtimes), "registered runtime absent from archive")
    registration = docs["hirsel-core-toolchain.json"]
    links = registration.get("links", {})
    check(host in links or "linux_floor" in product["hosts"][host], "missing registered link path")
    check(host not in links or (links[host] == link and link in docs), "invalid registered link path")
    check(link not in files or host in links, "unregistered link recipe")
    recipe = docs[link] if host in links else None
    check(docs[HOST_INVENTORY] == host_inventory(product, host, files, registration, recipe),
          "archive differs from its declared host inventory")
    assembly = docs[HOST_INVENTORY]["roles"]["assembly"]
    check(identities["hirsel"] != identities.get("bin/ld.lld")
          and all(identities[pack] != identities[path] for path in assembly if path in identities),
          "invalid or overlapping host assembly payload")
    query("docs", files=docs_sidecar, build=build, tag=tag, compiler=identities["hirsel"].hex(), manifest=manifest)
    return sorted({row["target"] for row in runtimes})


def hosts(tag, commit, directory, sums, qualified):
    """Host entries for `qualified` ({host: archive digest}) and the asset names they use."""
    entries = []
    used = set()
    for host, digest in qualified.items():
        name = f"hirsel-{tag}-{host}.tar.gz"
        check(sums[name] == digest, f"{host} qualification digest differs from archive")
        archive = directory / name
        assets = []
        used.update([name, f"hirsel-fixtures-{tag}-{host}.tar.gz"])
        for role, prefix in ROLES:
            helper = f"{prefix}-{host}"
            check(helper in sums, f"missing qualified {role} {helper}")
            assets.append(dict(role=role, host=host, name=helper, sha256=sums[helper]))
            used.add(helper)
        entries.append(dict(host=host, name=name, size=archive.stat().st_size, sha256=digest,
                            targets=targets(archive, tag, commit, host), assets=assets))
    return sorted(entries, key=lambda h: h["host"]), used


def prerelease(tag):
    return "-" in tag.split("+")[0]


def tag_class(tag):
    first = tag.split("+")[0].partition("-")[2].split(".")[0]
    if first in ("canary", "nightly"):
        check(re.fullmatch(ROLLING, tag), f"malformed rolling tag {tag}")
        return first
    return "pre" if prerelease(tag) else "stable"


def rolling_instant(tag):
    """The publication instant a rolling tag binds, as seconds since the epoch."""
    match = re.fullmatch(ROLLING, tag)
    check(match, f"{tag} is not a rolling tag")
    return int(datetime.strptime(match[2], "%Y%m%d%H%M%S").replace(tzinfo=timezone.utc).timestamp())


def candidate_published_at(tag):
    return rolling_instant(tag) if tag_class(tag) in ("canary", "nightly") else CANDIDATE_PUBLISHED_AT


def payload(tag, commit, published_at, sums_sha256, host_entries):
    kind = tag_class(tag)
    return dict(schema=3, tag=tag, commit=commit, published_at=published_at, sums_sha256=sums_sha256,
                hosts=host_entries, **{"class": kind})


def encode(record):
    return json.dumps(record, sort_keys=True, separators=(",", ":")).encode()
