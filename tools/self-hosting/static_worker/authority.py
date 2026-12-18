"""Private static PIE supervisor. Only linker stdout arrives on stdin."""

import ctypes
import fcntl
import hashlib
import os
import resource
import select
import signal
import stat
import struct
import sys
from contextlib import contextmanager, nullcontext
from pathlib import Path


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def log(*args):
    print(*args, file=sys.stderr, flush=True)


def readall(fd, n):
    b = bytearray()
    while len(b) < n:
        x = os.read(fd, min(n - len(b), 65536))
        require(x, "truncated frame")
        b.extend(x)
    return bytes(b)


def writeall(fd, data):
    while data:
        n = os.write(fd, data)
        require(n > 0, "write")
        data = data[n:]


def packet(fd):
    b = os.read(fd, 4096)
    require(b == b"HLLVMRD1", ("marker", b[:64]))
    require(os.read(fd, 4096) == b"", "extra stderr")


C = ctypes.CDLL(None, use_errno=True)


def sc(n, *args):
    rc = C.syscall(n, *args)
    if rc < 0:
        raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()), str(n))
    return rc


def status(proc):
    return dict(line.split(":", 1) for line in (proc / "status").read_text().splitlines())


def limits(proc, filters):
    d = status(proc)
    for k in ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"):
        require(int(d[k], 16) == 0, k)
    for k, v in [
        ("NoNewPrivs", 1),
        ("Threads", 1),
        ("Seccomp", 2),
        ("Seccomp_filters", filters),
        ("TracerPid", 0),
    ]:
        require(int(d[k]) == v, (k, d[k], v))
    for k, v in [("Uid", os.getuid()), ("Gid", os.getgid())]:
        require(list(map(int, d[k].split())) == [v] * 4, k)
    require(d["State"].strip()[0] not in "ZX", "dead")


def membership(pid):
    (line,) = Path(f"/proc/{pid}/cgroup").read_text().splitlines()
    if not line.startswith("0::/"):
        raise RuntimeError("cgroup v2 required")
    return Path("/sys/fs/cgroup") / line[4:]


NORMAL, DENY_SEAL, LOST, FAULT, PAIR = 0, 1, 3, 4, 5
MEMORY = 512 * 1024 * 1024


def check_limits(path, capacity, current):
    for k, v in [
        ("pids.max", capacity),
        ("pids.current", current),
        ("memory.max", MEMORY),
        ("memory.swap.max", 0),
    ]:
        require(int((path / k).read_text()) == v, (path, k, v))
    require(
        not any(
            int(x.split()[1])
            for x in (path / "memory.events").read_text().splitlines()
            if x.split()[0].startswith("oom")
        ),
        "oom",
    )


def check_job():
    global parent, authority, group, inherited
    require(os.uname().machine == "x86_64" and struct.calcsize("P") == 8, "Linux x86-64 required")
    parent = os.getpid()
    authority = membership("self")
    group = authority.parent
    inherited = int(status(Path("/proc/self"))["Seccomp_filters"])
    require(
        authority.name == "authority"
        and group.parent == Path("/sys/fs/cgroup/system.slice")
        and group.name.endswith(".service")
        and group.stat().st_uid == os.getuid(),
        "delegation",
    )
    require(61184 <= os.getuid() == os.getgid() <= 65519 and parent != 1, "dynamic UID")
    require(inherited > 0, "service seccomp")
    limits(Path("/proc/self"), inherited)
    check_limits(group, 3, 1)
    (group / "cgroup.subtree_control").write_text("+memory +pids")
    require(
        {"pids", "memory"} <= set((group / "cgroup.subtree_control").read_text().split()),
        "controllers",
    )
    require((authority / "cgroup.procs").read_text().split() == [str(parent)], "supervisor")
    require(sc(444, 0, 0, 1) >= 6, "landlock ABI")
    require(sc(135, ctypes.c_ulong(0xFFFFFFFF)) & 0x400000 == 0, "READ_IMPLIES_EXEC")
    require(sc(157, 4, 0, 0, 0, 0) == sc(157, 3, 0, 0, 0, 0) == 0, "dumpable")
    (mp,) = [l for l in Path("/proc/self/mountinfo").read_text().splitlines() if " /private " in l]
    require(" - tmpfs " in mp and "noexec" not in mp and "nosuid" in mp and "nodev" in mp, mp)
    require(not os.listdir("/private") and os.sysconf("SC_PAGE_SIZE") == 4096, "private tmpfs")
    os.mkdir("/private/held", 0o700)
    log(
        "isolated supervisor",
        parent,
        authority,
        "dedicated uid",
        os.getuid(),
        "filters",
        inherited,
        mp,
    )


