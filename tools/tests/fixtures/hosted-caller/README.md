# Hosted calls from a serving child

This fixture runs the same [guest assertions](main.hirsel) in a Linux x86-64
Process and a Packed worker. The child has Clock and its own `places.Seed`.
It has no `places.Places` parameter. The [Catalog host](../../../../core/programs/platform/platform-child-permission-laws.hirsel)
starts a transaction Place and gives the caller its serving arguments through
`workload_launcher.serving_places`. The launcher answers the startup Seed read
and checks exactly nine frame-21 requests for the child.

1. The first observation is denied. The host opens the session with
   `AppHostedSessionAsk` and approves one offer with a consent edit.
2. The caller observes the offer, reads its schema and issues a request. Changed
   arguments conflict. The original arguments recover the same request ID.
3. Dispatch runs the sibling transaction. After its receipt, the host withdraws
   consent. Both dispatch and observation must then be denied.

Run from the checkout root with `HIRSEL` set to the absolute path of a matching
kit's CLI. Build the Process executable from source. The recipe build can emit
a relocatable object, so only the Packed path below consumes the recipe.
The harness connects descriptors and passes the checked plan to the worker.
The launcher and guest exchange the actual frames over the Unix socket.

```bash
set -euo pipefail
mkdir -p target
work=$(mktemp -d target/hosted-caller-XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
cp -R tools/tests/fixtures/hosted-caller "$work/guest-src"
"$HIRSEL" lock "$work/guest-src"
"$HIRSEL" build "$work/guest-src" -o "$work/caller"
root=$("$HIRSEL" build "$work/guest-src" --emit recipe --code-store "$work/objects")
"$HIRSEL" test core/programs/platform --entry platform@1/platform/hosted_place_host \
    --set build.root_limit=268435456 --dir . \
    --grant 'Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 1-65535;UnixRoot places .;UnixListen places places.sock' \
    --grant Stdout --grant Clock --grant Random --grant Tasks --grant Telemetry \
    -o "$work/catalog"

rt="$work/runtime-tools"
make -sf runtime/tests/Makefile HIRSEL="$HIRSEL" OUT="$rt"
mkdir -p "$work/direct"
"$rt/host" "$rt/driver" direct runtime "$PWD/$rt/rt-build" "$PWD/$work/direct" "$HIRSEL"
make -sf tools/pack-host/Makefile -o assembly helpers assembly-sources \
    HIRSEL="$HIRSEL" OUT="$work" SHELL_IMAGE="${HIRSEL%/*}/toolchain/tasks-shell" \
    RT_BUILD="$PWD/$rt/rt-build"
"$HIRSEL" test "$work/assembly/program" --entry local/assembly_worker@0/main/packed_fixture_request \
    --dir . --grant Stdout --set build.root_limit=2147483648 -o "$work/request"
"$HIRSEL" build compiler/hirsel-packed-place -o "$work/packed-place"

(
cd "$work"
timeout 90 python3 -u - "$root" <<'PY'
import array, fcntl, hashlib, os, socket, struct, subprocess, sys
from pathlib import Path

root = sys.argv[1]
store = Path("objects")
(store / "root").write_bytes(bytes.fromhex(root))
request = subprocess.check_output(["../request"], cwd=store)
reply = subprocess.check_output(["./packed-place", "assemble-packed"], input=request)
assert reply[:4] == bytes(4), reply[40:440]
image = reply[68:100].hex()
size = struct.unpack_from("<I", reply, 100)[0]
at = 140 + size + struct.unpack_from("<I", reply, 136+size)[0]
module = reply[at+4:]
assert len(module) == struct.unpack_from("<I", reply, at)[0]
(store / "images").mkdir(exist_ok=True)
(store / "images" / image).write_bytes(module)
bounds = struct.pack("<QQ", (store / "recipes" / root).stat().st_size, 2147483648)
plan = subprocess.check_output(["./pack-check", root, bounds.hex(), image])
print("Packed image", image, "plan", len(plan))

def spawn(exe, args, env, fds):
    actions = [(os.POSIX_SPAWN_DUP2, fcntl.fcntl(s, fcntl.F_DUPFD_CLOEXEC, 10), fd)
               for s, fd in fds]
    pid = os.posix_spawn(exe, [exe, *args], env, file_actions=actions)
    for _, copy, _ in actions:
        os.close(copy)
    return pid

def wait(pid):
    return os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])

def run(mode, plan):
    base = Path.cwd()
    os.mkdir(mode)
    os.chdir(mode)
    os.mkdir("guest")
    with subprocess.Popen(["../catalog"], stdout=subprocess.PIPE, text=True, env={}) as host:
        generation = host.stdout.readline().strip()
        assert generation.isdecimal(), generation
        args = []
        for line in host.stdout:
            if line.strip() == "ready":
                break
            args.append(line.strip())
        else:
            raise RuntimeError("no serving launch")
        control, control_peer = socket.socketpair()
        front, front_peer = socket.socketpair()
        places = socket.socket(socket.AF_UNIX)
        places.connect("places.sock")
        env = {"HIRSEL_PLACES": "8:" + generation, "HIRSEL_CONTROL_FD": "4",
               "HIRSEL_HOST_IMAGE": hashlib.sha256(Path("../../caller").read_bytes()).hexdigest()}
        os.chdir("guest")
        if mode == "Process":
            pid = spawn("../../caller", args, env | {"HIRSEL_LOG": "0000000000000001"}, [(control, 4), (front, 7), (places, 8)])
            places.close()
            guest_status = wait(pid)
        else:
            assert struct.unpack_from("<QQ", plan) == (1048576, len(plan)-16)
            plan = plan[16:]
            assert struct.unpack_from("<Q", plan, 24)[0] == 2 and plan[208:210] == bytes([2, 18])
            pool, worker = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            pid = spawn("../../pack-worker", [], {}, [(worker, 3)])
            worker.close()
            channel, slot = socket.socketpair()
            scratch = os.open(".", os.O_DIRECTORY)
            image_fd = os.open(base / store / "images" / image, os.O_RDONLY)
            fds = array.array("i", [slot.fileno(), control.fileno(), scratch, front.fileno(), image_fd, places.fileno()])
            words = ["caller", *args, *(k+"="+v for k, v in env.items())]
            raw = b"".join(w.encode()+b"\0" for w in words)
            counts = len(args) + 1 + (len(env) << 32)
            msg = struct.pack("<7Q", 1, 0, len(plan), len(raw), counts, 1, 0)
            pool.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, fds)])
            os.close(image_fd)
            os.close(scratch)
            slot.close()
            places.close()
            channel.sendall(plan + raw)
            ack = channel.recv(8, socket.MSG_WAITALL)
            assert ack == bytes(8), ack
            channel.sendall(bytes(8))
            channel.close()
            result = pool.recv(24)
            pool.close()
            assert wait(pid) == 0
            op, signal, guest_status = struct.unpack("<3Q", result)
            assert (op, signal) == (1, 0)
        host_status = host.wait()
        print(mode, "Seed guest", guest_status, "launcher and Catalog", host_status)
        assert guest_status == host_status == 0
    os.chdir(base)

for mode in ("Process", "Packed"):
    run(mode, plan)
PY
)
```

Each mode must print `Seed guest 0 launcher and Catalog 0`.
