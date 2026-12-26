# Hosted caller integration law

Run from the checkout root on Linux with a compiler built from this checkout.
The host starts a transaction Place and gives the caller its serving arguments
and namespace through the workload launcher. The first observation must be denied.
The host then approves one offer with `AppHostedSessionAsk` and a consent edit,
the operator requests for `--hosted-caller PLACE@BIRTH`. The caller discovers
the offer, checks its schema, issues a request, tests conflicting reuse, and
dispatches it. The host ends consent after the receipt. Both dispatch and
observation must then be denied.

The process setup below only attaches the lifecycle, Front and Places descriptors.
The guest has Clock and Places. All requests and replies travel directly between
the guest and the Hirsel launcher over the Unix socket.

```bash
set -euo pipefail
mkdir -p target
work=$(mktemp -d target/hosted-caller-XXXXXXXX)
trap 'rm -rf "$work"' EXIT
"$HIRSEL" test core/programs/platform --entry platform@1/platform/hosted_place_host \
    --set build.root_limit=268435456 --dir . \
    --grant 'Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 1-65535;UnixRoot places .;UnixListen places places.sock' \
    --grant Stdout --grant Clock --grant Random --grant Tasks --grant Telemetry \
    -o "$work/catalog"
root=$("$HIRSEL" build tools/tests/fixtures/hosted-caller --emit recipe --code-store "$work/code")
"$HIRSEL" build --recipe "$root" --code-store "$work/code" -o "$work/caller"
(
cd "$work"
python3 - <<'PY'
import fcntl, os, socket, subprocess

os.mkdir("guest")
with subprocess.Popen(["./catalog"], stdout=subprocess.PIPE, text=True, env={}) as host:
    generation = host.stdout.readline().strip()
    assert generation.isdecimal()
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
    actions = [(os.POSIX_SPAWN_DUP2, fcntl.fcntl(s, fcntl.F_DUPFD_CLOEXEC, 10), fd)
               for s, fd in [(control, 4), (front, 7), (places, 8)]]
    grants = {"HIRSEL_PLACES": "8:" + generation, "HIRSEL_CONTROL_FD": "4",
              "HIRSEL_HOST_PID": str(host.pid)}
    os.chdir("guest")
    pid = os.posix_spawn("../caller", ["caller", *args], grants, file_actions=actions)
    for _, copy, _ in actions:
        os.close(copy)
    places.close()
    guest_status = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])
    host_status = host.wait()
    print("serving Place", guest_status, "launcher and Catalog", host_status)
    assert guest_status == host_status == 0
PY
)
```