def inspect_slot(leaf, pid):
    require(membership(pid) == leaf and leaf != authority and pid != 1, "worker identity")
    require((leaf / "cgroup.procs").read_text().split() == [str(pid)], "non-exclusive leaf")
    require(not any(k.is_dir() for k in leaf.iterdir()), "not a leaf")
    check_limits(leaf, 1, 1)


@contextmanager
def slot(serial):
    leaf = group / f"worker-{int(serial)}"
    leaf.mkdir()
    try:
        for name, value in [
            ("pids.max", 1),
            ("memory.max", MEMORY),
            ("memory.swap.max", 0),
            ("memory.oom.group", 1),
            ("cgroup.max.descendants", 0),
        ]:
            (leaf / name).write_text(str(value))
        check_limits(leaf, 1, 0)
        yield leaf
        check_limits(leaf, 1, 0)
        log("empty leaf", leaf.name, "peak", (leaf / "memory.peak").read_text().strip())
    finally:
        leaf.rmdir()


def spawn(leaf):
    # CPython is single-threaded here. Retain the GIL across the fork-like clone.
    require(len(os.listdir("/proc/self/task")) == 1, "threaded supervisor")
    fd = os.open(leaf, os.O_DIRECTORY | os.O_CLOEXEC | os.O_RDONLY)
    try:
        # clone_args.flags = CLONE_INTO_CGROUP, exit_signal = SIGCHLD.
        args = (ctypes.c_uint64 * 11)(1 << 33, 0, 0, 0, signal.SIGCHLD, 0, 0, 0, 0, 0, fd)
        clone = ctypes.PyDLL(None, use_errno=True).syscall
        before = ctypes.pythonapi.PyOS_BeforeFork
        after = ctypes.pythonapi.PyOS_AfterFork_Parent
        child = ctypes.pythonapi.PyOS_AfterFork_Child
        before.restype = after.restype = child.restype = None
        before()
        pid = clone(435, ctypes.byref(args), ctypes.sizeof(args))
        err = ctypes.get_errno()
        if pid == 0:
            child()
        else:
            after()
        if pid < 0:
            raise OSError(err, "clone3(CLONE_INTO_CGROUP)")
        return pid
    finally:
        os.close(fd)


@contextmanager
def counter(stage):
    # perf_event_attr v0, PERF_COUNT_HW_INSTRUCTIONS. Read enabled/running
    # times to reject multiplexing. No inherited counting, kernel or hypervisor.
    attrs = struct.pack("<IIQQQQQ16x", 0, 64, 1, 0, 0, 3, (1 << 5) | (1 << 6))
    fd = sc(298, attrs, 0, -1, -1, 8)
    try:
        require(not os.get_inheritable(fd), "inheritable counter")
        yield
        count, enabled, running = struct.unpack("<QQQ", os.read(fd, 24))
        require(
            count > 0 and enabled == running > 0,
            ("invalid counter", stage, count, enabled, running),
        )
        log("instructions:u", stage, count)
    finally:
        os.close(fd)


