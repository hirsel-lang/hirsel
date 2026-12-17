"""Reuse deterministic TAR fragments inside one gzip stream."""
from collections import deque
from concurrent.futures import ThreadPoolExecutor
import hashlib
from operator import attrgetter
import os
from pathlib import Path
import shutil
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from release_queue import read_json, sync_directory, write_json
from release_record import MAX_HOST_EXPANDED_BYTES, check, sha

END = bytes(1024)
STABLE = ("bin", "lib", "link")
GZIP_HEADER = bytes.fromhex("1f8b08000000000000ff")
DEFLATE_END = bytes.fromhex("0300")
TAR_ENV = {key: value for key, value in os.environ.items() if key != "TAR_OPTIONS"}
TAR_ENV["LC_ALL"] = "C"


def tar_command(prefix, output, *source, tar_format="gnu"):
    return ["tar", "--format=" + tar_format, "--sort=name", "--blocking-factor=1",
            "--owner=0", "--group=0", "--numeric-owner", "--mtime=@0",
            "--hard-dereference", "-cf", output, "-C", prefix, *source]


def fragment(prefix, raw, names, *, recurse=True):
    options = [] if recurse else ["--no-recursion"]
    subprocess.run(tar_command(prefix, raw, *options, "--", *names), env=TAR_ENV, check=True)
    with raw.open("r+b") as stream:
        end = stream.seek(-len(END), os.SEEK_END)
        check(stream.read() == END, "fragment lacks the canonical TAR end marker")
        stream.truncate(end)


def final_chunks(stream, *, last=True):
    """Hold back the TAR end marker until the last fragment."""
    tail = b""
    while chunk := stream.read(8 << 20):
        data = tail + chunk
        if len(data) > len(END):
            yield memoryview(data)[:-len(END)]
        tail = data[-len(END):]
    check(tail == END, "fragment lacks the canonical TAR end marker")
    if last:
        yield END


def deflate(chunks, output):
    # SYNC_FLUSH leaves a byte-aligned nonfinal block. The following fragment
    # starts with an empty compression dictionary and needs no previous bytes.
    compressor = zlib.compressobj(6, zlib.DEFLATED, -15)
    for chunk in chunks:
        output.write(compressor.compress(chunk))
    output.write(compressor.flush(zlib.Z_SYNC_FLUSH))


def payload(prefix, names, directory):
    # Object names are content hashes. Put similar objects together so
    # DEFLATE can reuse type and instruction sequences across files.
    def key(entry):
        if entry.is_file(follow_symlinks=False):
            with open(entry.path, "rb") as source:
                return source.read(1024), entry.name
        return b"", entry.name

    def visit(name, listing):
        if name == "./core-packages/prepared/objects":
            listing = objects
        listing.write(os.fsencode(name) + b"\0")
        path = prefix / name
        if not path.is_symlink() and path.is_dir():
            with os.scandir(path) as entries:
                order = key if listing is objects else attrgetter("name")
                for entry in sorted(entries, key=order):
                    visit(name + "/" + entry.name, listing)

    # USTAR splits an object's directory and basename across one header.
    # GNU LongLink would add two blocks per object. Keep GNU headers for
    # the rest of the kit, whose paths can exceed USTAR's prefix limit.
    ordinary, prepared = directory / "files", directory / "objects"
    with ordinary.open("wb") as files, prepared.open("wb") as objects:
        for name in names:
            visit("./" + name, files)
    listings = [path for path in (ordinary, prepared) if path.stat().st_size]
    for listing in listings:
        command = tar_command(prefix, "-", "--no-recursion", "--null", "-T", listing,
                              tar_format="ustar" if listing == prepared else "gnu")
        with subprocess.Popen(command, env=TAR_ENV, stdout=subprocess.PIPE) as tar:
            yield from final_chunks(tar.stdout, last=listing == listings[-1])
            if status := tar.wait():
                raise subprocess.CalledProcessError(status, command)


def compressed_block(data):
    compressor = zlib.compressobj(8, zlib.DEFLATED, -15)
    return compressor.compress(data) + compressor.flush(zlib.Z_SYNC_FLUSH)


def stream_payload(chunks, output):
    # Keep one gzip stream, with a bounded queue of independently compressed
    # blocks. Drain in input order regardless of which worker finishes first.
    pending = deque()
    with ThreadPoolExecutor(max_workers=4) as pool:
        for chunk in chunks:
            pending.append(pool.submit(compressed_block, chunk))
            if len(pending) == 8:
                output.write(pending.popleft().result())
        for block in pending:
            output.write(block.result())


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
            check(self.size <= MAX_HOST_EXPANDED_BYTES, "expanded host archive exceeds byte limit")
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
    if cache is not None:
        cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    entries = {entry.name for entry in prefix.iterdir()}
    stable = entries.intersection(STABLE)
    with TemporaryDirectory(prefix="members-", dir=cache) as temporary, destination.open("wb") as output:
        raw = Path(temporary) / "raw.tar"
        member = Path(temporary) / "compressed"
        archive = Archive(output)
        fragment(prefix, raw, ["."], recurse=False)
        deflate(archive.count([raw.read_bytes()]), output)
        for name in sorted(stable):
            fragment(prefix, raw, ["./" + name])
            if cache is None:
                with raw.open("rb") as source:
                    deflate(archive.count(iter(lambda: source.read(1 << 20), b"")), output)
            else:
                archive.add_cached(raw, cache, target, member)
        if remaining := sorted(entries.difference(stable)):
            stream_payload(archive.count(payload(prefix, remaining, Path(temporary))), output)
        else:
            deflate(archive.count([END]), output)
        return archive.finish()
