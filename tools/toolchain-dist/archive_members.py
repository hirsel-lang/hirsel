"""Reuse deterministic TAR fragments inside one gzip stream."""
import hashlib
import os
from pathlib import Path
import shutil
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from release_queue import read_json, sync_directory, write_json
from release_record import check, sha

END = bytes(1024)
STABLE = ("bin", "lib", "link")
GZIP_HEADER = bytes.fromhex("1f8b08000000000000ff")
DEFLATE_END = bytes.fromhex("0300")
TAR_ENV = {key: value for key, value in os.environ.items() if key != "TAR_OPTIONS"}
TAR_ENV["LC_ALL"] = "C"


def tar_command(prefix, output, names, *, recurse=True):
    options = [] if recurse else ["--no-recursion"]
    return ["tar", "--format=gnu", "--sort=name", "--blocking-factor=1",
            "--owner=0", "--group=0", "--numeric-owner", "--mtime=@0",
            "--hard-dereference", *options, "-cf", output, "-C", prefix, "--", *names]


def fragment(prefix, raw, names, *, recurse=True):
    subprocess.run(tar_command(prefix, raw, names, recurse=recurse), env=TAR_ENV, check=True)
    with raw.open("r+b") as stream:
        end = stream.seek(-len(END), os.SEEK_END)
        check(stream.read() == END, "fragment lacks the canonical TAR end marker")
        stream.truncate(end)


def final_chunks(stream):
    tail = b""
    while chunk := stream.read(1 << 20):
        tail = (tail + chunk[-len(END):])[-len(END):]
        yield chunk
    check(tail == END, "fragment lacks the canonical TAR end marker")


def deflate(chunks, output):
    # SYNC_FLUSH leaves a byte-aligned nonfinal block. The following fragment
    # starts with an empty compression dictionary and needs no previous bytes.
    compressor = zlib.compressobj(6, zlib.DEFLATED, -15)
    for chunk in chunks:
        output.write(compressor.compress(chunk))
    output.write(compressor.flush(zlib.Z_SYNC_FLUSH))


class Archive:
    def __init__(self, output):
        self.output = output
        self.checksum = 0
        self.size = 0
        self.stats = {"compressed_bytes": 0, "reused_bytes": 0}
        output.write(GZIP_HEADER)

    def count(self, chunks):
        for chunk in chunks:
            self.checksum = zlib.crc32(chunk, self.checksum)
            self.size += len(chunk)
            yield chunk

    def add_cached(self, raw, cache, target, member):
        digest = hashlib.sha256()
        with raw.open("rb") as source:
            for chunk in self.count(iter(lambda: source.read(1 << 20), b"")):
                digest.update(chunk)
        version = f"{zlib.ZLIB_RUNTIME_VERSION}:raw-deflate-6-sync-flush-v1"
        key = hashlib.sha256(f"{target}\n{version}\n{digest.hexdigest()}".encode()).hexdigest()
        receipt = cache / f"{key}.json"
        if known := read_json(receipt):
            checksum = known["compressed_sha256"]
            path = cache / (checksum + ".deflate")
            check(sha(path) == checksum, f"cached archive fragment {checksum} has changed")
            self.stats["reused_bytes"] += path.stat().st_size
        else:
            with member.open("wb") as stream, raw.open("rb") as source:
                deflate(iter(lambda: source.read(1 << 20), b""), stream)
                stream.flush()
                os.fsync(stream.fileno())
            checksum = sha(member)
            path = cache / (checksum + ".deflate")
            try:
                os.link(member, path)
                sync_directory(cache)
            except FileExistsError:
                check(sha(path) == checksum, f"cached archive fragment {checksum} has changed")
            write_json(receipt, {"compressed_sha256": checksum})
            self.stats["compressed_bytes"] += path.stat().st_size
            member.unlink()
        with path.open("rb") as source:
            shutil.copyfileobj(source, self.output, length=1 << 20)

    def finish(self):
        self.output.write(DEFLATE_END + struct.pack("<II", self.checksum, self.size & 0xFFFFFFFF))
        return self.stats


def pack(prefix, destination, cache, target):
    """Reuse a fragment only when its exact canonical TAR bytes match the cache key."""
    cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    entries = {entry.name for entry in prefix.iterdir()}
    with TemporaryDirectory(prefix="members-", dir=cache) as temporary, destination.open("wb") as output:
        raw = Path(temporary) / "raw.tar"
        member = Path(temporary) / "compressed"
        archive = Archive(output)
        fragment(prefix, raw, ["."], recurse=False)
        deflate(archive.count([raw.read_bytes()]), output)
        for name in sorted(entries.intersection(STABLE)):
            fragment(prefix, raw, ["./" + name])
            archive.add_cached(raw, cache, target, member)
        if remaining := sorted(entries.difference(STABLE)):
            # The last tar already includes the end marker. Stream the large,
            # uncached payload once, without spooling a second unpacked kit.
            command = tar_command(prefix, "-", ["./" + name for name in remaining])
            with subprocess.Popen(command, env=TAR_ENV, stdout=subprocess.PIPE) as tar:
                deflate(archive.count(final_chunks(tar.stdout)), output)
                if status := tar.wait():
                    raise subprocess.CalledProcessError(status, command)
        else:
            deflate(archive.count([END]), output)
        return archive.finish()