def elf(fd, size):
    def get(off, n):
        require(0 <= off <= off + n <= size and n <= 65536, "ELF bounds")
        return os.pread(fd, n, off)

    def row(off, fmt):
        return struct.unpack("<" + fmt, get(off, struct.calcsize("<" + fmt)))

    require(get(0, 7) == b"\x7fELF\x02\x01\x01", "ELF")
    typ, arch, ver, entry, po, so, _flags, eh, ps, pn, ss, sn, _ = row(16, "HHIQQQIHHHHHH")
    require((typ, arch, ver, eh, ps, ss) == (3, 62, 1, 64, 56, 64) and pn and sn, "ELF header")
    loads, relro, tags = [], [], set()
    for i in range(pn):
        k, perm, pos, va, _pa, n, m, a = row(po + i * ps, "IIQQQQQQ")
        require(pos + n <= size and n <= m and k != 3 and (perm & 3) != 3, "segment")
        tags.add(k)
        if k == 1:
            require(
                perm in (4, 5, 6) and a >= 4096 and not a & (a - 1) and va % a == pos % a, "LOAD"
            )
            loads.append((va, perm, pos, n, m))
        if k == 0x6474E552:
            require(m > 0 and (va + m) % 4096 == 0 and 0 <= m - n < 4096, "RELRO padding")
            relro.append((va, 6, pos, n, m))
        if k == 0x6474E551:
            require(not perm & 1, "stack")
        if k == 2:
            for tag, val in struct.iter_unpack("<QQ", get(pos, n)):
                if not tag:
                    break
                require(
                    tag not in (1, 15, 22, 29, 0x6FFFFEFA, 0x6FFFFEFB, 0x7FFFFFFD, 0x7FFFFFFF),
                    "dynamic",
                )
    require({2, 0x6474E550, 0x6474E551, 0x6474E552} <= tags, "headers")
    require(len(relro) == 1 and loads.count(relro[0]) == 1, "dedicated RELRO load")
    require(
        sum(1 for va, perm, pos, n, m in loads if perm == 5 and va <= entry < va + n) == 1, "entry"
    )
    for i in range(sn):
        _, k, _, _, off, n, _, _, _, stride = row(so + i * ss, "IIQQQQIIQQ")
        require(k != 2 and (k == 8 or off + n <= size), "sections")
        if k not in (4, 9, 11):
            continue
        require(stride == {4: 24, 9: 16, 11: 24}[k] and not n % stride, "stride")
        for j in range(0, n, 2048 * stride):
            buf = get(off + j, min(n - j, 2048 * stride))
            for idx in range(0, len(buf), stride):
                if k == 11:
                    require(
                        j + idx == 0 or struct.unpack_from("<H", buf, idx + 6)[0] != 0, "undefined"
                    )
                else:
                    loc, r = struct.unpack_from("<QQ", buf, idx)
                    require(
                        r in (8, 37)
                        and any(p == 6 and v <= loc <= v + m - 8 for v, p, _, _, m in loads),
                        "relocation",
                    )
    log(
        "PT_LOAD",
        loads,
        "RELRO",
        relro,
        "file/memory",
        sum(l[3] for l in loads),
        sum(l[4] for l in loads),
    )
    return loads, relro[0]


def custody(ctrl, size, pin):
    require(0 < size < 256 * 1024 * 1024, "storage")
    w = os.open("/private/held", os.O_TMPFILE | os.O_EXCL | os.O_RDWR | os.O_CLOEXEC, 0o600)
    try:
        with count("stream-and-write"):
            h = hashlib.sha256()
            total = 0
            while b := os.read(0, 65536):
                total += len(b)
                require(total <= size, "long ELF")
                writeall(w, b)
                h.update(b)
            require(total == size and h.hexdigest() == pin, "producer stream")
        require(readall(ctrl, 8) == b"LINKED01", "link exit")
        with count("sync-and-reopen"):
            os.fsync(w)
            os.fchmod(w, 0o500)
            before = os.fstat(w)
            fd = os.open("/proc/self/fd/" + str(w), os.O_RDONLY | os.O_CLOEXEC)
    finally:
        os.close(w)
    with count("held-sha256"):
        st = os.fstat(fd)
        require(
            os.path.samestat(before, st)
            and st.st_size == size
            and st.st_nlink == 0
            and st.st_mode == stat.S_IFREG | 0o500
            and st.st_uid == os.getuid(),
            "identity",
        )
        require(not os.get_inheritable(fd) and (fcntl.fcntl(fd, fcntl.F_GETFL) & 3) == 0, "fd mode")
        try:
            os.open("/proc/self/fd/" + str(fd), os.O_WRONLY)
        except PermissionError:
            pass
        else:
            raise RuntimeError("writer")
        require(not os.listdir("/private/held"), "named image")
        h = hashlib.sha256()
        while b := os.read(fd, 65536):
            h.update(b)
        require(h.hexdigest() == pin and os.lseek(fd, 0, 0) == 0, "readback")
    with count("elf"):
        plan = elf(fd, size)
    log("pinned read-only after writer exclusion", st.st_dev, st.st_ino, size, pin)
    return fd, st, plan


def maps(proc, st, plan):
    loads, relro = plan
    rows = (proc / "maps").read_text()
    actual = []
    for line in rows.splitlines():
        span, flags, offset, dev, ino, *path = line.split()
        lo, hi = [int(x, 16) for x in span.split("-")]
        if int(ino):
            require(
                os.makedev(*(int(x, 16) for x in dev.split(":"))) == st.st_dev
                and int(ino) == st.st_ino
                and flags[-1] == "p",
                line,
            )
            actual.append((lo, hi, flags, int(offset, 16)))
        elif path:
            require(
                len(path) == 1
                and flags
                in {
                    "[heap]": ["rw-p"],
                    "[stack]": ["rw-p"],
                    "[vdso]": ["r-xp"],
                    "[vvar]": ["r--p"],
                    "[vvar_vclock]": ["r--p"],
                    "[vsyscall]": ["--xp"],
                }.get(path[0], []),
                line,
            )
        else:
            require(flags in ("rw-p", "r--p", "---p"), line)
    base = actual[0][0] - (loads[0][0] & ~4095)
    protected = []
    for load in loads:
        va, p, pos, n, _m = load
        begin = va & ~4095
        end = (va + n + 4095) & ~4095
        flags = "r--p" if load == relro else {4: "r--p", 5: "r-xp", 6: "rw-p"}[p]
        protected.append((base + begin, base + end, flags, pos & ~4095))
    require(actual == protected, (rows, protected))
    return rows


def filter_program(fail):
    # Native x86-64 subset of hirsel-compiler's worker filter, bootstrap only.
    ins = [(32, 0, 0, 4), (21, 1, 0, 0xC000003E), (6, 0, 0, 0x80000000), (32, 0, 0, 0)]
    allow = [
        0,
        1,
        3,
        5,
        8,
        9,
        10,
        11,
        12,
        13,
        14,
        15,
        19,
        20,
        24,
        28,
        39,
        59,
        60,
        63,
        79,
        89,
        96,
        97,
        98,
        102,
        104,
        107,
        108,
        110,
        131,
        158,
        186,
        202,
        204,
        218,
        228,
        231,
        262,
        273,
        318,
        334,
    ]
    if not fail:
        allow.append(317)
    for nr in allow:
        ins.extend([(21, 0, 1, nr), (6, 0, 0, 0x7FFF0000)])
    ins.extend(
        [(21, 0, 3, 302), (32, 0, 0, 16), (21, 0, 1, 0), (6, 0, 0, 0x7FFF0000), (6, 0, 0, 0x50001)]
    )
    buf = ctypes.create_string_buffer(b"".join(struct.pack("<HBBI", *v) for v in ins))
    return buf, struct.pack("@HP", len(ins), ctypes.addressof(buf))


def launch(fd, ins, out, err, argv, fail):
    for i, src in enumerate((ins, out, err)):
        os.dup2(src, i)
    for k, a, b in [
        (resource.RLIMIT_CPU, 10, 11),
        (resource.RLIMIT_CORE, 0, 0),
        (resource.RLIMIT_FSIZE, 67108865, 67108865),
        (resource.RLIMIT_DATA, 536870912, 536870912),
    ]:
        resource.setrlimit(k, (a, b))
    sc(157, 1, signal.SIGKILL, 0, 0, 0)  # PR_SET_PDEATHSIG
    require(os.getppid() == parent, "parent")
    sc(157, 38, 1, 0, 0, 0)
    # Landlock ABI 6 restricts filesystem access to reading and executing the held inode.
    rules = sc(444, struct.pack("<QQQ", 65535, 3, 3), 24, 0)
    sc(445, rules, 1, struct.pack("<Qi", 5, fd), 0)
    sc(446, rules, 0)
    sc(436, 3, 0xFFFFFFFF, 4)  # close_range(CLOSE_RANGE_CLOEXEC)
    signal.signal(signal.SIGPIPE, signal.SIG_DFL)
    _buf, prog = filter_program(fail)  # Keep the BPF buffer live through seccomp.
    path = "/proc/self/fd/" + str(fd)
    require(sc(317, 1, 0, prog) == 0, "launch filter")
    os.execve(path, argv, {})


def receive(reader, key):
    header = os.read(reader, 72)
    if not header:
        return b""
    header += readall(reader, 72 - len(header))
    (size,) = struct.unpack_from("<Q", header, 32)
    require(0 < size <= 1048576 and header[:32] == key, "object header")
    data = readall(reader, size)
    require(os.read(reader, 1) == b"" and hashlib.sha256(data).digest() == header[40:], "object")
    return header + data


def marker_cases():
    for pieces in [
        [],
        [b"HLLVMRD"],
        [b"HLLVM", b"RD1"],
        [b"HLLVMRD1x"],
        [b"HLLVMRD1", b"x"],
        [b"warn", b"HLLVMRD1"],
    ]:
        r, w = os.pipe2(os.O_CLOEXEC | os.O_DIRECT)
        for part in pieces:
            writeall(w, part)
        os.close(w)
        try:
            packet(r)
        except RuntimeError:
            pass
        else:
            raise RuntimeError("invalid marker accepted")
        finally:
            os.close(r)
    log("rejected absent, short, split, long, extra and earlier stderr without input")


@contextmanager
def process(image, serial, mode, header, key):
    with slot(serial) as leaf, worker(leaf, image, serial, mode, header, key) as state:
        yield state


@contextmanager
def worker(leaf, image, serial, mode, header, key):
    fd, st, plan = image
    require(os.path.samestat(os.fstat(fd), st), "custody")
    argv = [
        "indexed-worker-relro-law" if mode == FAULT else "indexed-worker",
        header.hex(),
        key.hex(),
    ]
    pipes = set()
    pid = None

    def pipe(extra=0):
        pair = os.pipe2(os.O_CLOEXEC | extra)
        pipes.update(pair)
        return pair

    def close(handle):
        pipes.remove(handle)
        os.close(handle)

    def reap():
        nonlocal pid
        got, result, usage = os.wait4(pid, 0)
        pid = None
        log(
            "reaped",
            serial,
            mode,
            got,
            os.waitstatus_to_exitcode(result),
            "maxrss KiB",
            usage.ru_maxrss,
        )
        return os.waitstatus_to_exitcode(result)

    try:
        ins, writer = pipe()
        reader, out = pipe()
        diag, err = pipe(os.O_DIRECT)
        pid = spawn(leaf)
        if pid == 0:
            try:
                launch(fd, ins, out, err, argv, mode == DENY_SEAL)
            except OSError as e:
                os._exit(128 + min(e.errno, 126))
            finally:
                os._exit(126)
        close(ins)
        close(out)
        close(err)
        proc = Path("/proc", str(pid))
        if mode == DENY_SEAL:
            require(os.read(diag, 4096) == b"" and os.read(reader, 1) == b"", "seal diagnostic")
            require(reap() == 64, "seal failure status")
            log("final seccomp denied, zero marker, zero stdin")
            yield None
            return
        packet(diag)
        close(diag)
        if mode == FAULT:
            ack = os.read(reader, 9)
            require(not os.read(reader, 1), "extra law data")
            status = reap()
            log("RELRO write law: no input; fault record", ack, "exit", status)
            require(
                ack == b"ACCERR01" and status == 73, "RELRO write did not fault with SEGV_ACCERR"
            )
            yield None
            return
        with count(f"live-{serial}"):
            limits(proc, inherited + 2)
            inspect_slot(leaf, pid)
            # Fields 50 and 51 bound envp without reading any environment bytes.
            fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
            require(int(fields[47]) == int(fields[48]) > 0, "nonempty envp")
            require(
                (proc / "cmdline").read_bytes() == b"".join(x.encode() + b"\0" for x in argv),
                "env/args",
            )
            require(os.path.samestat(os.stat(proc / "exe"), st), "exe inode")
            require(sorted(os.listdir(proc / "fd")) == ["0", "1"], "extra fd")
            for n, end in [("0", writer), ("1", reader)]:
                require(os.path.samestat(os.stat(proc / "fd" / n), os.fstat(end)), "pipe identity")
            rows = maps(proc, st, plan)
            if mode == PAIR:
                log(
                    "checked HLLVMRD1+EOF, one thread, two additional filters, empty env, only 0/1",
                    rows,
                )
            require(not select.select([reader], [], [], 0)[0], "early output")
            require(
                os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None, "early exit"
            )
        yield pid, writer, reader, close, reap
    finally:
        for handle in list(pipes):
            close(handle)
        if pid:
            reap()


def cancel(state, image):
    pid, writer, reader, close, reap = state
    close(writer)
    require(not os.read(reader, 1), "delivery on cancellation")
    result = os.waitid(os.P_PID, pid, os.WEXITED | os.WNOWAIT)
    require(
        result.si_status == 65 and os.path.samestat(image[1], os.fstat(image[0])), "deferred reap"
    )
    require(reap() == 65, "cancelled status")


def one(image, serial, mode, header, key, data):
    if mode == PAIR:
        with process(image, serial, mode, header, key) as first:
            with process(image, 100 + serial, mode, header, key) as second:
                check_limits(group, 3, 3)
                leaves = [membership(pid) for pid in (first[0], second[0])]
                require(leaves[0] != leaves[1], "shared cgroup")
                for pid, leaf in zip((first[0], second[0]), leaves):
                    inspect_slot(leaf, pid)
                    log(
                        "worker",
                        pid,
                        "leaf",
                        leaf,
                        "members",
                        (leaf / "cgroup.procs").read_text().split(),
                    )
                cancel(second, image)
            cancel(first, image)
        log("two real workers in distinct leaves; no input, both reaped")
        return 65, b""
    with process(image, serial, mode, header, key) as state:
        if mode == DENY_SEAL:
            return 64, b""
        if mode == FAULT:
            return 73, b""
        pid, writer, reader, close, reap = state
        if mode == LOST:
            close(reader)
        writeall(writer, data)
        close(writer)
        reply = b"" if mode == LOST else receive(reader, key)
        rc = reap()
        require(bool(reply) == (rc == 0), "output/exit mismatch")
        return rc, reply


def main():
    signal.signal(signal.SIGALRM, lambda *_: os._exit(124))
    signal.alarm(300)
    global count
    require(len(sys.argv) == 4 and sys.argv[3] in ("measure", "law"), "arguments")
    count = counter if sys.argv[3] == "measure" else lambda _: nullcontext()
    check_job()
    marker_cases()
    ctrl = os.open("/control", os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
    require(stat.S_ISFIFO(os.fstat(ctrl).st_mode), "control")
    image = custody(ctrl, int(sys.argv[1]), sys.argv[2])
    try:
        writeall(1, b"PINNED01")
        for serial in range(1, 65):
            signal.alarm(300)
            n, mode = struct.unpack("<IB", readall(ctrl, 5))
            if serial <= 3:
                require(mode == (DENY_SEAL, FAULT, PAIR)[serial - 1], "missing startup law")
            elif n == mode == 0:
                break
            else:
                require(mode in (NORMAL, LOST), "request mode")
            require(0 < n <= 104 + 256 + 1024 * 40, "frame")
            header, key = readall(ctrl, 32), readall(ctrl, 32)
            data = readall(ctrl, n)
            signal.alarm(20)
            rc, reply = one(image, serial, mode, header, key, data)
            signal.alarm(300)
            check_limits(group, 3, 1)
            require(not list(group.glob("worker-*")), "leaked worker leaf")
            writeall(1, struct.pack("<iI", rc, len(reply)) + reply)
        else:
            raise RuntimeError("batch limit")
    finally:
        os.close(image[0])
        os.close(ctrl)
        check_limits(group, 3, 1)
        log("backing released, memory peak bytes", (group / "memory.peak").read_text().strip())
    writeall(1, b"REAPED01")


if __name__ == "__main__":
    main()
