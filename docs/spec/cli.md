# Command-line interface

Run `hirsel help` for the command catalog. Use `hirsel help <command>` for
the options accepted by a command.

## Machine output

A finite command that supports JSON writes exactly one newline-terminated
`Envelope<R>` to stdout, on success or refusal. The envelope has `v: 2`,
`command`, `contract`, `exit`, `exit_class`, `outcome`, `result`, `diagnostics`,
`error`, and `next`. Optional fields include `target`, `operation`, `source_tree` for
a pinned source request and `digests` on a plan. `contract` is `read`,
`plan`, `submit`, `execute`, or `wait`. `exit` matches the process status.
Read command-specific data under `result`. `next` contains typed follow-up
commands with their arguments. `config export --json` and `sdk json` wrap their
exported data too. `fleet sim --placement` selects the same JSON output as
`--json`. A guest argument after `--` cannot select the renderer.

`error` is null on exit 0. On a nonzero exit it has `code`, `exit_class`,
`message`, `retry`, and an optional `field`. `code` belongs to the closed
`snake_case` `RefusalCode` set. Read [diagnostics](diagnostics.md#cli-diagnostics)
from the envelope's top-level `diagnostics`, not from `result`, `error`, or
stderr. Unknown commands and argument refusals use the same machine format.

`dev --json`, `logs --json`, `dev trace --json`, and `tail --json` write newline-delimited
`StreamRecord` objects instead. Each record has `v: 2`, `kind`, `subject`,
and `payload`, with optional `operation`, `cursor`, and `observed_at`. The
kinds are `snapshot`, `event`, `gap`, `refusal`, and `end`. A `refusal` carries
a self-contained `StreamRefusal`, including its own diagnostics, and need not
end a live session. An orderly finish writes exactly one final `end` whose
`payload` is the finite envelope, including the final exit status.

Use `hirsel <command> --help --json` to discover its default contract, format,
mode-changing options and `result.exit_codes` (plus `result.exit_forwarded`
when the command can forward another program's exit). Per-command help has
shared JSON Schema definitions under `result.$defs`; catalog help returns the
live `result.commands` and those definitions once under `result.defs`. The
references describe the Draft 2020-12 `cli-envelope.v2.json` contract. There
is no v1 reader for saved plans or receipts.

## Install a host

`sudo hirsel up [--user NAME] [--state DIR] [--units DIR] [--ports HTTP[,HTTPS[,QUIC]]] [--runtime-dir DIR] [--credentials DIR] [--recovery-dir DIR] [--settings FILE] [--fleet-listen IP:PORT] [--recovery-recipient HEX] [--invitation FILE]`
installs and starts the system service. All directory options and `--settings` take absolute paths.

| Option | Default | Use |
|---|---|---|
| `--user` | `hirsel` | Non-root service account and its same-named primary group. The installer provisions a missing account. |
| `--state` | `/var/lib/hirsel` | State owned by the service account. The installer creates a missing directory and preserves existing ownership. |
| `--units` | `/etc/systemd/system` | Unit directory on the system manager's load path. |
| `--runtime-dir` | `/run/hirsel-fleet-feeds` | Controller feeds under `/run`, managed by systemd. |
| `--credentials` | `/var/lib/hirsel-credentials` | Durable enrollment credentials for a joining host. |
| `--recovery-dir` | `/etc/hirsel` | Directory for the founder's `recovery.key`. |
| `--ports` | `80,443,443` | HTTP, HTTPS and QUIC listeners. |
| `--settings` | none | Typed `host_v1.Host` file forwarded to `hirsel host run --settings FILE` in `hirsel.service`. Must be readable by `--user`. |

Passing a single port
(for example `--ports 8080`) installs only the HTTP socket unit for deployments
behind a TLS-terminating load balancer or ingress. That port refuses every
opening of a Place by its birth label until the operator sets
[`host.edge.tls`](../launch-settings.md#host-edge-tls) to `proxy`. The setting
states that a TLS proxy ends TLS in front of the port, and lets it take direct Wire
openings. If the port can be reached without the proxy, credentials cross the
network unencrypted.

With no `--fleet-listen`, no `--join`, no joined state, no `HIRSEL_FLEET_BUCKET_*` variables in the
process or systemd environment, and no existing external `STATE/store` without `STATE/bucket`,
`sudo hirsel up` sets up a single-host Fleet on loopback:
- Each service binds its own address when it starts. A failed bind names the address.
  A retry reuses any keys and unit files already written.
- It installs and starts units in order: `hirsel-state.service` (oneshot state directory setup),
  `hirsel-fleet-bucket.service` (`hirsel fleet bucket --state DIR`, binding loopback only with
  `fsync` on and verified by `ExecStartPost=hirsel host ready --state DIR --bucket-only`),
  `hirsel-fleet-control.service` (`hirsel fleet control --state DIR --listen 127.0.0.1:7443 --founder`
  with `ExecStartPost=hirsel host ready --state DIR --fleet-only`), the public socket units, and
  `hirsel.service` (`hirsel host run ... --external-controller`).
- When `STATE/sealed/host` does not exist yet, `--recovery-recipient HEX` writes that 32-byte
  X25519 public key into `STATE/recovery.recipient` (service account, `0600`) without creating a
  local key file. Otherwise `up` generates a 32-byte raw X25519 private key from system random,
  writes `recovery.key` atomically (`root:root`, `0400`, never overwriting an existing file),
  and derives its public key into `STATE/recovery.recipient`. On creation it prints the file
  path once on standard output. The key stays in the file. If `STATE/sealed/host` already
  exists, no key is created.
- On first start, the bucket daemon initializes `STATE/sealed` using that recipient, generates
  `fleet_control_write` and `fleet_bucket` credentials from system random, and seals them into
  `STATE/sealed/values/`. If either credential is missing while `STATE/bucket` already holds
  objects (`index` or `blobs`), it refuses without overwriting.

Passing `--fleet-listen IP:PORT`, or setting `HIRSEL_FLEET_BUCKET_*` in the environment without
`STATE/bucket`, installs `hirsel-fleet-control.service` without `hirsel-fleet-bucket.service` and
starts `hirsel host run` with `--external-controller` so `hirsel.service` waits on its
`fleet.sock`. An external founder requires the bucket coordinates and
sealed credentials in [Fleet founding](fleet.md#flt-3-control-place-fleet1-and-controller-takeover).

Passing `--invitation FILE` creates a mode-0600 pairing invitation once
the service is ready. The invoking user owns the file (root under `sudo`). Use a
directory that other users cannot write. This requires `host.operator_listen` in
the host's `--settings` file. Repeating `hirsel up` preserves an unchanged running
service, updates Hirsel-managed unit files in place when options or the binary
path change, and refuses to overwrite foreign unit files. `hirsel host ready [--state DIR]`
runs as `ExecStartPost` and fails immediately if `$MAINPID` exits before readiness.
The external controller unit uses `hirsel host ready --fleet-only` to wait for its
Fleet status response before the host starts. If the controller refuses to start,
`hirsel up` reports the refusal from that invocation's journal when available.
Pass `--settings FILE` to `hirsel up` to forward a `host_v1.Host` file to `hirsel host run` in `hirsel.service`.
The service account owns the local operator socket in the state directory.

`hirsel host run [--state DIR] [--ports HTTP[,HTTPS[,QUIC]]]` adopts the
named systemd sockets when activation metadata is present. Otherwise it binds
the public ports directly on IPv4 and IPv6. On Linux the launcher uses a
writable cgroup v2 delegation when available. Without one it logs a warning
once and shows it in `hirsel status`. Set `host.require_cgroups=1` to refuse
startup without delegation. See [host settings](../launch-settings.md#host-require-cgroups).
`--settings FILE` reads a `host_v1.Host` document, and `--set NAME=NUMBER` wins over
the file. `host.bucket.cred` takes text, and only `sealed:fleet_bucket`.
`host.edge.tls` takes `host` or `proxy`. A setting the
host does not read refuses the launch.

To stop an installed host and all its public sockets, run
`sudo systemctl stop hirsel-http.socket`. To start them again, run
`sudo systemctl start hirsel.service`.

`sudo hirsel up --role runner [--runner-profile FILE] [--units DIR]` installs
a dedicated HTTPS test or build runner. The optional HDATA profile sets the installation's
resource limits and attempt custody. Serving and joined hosts reject
`--runner-profile`. A changed installation refuses with `RunnerBusy` while a
slot holds custody. See [Runner installation and profiles](launch.md#runner-installation).

To join an existing Fleet, run `sudo hirsel up --join <hj2_…> --fleet-listen IP:PORT` on a fresh host.
Use the single-use token printed by `hirsel fleet invite` on the controller. The
host generates its link key locally, pins the controller from the token, and
installs the assigned node identity before starting the service. The controller encrypts
the bucket worker credential to the joining host. Before it first contacts the controller,
the host makes its keys and listen address durable in the `--credentials` directory, so
every attempt with the token presents the same binding. The first attempt requires
`--fleet-listen`, and a later different address is refused. When the controller's answer does
not arrive, the command exits 75, and repeating it with the same token finishes the same
enrollment, including after a kill or a failure at any later step. Repeating the
command with the same token on the installed host preserves the running service
and its keys. An expired token, or one spent on another host, cannot install
another host; that refusal removes the pending state. See [Starting the host](launch.md#starting-the-host).

## Start a development Fleet

Run `hirsel fleet dev start` in an empty directory on Linux. It creates
`.hirsel-fleet` in the working directory. Use `--state DIR` to choose another
directory and give that same option to later commands. The daemon locks the state
and each node so two launchers cannot write the same files. It generates separate
control, worker and restore credentials, opens a shared loopback bucket, and writes
the node directories. By default it prepares two nodes and picks a free port.
Use `--nodes N` and `--port PORT` to choose them.

The command returns the daemon's PID, bucket address and node paths once its
control socket is listening. Another start returns the existing daemon's status.
`hirsel fleet dev status` reads it and `hirsel fleet dev stop` drains the
bucket and releases the locks. The state survives a stop.

## Run a loopback founder

To serve Apps on a single host, run the bucket, controller and Host together.
The development daemon provides storage and node directories only.

This disposable Linux example uses a `dev` kit, a systemd user manager with cgroup
v2 memory and PID delegation, unprivileged user namespaces, Bubblewrap, Bash,
Python 3, OpenSSL and curl. Run it as your regular user. It uses the installed
kit and warm cache under `$HOME/.cache/hirsel`. Set `KIT` to another kit under
that cache to test a staged compiler.

The transient service keeps the bucket, controller and client in the launcher's
subgroup. It delegates an empty child to Host and moves only the process that
executes Host into it. Only this subtree is writable under `/sys`. The user
namespace maps the invoking user to its own root with all capabilities dropped.
The network namespace has only loopback. The recovery key, sealed credentials,
operator context, runtime sockets and state live in a new private directory.

This example deploys the generated site. Add `--plan` to inspect the proposed
release without changing the host. Front listens on port 18480 inside
the namespace. The last request verifies the bytes that the site serves. Exiting
drains Host, stops the remaining processes with their service and removes the
directory, including its recovery key.

```bash
(
set -euo pipefail
umask 077
cache=$HOME/.cache/hirsel
kit=$(realpath "${KIT:-$cache/self-host}")
job=$(mktemp -d "$cache/founder-XXXXXXXX")
trap 'rm -rf -- "$job"' EXIT
cat >"$job/start" <<'JOB'
set -euo pipefail
umask 077
h=$1
export XDG_RUNTIME_DIR=/job/run XDG_CONFIG_HOME=/job/config XDG_STATE_HOME=/job/data
mkdir -m700 run run/hirsel config config/hirsel data state state/bucket
openssl rand 32 >recovery.key
chmod 400 recovery.key
"$h" secret recovery-public <recovery.key >state/recovery.recipient
"$h" fleet bucket --state /job/state >bucket.log 2>&1 &
"$h" host ready --state /job/state --bucket-only
"$h" fleet control --state /job/state --listen 127.0.0.1:17443 --founder >control.log 2>&1 &
"$h" host ready --state /job/state --fleet-only
(
  echo "$BASHPID" >"$OWNER/cgroup.procs"
  exec "$h" host run --state /job/state --ports 18480 --external-controller \
    --set host.bucket.cred=sealed:fleet_bucket
) >host.log 2>&1 &
host_pid=$!
drain_host() {
  if [[ $(ps -o comm= -p "$host_pid") == host-run ]]; then
    kill -TERM "$host_pid"
    wait "$host_pid"
    echo 'Host drained'
  fi
}
trap drain_host EXIT
"$h" host ready --state /job/state
"$h" fleet status --state /job/state --json >fleet.json
"$h" login /job/state --local
"$h" host show --json >node.json
"$h" ps --json >ps.json
python3 - <<'PY'
import json
fleet = json.load(open("fleet.json"))["result"]
node = json.load(open("node.json"))["result"]
assert fleet["controller"] == 1 and fleet["nodes"][0]["state"] == "serving"
assert node["node"] == "1" and node["bucket"]["endpoint"].startswith("sim+http://127.0.0.1:")
print("Founder serving", node["node"], node["bucket"]["endpoint"])
PY
test "$(curl -sS -o /dev/null -w '%{http_code}' http://127.0.0.1:18480/)" = 421
echo 'Front ready'
"$h" new site --place
cd site
cat >app.hirsel <<'APP'
pub fn compose() -> List[app.Decl] {
    let place = app.program("app", ".")
    [
        app.host(place),
        app.memory(place, 3221225472u64),
        app.assets(place, "web", "web"),
        http.publish(http.site("front.local.test", place)),
    ]
}
APP
deploy_site() {
  "$h" deploy app.hirsel --set deploy.listen=127.0.0.1:18481 \
    --set 'deploy.arguments=["--origin","http://front.local.test:18480"]' --json >../deploy.json
}
deploy_site
python3 -c 'import json; d=json.load(open("../deploy.json")); assert d["exit"]==0 and d["result"]["members"][0]["state"] in ("installed", "unchanged")'
"$h" status --group app --ready --json >../status.json
curl -fsS --retry 4 --max-time 10 -H 'Host: front.local.test:18480' http://127.0.0.1:18480/ -o ../index -w 'HTTP %{http_code}\n'
cmp ../index web/dist/index.html
deploy_site
python3 -c 'import json; d=json.load(open("../deploy.json")); print(d["outcome"]); assert d["exit"]==0'
JOB
systemd-run --user --pipe --collect --wait --quiet --expand-environment=no \
  -p Delegate=yes -p DelegateSubgroup=hirsel-launcher -p RuntimeMaxSec=1500 \
  -p TimeoutStopSec=15 --working-directory="$job" -- bash -euc '
    p=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
    [[ $p == */hirsel-launcher ]]
    p=${p%/hirsel-launcher}
    test "$(systemctl --user show "${p##*/}" -p Delegate --value)" = yes
    echo "$p" >group
    echo +memory +pids >"$p/cgroup.subtree_control"
    mkdir -m700 "$p/host"
    python3 -c "import os; os.setxattr(\"$p/host\", \"user.delegate\", b\"1\")"
    exec bwrap --die-with-parent --unshare-user --uid 0 --gid 0 --cap-drop ALL --unshare-net \
      --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
      --dev /dev --proc /proc --ro-bind /etc /etc --ro-bind /sys /sys --bind "$p/host" "$p/host" \
      --bind "$1" "$1" --bind "$PWD" /job --chdir /job --clearenv --setenv PATH /usr/bin:/bin \
      --setenv OWNER "$p/host" --setenv HOME /job --setenv TMPDIR /job --setenv HIRSEL_OFFLINE 1 \
      --setenv HIRSEL_MAX_JOBS 8 --setenv HIRSEL_CACHE_DIR "$1" -- bash /job/start "$2/hirsel"
  ' run "$cache" "$kit"
test ! -e "$(cat "$job/group")/host/cgroup.procs"
echo 'Transient service stopped'
)
```

## Calling Place entries

`hirsel call [SERVER] --url URL [--origin ORIGIN] [--set cli.call_timeout_ms=MS] -- ENTRY [--FLAG VALUE...]`
calls or reads an entry using the Place's codec schemas. With SERVER, the
command runs the built executable once to describe itself, as `hirsel sdk` does. When
that Describe carries a launch digest, the Place at the URL must publish the same one; a
standalone executable describes itself with an empty digest, so a different release at
the URL is not detected. That child gets no Exec approval,
and `--set` accepts its [deadline](../launch-settings.md#build-place-timeout-ms) and
[registration allowance](../launch-settings.md#place-n-place). A file that is not a
built Place is refused before it runs. For a retained Packed module,
the launcher can provide the full Describe reported by Runner at the requested
allowance. The command checks that the Describe names the exact module digest.
Otherwise it reads the SDK manifest at the Wire URL with `manifest.json`
appended as a path segment, using HTTPS for `wss://` and HTTP for `ws://`.
For example, a Wire endpoint at `/keys` serves `/keys/manifest.json`.
The command checks the launch identity and entry fingerprints when opening
the session.
Use `hirsel call [SERVER] --url URL --list` to list entries without opening a
session. Select an entry by its listed `MODULE/NAME` key, for example `a/b` or
`a.b/c`. The key escapes literal `%`, `.` and `/` in each component as `%25`,
`%2E` and `%2F`.

`hirsel call [SERVER] --url URL --list -- CATEGORY [NAME]` describes the
Place's public manifest. CATEGORY is `all`, `entries`, `tables`, `views`,
`rooms`, `events`, `types` or `hooks`, and NAME selects one of them: an entry,
view, room or event by its `MODULE/NAME` key, a table by name, a type by its
full name, or a hook by role. `all` adds the launch digest, revision and
counts. An entry's description adds its identity, revision, recovery, reply
bound, retention and fingerprints. Tables are the collections the Place
declares, with each index's owning table. `tables NAME` shows every table and
index with that name. With `--json`, one match is a single object and multiple
matches appear in a `tables` array. Views are query and room slots with
the key and value codecs the Place discloses. The description reads only the
public manifest. It never reads or infers physical storage. Use the operator
surface for private metadata. `--json` prints the same selection as a `call`
result: the whole manifest without `-- CATEGORY`. Untrusted manifest text is
escaped: controls and bidirectional overrides print as `\u{..}` in text and
`\uXXXX` in JSON. A manifest over 16 MiB is refused with `frame_too_large` and
a malformed one with `invalid_reply`. An unknown NAME exits 1 with
`invalid_name`. SERVER may also be a manifest file, or `-` for a manifest on
standard input, which is described offline without network access.

For a Place that lists allowed Wire origins, pass one of them with
`--origin ORIGIN`, for example `--origin https://app.example`. Both `call`
and `mcp` send this canonical HTTPS origin and any supplied Bearer credential
on the manifest GET and the WebSocket upgrade. Each reconnect sends them
again. A successful manifest read returns the active release's manifest. The
Place checks the caller when opening a session and decides which operations
that caller can use. For example, to call an entry on a published Place, use
`hirsel call --url wss://BIRTH.example/keys --origin https://app.example --credential-env VAR -- main/read --arg 7`.
Without `--origin` the client omits Origin and reads the public catalog without
credentials. The option requires `--url` and is refused with `--instance` or
`call --list`, which opens no Wire session.

`--credential-env VAR` passes the hex-encoded credential in VAR to the
Place's existing credential binding. A query prints its complete image and
exits. With `--follow` before `--`, it keeps the subscription open and prints
one JSON line per Cut, Reset or terminal Fate. A lost reply prints
`LocallyUnknown`. Use [the SDK specification](sdk.md#calling-an-entry-from-the-terminal)
for flag types, JSON fields and exit status.

`hirsel call --url URL --stream ID --each FILE -- ENTRY` calls a recovered
transact entry once per line of FILE, in file order. Each line is a JSON object
of the entry's flags. Line i (from zero) goes to position i on the stream, so
rerunning the unchanged file with the same stream and caller resumes after the
stream's latest position and applies no line twice. Only the latest line is
compared with what ran. A new stream starts at the first line, so a changed or
shortened file is refused rather than redirected: restore the original file and
resume on the same stream. A stream whose history is unavailable is refused
without sending further lines; check what committed before submitting more
work. The run stops at the first entry `Error` and prints its line. The
JSONL file is a convenience for calling an entry, not a platform format: it
carries no reserved tables, schema numbers or index state, and Hirsel has no
`store import`.

## Selecting installed App permissions

Use the owner's operator context to call a member or expose its entries to
an MCP client. An optional `--context NAME` selects a different pinned host.

```sh
hirsel call --instance work --tenant test --member api -- main/deposit --arg 7
hirsel mcp --instance work --tenant test --member api
hirsel mcp --instance work --tenant test --member api --allow main/deposit
```

Use `hirsel call --instance NAME --tenant ID --member KEY --list` to see the
entries. Add `--json` for the whole page.

| `result` field | Meaning |
|---|---|
| `tenant`, `alias`, `member`, `group` | The installed member, and its group on the host. |
| `revision`, `install_id`, `operation`, `decision` | The installation revision that the member serves and its identities, in hexadecimal. Before it serves, the last saved revision. |
| `update` | A later saved `revision` that the member does not serve, with the reason in `refused`, or null in `refused` while the update is open. Null when there is none. |
| `root`, `declarations`, `release` | The installed App. `release` is null for an unsigned archive. |
| `settled` | Whether every member of the last saved revision serves. Null when the member runs on another host than the one that owns the installation: only the owner knows. |
| `state` | What the host says about the member now. See below. |
| `active` | The member's `birth`, `activation`, `generation` and `offers` digest and its `revision`, or null before it serves. |
| `permissions` | Each reviewed offer: `key`, `interface`, `identity`, `kind`, `recovery`, `review` and the readable `entry`. |

`state` has a `tag`:

| `tag` | Meaning |
|---|---|
| `Serving` | The member runs. `active` is set. |
| `Stopped` | The host does not start it. `workload` names what holds it back, `detail` says why, and `reason` is `Parked`, `Retiring`, `Unfinished`, `Failed` or `Refused`. |

An unknown installation or member exits 1, and
an installation that changed during the read exits 75.
An App deployed from source has no installation, because nobody reviewed its permissions. `--instance`
refuses it and says how to call it: with `hirsel call --url`, or after an install from an archive.
During an update, a member keeps serving its earlier revision, with the permissions approved
for that revision, until its own update takes over. `update` then names the later revision. If the
update of a member fails, its earlier revision goes on serving and `update` holds the reason. If that earlier revision stops later, `revision` still names it and `detail` gives its own reason. A member
whose code the update does not change belongs to the new revision as soon as it is saved.
A host that does not own the installation gets a release only when the member's code changes, so there
such a member names the revision of its own last release.
Listing opens no session. If the selected member is `Cold`, listing asks the
host to wake it, with the members it depends on. The host answers when the
state changes, so a member that cannot start is reported at once and stays
stopped. A member that is still starting after 30 seconds exits 75. `hirsel status`
wakes nothing.

Name an entry by its path, such as `main/deposit`. When two offers share
a path, use the displayed `KEY/INTERFACE/PATH` to select one. The CLI
resolves the name against the serving member and binds the exact key,
interface and callable identity to its activation. It checks the authenticated
schemas before sending arguments. Opening a session wakes a `Cold` member
the same way `--list` does. Entry flags are those of `hirsel call --url`.
Installed commands take no URL or Place credential.

The App decides each call with the check that it registers by `runner.on_permission`.
Without that check, or when it returns false, the App refuses the call and runs nothing.

A query sends no recorded request and runs again each time. For every other
entry the call prints its 16-byte operation ID on stderr and saves the exact
intent privately before it is sent. If the reply is lost, repeat the command
with `--request-id HEX` using the same operator context. The host then returns the
outcome of a recovered transaction and does not apply it again. That also holds on
another host of the Fleet after the App moved there. An entry without recovery is
not sent a second time to the host that it was sent to. Read the App before you
call it on another host. A call that was given `--request-id` also
saves its answer, and repeating it prints that answer. A changed intent or
a session whose binding has changed is refused. If the App was updated after the
call was sent, the call says that its outcome can no longer be read, and exits with 1.
If the host never got the call, the repeat is sent to the release that serves now.
The direct call ends its session after a reply.

`hirsel mcp --instance` opens one session and ends it when its input ends.
It exposes all callable offers by default. Repeat `--allow ENTRY` to expose
only the named entries. Unknown or repeated names are refused. Each transaction
is a new request. Tool names, input schemas and results are those of
`hirsel mcp --url`. Queries are resources and return one complete image per
read. A refused call is a tool error whose `reason` says why. The session has
no fixed time limit. The host checks the operator and the live permission on
each use. Restart MCP to discover a replacement activation or a changed offer.

## Driving a Place from an agent

`hirsel mcp --url URL --credential-env VAR [--origin ORIGIN] [--allow ENTRY...] [--set cli.call_timeout_ms=MS]`
serves one running Place to an agent as an MCP server on stdin and stdout.
It reads the published SDK manifest the way `hirsel call` does. The process
is one Drive session that holds only the credential in VAR. It never acts as
another caller, and the Place's credential binding decides which rows it sees.

Both `hirsel call` and `hirsel mcp` use [`cli.call_timeout_ms`](../launch-settings.md#cli-call-timeout-ms)
for manifest fetches, connections and calls. The default is 30 seconds.
Use `--set cli.call_timeout_ms=10000` for a 10-second timeout.

Compute entries become tools. Transact and granted entries become tools only
when `--allow` names them, and an `--allow` naming no such entry is an error.
A tool name is the entry path with `/` replaced by `.`. Its input schema is
the entry's codec schema: record fields as properties, a unit argument as an
empty object, and any other argument as the property `arg`. Arguments are
checked against that schema before anything is sent.

A tool result carries the call's Fate JSON, the same as `hirsel call`, as
`structuredContent` and as text. `isError` is false only for `Returned`.
Arguments that fail the schema give `Invalid` and a call that could not be
sent gives `NotSent`. `InDoubt` and `LocallyUnknown` carry a `guidance` string
that says to read the Place before calling again. Drive never retries a call.

Query entries become resources at `hirsel://place/ENTRY`. A query that takes
arguments is a template, `hirsel://place/ENTRY{?args}`, whose `args` is the
URL-encoded JSON argument. A read returns the complete Cut JSON. A query that
ends without an image is a JSON-RPC error with the Fate as its data.
Subscribing holds the query open and sends `notifications/resources/updated`
for each later change, until unsubscribe. `notifications/cancelled` stops a
running tool call without a reply. Closing stdin ends every open session.

For both commands, a `ws://` URL fetches the Place manifest over HTTP. A
`wss://` URL fetches it over HTTPS and connects over TLS with the host's
trusted roots and server name verification.

## Toolchain selection

The [inline toolchain floor](inline-toolchain-floor) names the first compiler that accepts a project pin. A pinned compiler below this release exits 2 with `UnsupportedInlineToolchain`, naming the requested tag and the minimum before opening a catalog.

The public launcher at `$HIRSEL_HOME/bin/hirsel` selects a physical compiler.
The managed home defaults to `~/.hirsel`.
Invoking a physical compiler directly runs that compiler. The launcher passes
compiler and guest arguments to exec with their original boundaries and
preserves the working directory, standard streams, signals and exit status.
`hirsel launcher run IMAGE [-- arguments...]` is served by the public launcher
itself without an installed toolchain or manager home, supplying the resolver
ceiling declared in `IMAGE` ([launcher services](launch.md#launcher-services),
[NET-11](net.md#net-11-name-resolution)); only an image that designates a
compiler worker selects a toolchain.

Selection uses the first available source in this order.

1. A leading `+SPEC` in the first argument.
2. `HIRSEL_TOOLCHAIN`.
3. The nearest directory with a private override or an inline project pin.
   A private override wins at the same directory. A nearer pin wins over an
   ancestor's override.
4. The exact user default.

Discovery starts at the physical invocation directory. A leading `-C DIR`
after any `+SPEC` changes both discovery and the compiler's working directory.
The walk includes the nearest Git worktree root (including a linked worktree)
and stops there. Elsewhere it includes the filesystem root. Compiler operands
such as `check ../app` do not change discovery. Malformed or unavailable
winners fail with their source. Guest arguments following a command's `--`
are opaque.

| Published selector | Decision |
|---|---|
| Exact SemVer, optionally prefixed by `v` | Select the named tag including prerelease and build metadata. Exact lookup bypasses channels. |
| `MAJOR.MINOR` | Highest qualified stable patch in that series. Each numeric component has its canonical decimal spelling. An empty series fails. |
| `stable` | Highest qualified release without a prerelease suffix. An empty stable channel fails. |
| `pre` | Highest qualified prerelease, even after a newer stable release. |
| `latest` | Highest qualified tagged release, stable or prerelease. |
| `canary` | Newest qualified [rolling](release-statements.md) build of main for the hosts the signing host builds. |
| `nightly` | Newest qualified rolling build of main that has every published host. |
| `commit:<oid>` | One qualified release for that full lowercase Git commit ID. An unpublished or ambiguous commit requires an explicit local build or an exact tag, respectively. |

The publisher orders versions by SemVer precedence, breaking equal precedence
by bytewise canonical tag. Bootstrap chooses stable when available and latest
qualified before the first stable. `upgrade --channel latest` selects latest
including stable. A project's moving request advances only on an explicit
pin update. The committed tag and payload digest control each invocation.
The selectors in the table are exhaustive.

An explicit local path in the first argument or environment must be absolute.
A product directory supplies its physical `hirsel` and registration. A bare
executable runs in place and may lack registered products. A missing or
non-executable path, a recursive launcher or a mismatched expected commit
fails. An unpublished commit can use a private product override with
`--expect-commit OID`. The local build record binds the commit and executable
digest. A bare executable cannot attest a commit. Private overrides bind the
canonical checkout path and its opened directory identity. Replacing the
directory invalidates the binding. `HIRSEL_TOOLCHAIN=record:<64-lowercase-hex>`
selects an authenticated exact decision by payload digest.

The release record binds the canonical tag, full source commit and a table
of compiler hosts. Sam holds the offline release root. Authorization sequence
2 retains the grant for `v0.4.2-pre` and delegates signing to a host-held
key that stays outside CI. The manager verifies records against its accepted
[release grants](release-statements.md#release-authority).
A signed pointer binds a floating selector to an
exact tag and payload digest. The selected host row binds the archive size,
filename, SHA-256 and available compilation targets. Missing hosts and targets
fail on the selected release. Archive and compiler identity may differ by
host. The physical generation is
`$HIRSEL_HOME/toolchains/<canonical-tag>/<host>/<archive-sha256>/`.

A warm pin uses authenticated local bytes. A cold pin may fetch its exact
record and host archive, including under `--locked`. A compiler-owned `--offline`, a manager
command's `--offline`, or `HIRSEL_OFFLINE=1` forbids all transport, including discovery, DNS,
freshness checks, self-update, HTTP remote caches, the Depot and the worker pool. `--frozen`
([packages §8](packages.md#8-hirsellock)) forbids package, registry, toolchain-pin, freshness,
self-update and HTTP remote-cache transport while still permitting the configured Depot and
worker pool. An unknown argument boundary also forbids transport.
An offline miss names the requested release, host and preinstallation command. Manager
commands have no lock, so they take `--offline` and refuse `--locked` and `--frozen`.

Set `HIRSEL_DOWNLOAD_BASE` to choose where the managed launcher reads release
archives and launcher images. An HTTPS mirror serves
`BASE/<canonical-tag>/<asset-basename>`. A local mirror serves
`file:///absolute/physical/directory/<asset-basename>` from a flat directory.
The mirror supplies bytes checked against the published signed release record.
Release discovery, catalog, trust grants and provenance use their published sources.
Unset the variable to use the published asset source. An empty or invalid value
is an input error. A missing or corrupt mirror asset fails the operation without
a public download. Retained verified generations remain usable, and offline
commands only use admitted local state or the explicit offline archive import.

Updater transport policy is configurable with `HIRSEL_UPDATE_ALLOWED_HOSTS`,
`HIRSEL_UPDATE_ALLOWED_PORTS` and `HIRSEL_UPDATE_REDIRECTS`. The first two are
comma-separated host names and decimal ports. Each list replaces its defaults.
An empty value uses port 443 or the release hosts `pkg.hirsel.ai`, `github.com`,
`release-assets.githubusercontent.com` and `objects.githubusercontent.com`.
The managed launcher also uses `hirsel.ai` for the catalog, `dl.hirsel.ai` for
rolling archives and `api.github.com` for attestation. For a mirror on port
8443 include the catalog host and port 443 alongside the mirror host and port.
Redirects are enabled by default and accept `on`,
`true` or `1`, or disable with `off`, `false` or `0`. These settings choose
where the updater may connect. Every release record and downloaded archive is
still authenticated by the embedded signing keys and the signed SHA-256 digest.
`HIRSEL_UPDATE_ATTESTATION` optionally makes `toolchain setup install` use
`signature+attestation` when `--verify` is omitted. It accepts the same `on`,
`true`, `1`, `off`, `false` and `0` values. Its default is `signature`, and an
explicit `--verify` value always wins.

After an interrupted HTTPS archive download, repeat the install or upgrade to
resume it. The installer keeps at most one private partial per prefix, keyed by
the signed archive digest and length. It requests the remaining bytes from the
selected source. An exact identity-encoded HTTP 206 continues the file after
rehashing the prefix. A full HTTP 200 replaces it from byte zero. An inconsistent
range or digest fails the operation. Only a complete, verified archive can enter
the cache or supply an offline install. The transfer locks only its private file. A competing archive transfer or
removal can report busy. Other prefix operations and installed generations
remain available. The installer rechecks the prefix, signed decision and
verified file identity under the prefix lock before extraction.

| Manager command | Effect |
|---|---|
| `hirsel toolchain install SPEC` | Verify and publish a generation alongside the default. |
| `hirsel toolchain default SPEC` | Set the user default to a verified exact decision. |
| `hirsel toolchain pin SPEC` | Resolve once and atomically write the inline pin on the owning manifest. |
| `hirsel toolchain pin --update` | Refresh the saved request, report the difference and refuse a concurrent edit. |
| `hirsel toolchain show [--json]` | Read the effective source, requested spec, tag, commit, record digest, host, archive digest, physical root, selection kind and launcher version locally. Unknown facts are null. Report a missing generation without a download. |
| `hirsel toolchain list` | List installed generations. |
| `hirsel toolchain override set PATH [--expect-commit OID]` and `override unset` | Bind or unbind the invocation directory in the user's manager state. |
| `hirsel toolchain keep` and `unkeep` | Retain or release the effective generation for physical-path consumers. |
| `hirsel toolchain gc [--dry-run]` | Report candidates and retention reasons or reclaim eligible generations. |
| `hirsel toolchain rollback` | Select the previous user default again. |
| `hirsel toolchain self-update` | Verify and replace a manager-owned launcher. A canary or nightly user default supplies the launcher of that installed release, and the output says when it is older than the one it replaces. Any other default uses the default release channel and never downgrades. Externally managed launchers remain under their installer's ownership. |
| `hirsel toolchain setup resolve` and `setup install` | Select and install one exact release for an [automation job](#automation-setup). |

Commands that install, pin, resolve or upgrade read a channel again. A launch that names a
channel reuses its cached pointer until that pointer expires.

Manager reads use the CLI finite JSON envelope. Invalid requests exit 2,
integrity and availability-of-release refusals exit 1, and retryable busy,
transport or filesystem failures exit 75. The standalone `hirsel upgrade`
operation targets the user default, including inside a pinned project.
Its check, dry-run and explicit downgrade semantics apply to that default.
A project update uses the pin command. [Inline pin](hdata.md#project-toolchain)

### Automation setup

An automation job, such as the `hirsel-lang/setup-hirsel` Action, installs in two steps. Both
print one finite envelope under `--json`, with the command `toolchain setup resolve` or
`toolchain setup install`. An option value never starts with `-`, so a selector is never read
as an option.

```text
hirsel [-C WORKDIR] toolchain setup resolve [--version SELECTOR] [--checkout-root DIR]
       [--targets T1,T2] [--catalog DIR] [--offline] [--json]
hirsel toolchain setup install --record SHA256 [--targets T1,T2] [--checksum SHA256]
       [--verify signature|signature+attestation] [--archive FILE] [--export-archive FILE]
       [--offline] [--json]
```

`setup resolve` installs nothing. It selects from `--version` or from the checkout's inline
pin and from nothing else: `+SPEC`, `HIRSEL_TOOLCHAIN`, private overrides and the user default
do not apply. With `--checkout-root DIR` the pin walk starts at the invocation directory, which
must be inside `DIR`, and opens no manifest above `DIR`. Without `--version` the pin is
required, and a checkout without one exits 2. With both, `--version` wins and the pin is still
reported. The command verifies the release as any selection does and retains the signed
decision in `$HIRSEL_HOME`. `--catalog DIR` reads the signed statements from a directory laid
out as [the site publishes them](release-statements.md#promote-tagged-releases)
instead of the network: `keys.json`, `records/<digest>.json`, `tags/<tag>.json`,
`channels.json`, `series/<major.minor>.json`, `rolling/<class>.json` and `commits/<oid>.json`. Its bytes are
untrusted and pass the same verification, so it seeds an empty offline home.

`setup install` installs the retained decision that `--record` names by its payload digest,
and marks the generation kept. Each requested check refuses before any generation is published.

| Option | Check |
|---|---|
| `--targets` | Every named compilation target is in the selected host row. Exit 2, field `targets`. |
| `--checksum` | The signed host archive digest equals the value, also for an installed generation. Exit 1, field `checksum`. |
| `--archive FILE` | The supplied compressed archive must match the signed size and SHA-256 even when the generation is installed. A fresh generation passes the same extraction, smoke run and publication as a download. Exit 1, field `archive`, and nothing from the file is kept. |
| `--verify signature+attestation` | GitHub lists a build attestation for the archive digest, and `gh attestation verify` accepts its repository, workflow, ref and source commit. Stable Linux uses Release, tagged macOS uses Release macOS, and Nightly uses its workflow on `refs/heads/main`. Host-built Linux prereleases and canaries carry the release signature and have no GitHub attestation. Install with `--verify signature` for those builds. Attestation refusal exits 1 with field `verify`. |

The default `--verify signature` is the signed record alone and reads no input. With
`signature+attestation` the command reads standard input to its end: empty input asks GitHub
anonymously, and anything else is a bearer credential sent with that one request and to no
redirect. The mode needs the network and the GitHub CLI executable on `PATH`, and exits 2 without either.
`--export-archive FILE` publishes the exact compressed bytes in a new file after installation and verification of the exported size and SHA-256. It never replaces an existing destination.

The result has `version`, `tag`, `commit`, `host`, `root`, `bin`, `record_sha256`,
`archive_sha256`, `archive_size`, `targets`, `installed`, `source` (`argument` or `project`),
`request` and `pin` (null, or the manifest `path`, `request`, `release` and `record_sha256`).
`setup install` adds `reused`: `installed`, `archive`, `store` for the manager's retained
archive, or `none` for a download. A job then selects the generation with
`HIRSEL_TOOLCHAIN=record:<record_sha256>`. A release without an archive for this host exits 1
with code `unsupported_host` and a detail that starts `host absent`.

## Toolchain version and upgrade

`hirsel --version` prints the compiler version, compiler identity, documentation
URL and all registered runtime identities. It accepts no additional arguments.
The first line is `hirsel <version> (<commit>)`, where `<commit>` is the first 10
hex digits of the source commit. When the commit is unknown, the line is
`hirsel <version>`.

`hirsel version [--json]` inspects the running executable before project
discovery. It makes no network requests and writes no files. The human output
starts with the same first line, then prints one row each for `commit`,
`compiler`, `toolchain sha256`, `target`, `prefix`, `install` and `receipt`.
Unknown facts print `unknown`. An absent receipt prints `none`. The
release compiler contains its exact `MAJOR.MINOR.PATCH[-PRE][+BUILD]`
version. It reports that version when copied outside a toolchain
installation. Inside an installation, the embedded version must agree with
`hirsel-build.json`. An unstamped compiler reads the installation record
when present and otherwise reports `0.0.0-dev`. A malformed version is
refused. A version whose core is `0.0.0` is a local build.

The compiler also contains the source commit it was built from. Inside an
installation, that commit must equal `commit` in `hirsel-build.json`. A malformed
embedded commit is refused. A compiler built from a checkout with uncommitted
changes contains no commit.

A compiler without an embedded commit reports the one in `hirsel-build.json`.
When there is none, it reads a `revision` file beside its executable. The file
holds 40 lowercase hex digits and at most one newline. A missing or malformed
file leaves the commit unknown.

With `--json`, the v2 envelope has command `version`, contract `read`,
no `target` or `operation`, and outcome `Observed` with effect `none`.
The result contains `version`, `commit`, `compiler`, `toolchain_sha256`,
`target`, `install_prefix`, `install_method` and `receipt`. The whole-archive
digest is available from a verified local receipt. Unavailable facts are null.
Non-UTF-8 paths are null in JSON and byte-escaped in terminal output.
Install methods are `standalone`, `homebrew`, `pacman`,
`nix`, `dev-checkout` and `unknown`. An inactive managed binary reports its own
receipt. Malformed or mismatched ownership records yield `unknown`.

`hirsel upgrade [--check | --dry-run] [--version <ver> | --channel <name>] [--json]`
checks the local owner before accessing release metadata. Each option may
appear once. The mode options are mutually exclusive, as are the release
options. A pin accepts an exact SemVer 2.0 version with an optional leading
`v`. Its three numbers are at most 4294967295, and a prerelease part of digits
alone has no leading zero, so `1.2.3-01` is refused. Check and dry-run resolve the selected host asset and verify its checksum
row. They download no release assets and make no changes to the prefix.

By default Hirsel reads the published stable channel, falling back to the
latest release if stable is absent. `--channel latest` reads the latest channel
even when it points to a stable release. `--channel canary` and `--channel nightly` follow the
rolling pointers and need the signed catalog. A channel is named as its
[selector](#toolchain-selection) is. Automatic selection never downgrades
or switches between different tags of equal SemVer precedence. An exact pin
bypasses the channel file and may select an older version or another build of
the same version. A recorded tag with a different checksum is refused. Release
discovery uses static HTTPS metadata and does not list releases over the
GitHub API. An unavailable channel or manifest is a failure.

Check returns 1 with a result when a change is available. Dry-run returns 0
and prints the selected version, asset, expected SHA-256 and prefix. Both
return 0 for an equal or newer local installation. The finite JSON document
has command `upgrade`, contract `read` for check or `plan` for dry-run, the
host triple in `target` when known and null `operation`. The result contains
`status,current,selected,channel,prefix,asset,sha256`. Versions omit the
leading `v`. Channel is `default`, `latest`, `canary`, `nightly` or `exact`. Status is
`current`, `ahead`, `available` or `planned`. A plan with a change has
outcome `Planned`. Reads have outcome `Observed`. Both have effect `none`.

Failures carry a null result and a typed error. Ownership, host and integrity
refusals exit 1 with `Refused`. Invalid arguments and inactive installations
exit 2 with `Invalid`. Transient transport and filesystem failures exit 75
with `Blocked`. JSON output is one compact document and newline with no
progress messages. Recovery text is in `next`. Externally managed installations
are refused locally with the appropriate package-manager action when known.

The standalone launcher upgrades its user default. A signed release record
binds the tag, commit, host archive and launcher. Production uses the
embedded release root. The qualification harness takes its root explicitly.
An invalid signature or a record outside the delegated scope fails before
archive admission.

The worker extracts a verified archive under the private prefix lock, checks
the registered resources and runs the staged compiler's `--version` and
`env --json` in a clean environment. It syncs the files, receipt and member
inventory before renaming the generation into its physical directory.
Activation verifies the retained tree, compares the previous default under
the lock and atomically replaces the default decision. A concurrent writer
gets exit 75. A changed default invalidates an outstanding upgrade plan.
An upgrade leaves the public launcher in place. When the selected release has
a different launcher, `notes` names `hirsel toolchain self-update`, which
verifies and replaces it.

The launcher holds a shared lease across exec. A managed compiler acquires
a lease on startup and passes it to its children. Collection needs an
exclusive lease. Historical compilers require explicit quiesced pruning,
which also retains the previous default. An explicit keep protects a
physical root. The tag and digest history survives collection.

The apply document has contract `submit` and outcome `Installed` with effect
`committed`. Its result adds `status`, one of `installed`, `upgraded`,
`downgraded` or `recovered`, and `notes` to the read fields. A failure before
the commit has effect `none` and leaves the prefix's visible files unchanged,
except that a generation published before a failed commit stays for reuse. A
failure after the commit, such as a failed sync, reports effect `committed`.
Full disks, interrupted downloads, contention and other filesystem failures
exit 75.

## Operator reads

`hirsel op get host/CATALOG/REQUEST [--wait[=DURATION]] [--context NAME|/ABSOLUTE/FILE] [--json]`
reads the host's committed Status row. CATALOG is the 32 hex digits of the
catalog Directory StoreId (high word first). REQUEST is the 16-byte caller ID
in hex. Both survive a host restart. The row names the group and incarnation
of the original request, including after a name is reused. Its `principal`
identifies the first submitter as `{"uid":1001}` or `{"key":"<64 hex digits>"}`, or, for a
release that the Fleet asked for, as `{"release":"<64 hex digits>"}` with the SHA-256 of its
admission record. A Place upgrade that a program asked for has `{"app":NAME,"program":KEY}`:
the App whose Places the program may use, and the program's key. Without `program`, the App's
own group asked.
An authorized operator reading or replaying the same request on another transport
sees that same attribution. A held operation also gives its plan and intent digests.
An ID the host does not know, or one that belongs to another host than the context
names, exits 1. A host that does not answer, or whose reply does not match the
request, exits 75 and no state is shown.

`--wait` reads the operation again until it ends, with pauses that grow from 100 ms
to 5 s, and prints its last state:

| The wait ends when | Exit | `outcome.kind` | `error.code` |
|---|---|---|---|
| the release is installed or the group retired | 0 | `Completed` | |
| the operation failed, or the installed release did not start | 1 | `Failed` | `failed` |
| the operation is held for a decision | 75 | `AwaitDecision` | `held` |
| the host cannot tell whether the release was installed | 75 | `Observed` | `pending` |
| DURATION has passed | 75 | `Observed` | `deadline` |

Once the host has answered, a lost connection or a busy host does not end the wait.
Without DURATION it stops with exit 75 after ten minutes without an answer. A first
read that fails, an unknown ID and a reply that does not match end it at once, as
without `--wait`. Ctrl-C exits 130, leaves the operation unchanged and prints the
`op get` command that reads it later.

`hirsel op get @PLAN.json` reads the operation that a [saved plan](#submitting-a-release) names, with
the same options and the same answer. A file that is not one whole plan, or was
[changed after it was written](#a-saved-plan-is-used-as-written), exits 2 and names the field at fault, and a plan of another host than the context names exits 1. Both are
refused before any host is asked.

### A saved plan is used as written

A plan reply records the SHA-256 of each of its parts under `digests`. `op decide`, `op get` and
`op inspect` compare every part of the file with that record before they do anything else. If a
value was changed, added or removed, the command exits 2, names the part and asks for a new plan.
This includes the parts that the command does not otherwise use, such as a permission offer or its
review text. To change what an App is granted, change the App and plan again: an edit to the plan
file cannot do it. Whitespace and the order of members do not matter. A plan file without `digests`
is refused too.

This catches a mistaken edit. It is not a signature and does not show who wrote the file.

A source deployment has no plan file to approve. Given the file that its `--plan-out` wrote, all three
commands exit 2 and say so. Run `hirsel deploy`, and approve a deployment that the host holds with
`hirsel op decide OPERATION`, using the operation ID that `hirsel deploy` prints.

An App archive planned with `--offline` cannot be approved either, because the host has not checked
the plan. The three commands exit 2 and ask for a plan made without `--offline`.

An App installation or rollback plan has no single operation ID. `op get` and `op inspect`
exit 2 on that file even after submission. `op decide @PLAN.json` submits the plan and prints
member operation IDs. Use `op get ID` to check a member's operation.

### Inspecting a plan or a request

`hirsel op inspect @PLAN.json [--json]` shows a saved plan. It works offline, needs no
context and refuses `--context`. It says that the plan was not checked with the host and, for a
host plan, names the `op get @PLAN.json` command that reads its state there. With `--json`,
`operation.evidence` is `saved_file`.

`hirsel op inspect host/CATALOG/REQUEST [--context NAME|/ABSOLUTE/FILE] [--json]` shows
the request as the host holds it: who submitted it, its group and its phase. While it waits for a decision,
the reply adds what the request would do, under `facts`, and its `plan_digest`. It changes nothing.

If this user has a saved copy of the request, as [`host retire`](#retiring-a-group) keeps, the
command compares the two. `local_copy` is `same` when they agree and `none` when there is no copy. A copy
that differs exits 75 and names the field, and a copy that is damaged or not private to
the user exits 75 and names the record. Neither shows the host's plan or its digest. An unknown ID, another host and
a missing or unusable answer exit as for `op get`.

`hirsel status` shows the host. A Linux host running without a delegated cgroup
includes the warning once in text and as `result.warning` in JSON. A group
status includes the same warning.

`hirsel status --group NAME[@INCARNATION]`, `ps` and `host show` read the same host's
groups and node ledger ([Workloads](cli-tools.md#workloads)). They change nothing and start
nothing. A group the host does not have exits 1. A host that does not answer within
5 s, a reply that does not match the request and a missing context exit 75 and show
no state. With `--json`, `target` is `{"kind":"host","authority":CATALOG}` and the
outcome is `Observed` with effect `none`.

For a member of an installed App, text starts with its installation label followed by the
host group, such as `board/api (app-18c4bac1c54336a24bb0ed60cb1e5087-api)@1`. A non-default
tenant prefixes the label, such as `team/board/api`. JSON keeps `group` and adds `label`.
Operation reads use the same `label` and `group` fields. Text `op get` shows
`group: board/api (app-18c4bac1c54336a24bb0ed60cb1e5087-api)`, and `op inspect` uses the
installation label for deployment members and later members.

### Tenant quota

`hirsel host quota [TENANT] [--context NAME] [--json]` reads the limits of a tenant and what
it uses. TENANT is `default` when omitted. A tenant without a quota shows the
[default fork budget](launch.md#tenant-fork-budget), and `result.set` is false. An unlimited
value is `null` in JSON, and so is `forks` when the tenant may not fork.

With one or more of these options the command changes those limits, keeps the others and
shows the quota that now applies:

| Option | Limit |
|---|---|
| `--groups N\|none` | Groups, with the tenant's Places and forks. |
| `--live N\|none` | Groups that run at once. |
| `--template-bytes N\|none` | Bytes of published templates. |
| `--deploy-rate CALLS/DURATION\|none` | Template publications and upgrades in one window, such as `20/1m`. |
| `--forks N\|none` | Forks that run at once. `none` allows no fork, unlike the other limits. |
| `--fork-capture-bytes N` | Bytes one fork may copy from its parent. |
| `--fork-reseal-bytes N` | Bytes one fork may use to write its new Store. |

The tenant's bytes are the bytes of one fork times the forks that run at once. The first
change of a tenant without a quota writes the default fork budget with it. `--clear` removes
the whole quota and conflicts with every limit. The command reads the quota and then
replaces it, so of two changes at the same moment the last one stays.

A read has the outcome `Observed` with effect `none`, a change `Applied` with effect
`committed`. A limit below current use exits 1 with `failed`, and the quota stays. When no complete
answer comes back the command exits 75 with `unavailable`; a change may then have
reached the host, and a read shows it.

### Retiring a group

`hirsel host retire --group NAME@INCARNATION [--delete-store] [--plan] [--request-id HEX] [--context NAME] [--json]`
retires one incarnation of a group. The command saves its request under
`$XDG_STATE_HOME/hirsel/operations` (normally `~/.local/state/hirsel/operations`)
before it sends it, and prints the operation ID to standard error. The record holds
names, the store choice and the request bytes, never a key or a token. The host then
holds the request with its plan, and the group keeps serving. An installed App is retired the
same way, and its installation keeps the name. While the installation has an open update of the
App, the host refuses with `conflict` and names the installation. `--plan` ends there.
Without it, the command shows the plan at a terminal and retires the group once
NAME@INCARNATION is typed.

The same command finds the same request again, also after a lost reply. For a request that
has ended it sends the same bytes, and the host answers from its stored request.
That holds once the group is gone and once a new incarnation has its name: no request is
opened and nothing changes. Other bytes under a used request ID are refused.

| The command ends when | Exit | `outcome.kind` | `effect` | `error.code` |
|---|---|---|---|---|
| `--plan`: the host holds the request | 0 | `Planned` | `none` | |
| the group is retired | 0 | `Completed` | `retired` | |
| the host has taken the approval and the group is still retiring | 0 | `Submitted` | `retiring` | |
| the retirement failed | 1 | `Failed` | `none` | `failed` |
| the host has no such group or incarnation, refused the request, or is not the host of the context | 1 | `Refused` | `none` | `unknown_group`, `conflict` or `denied` |
| there is no terminal, NAME@INCARNATION was not typed, or the plan changed after it was shown | 75 | `AwaitDecision` | `none` | `held` |
| no complete answer came back to the request | 75 | `Blocked` | `none` | `unavailable` |
| no complete answer came back to the approval | 75 | `Blocked` | `possible` | `unavailable` |

After `Submitted`, `hirsel op get ID --wait` waits until the group is retired. A saved
request with a field that differs from the command exits 75 and names the field. One
whose ID or request bytes ask for another retirement exits 2. Neither sends anything,
and both leave the record as it is. A retirement that failed, or that the host refused
because the group or the request does not match, loses its record, so the same command
makes a new request. Two such commands at once share one request.

### Deciding a held retirement

`hirsel op decide host/CATALOG/REQUEST [--context NAME] [--json]` decides a retirement that waits on
the host, whoever asked for it. `hirsel op decide @PLAN.json` decides the one that a saved
`host retire --plan` reply names, and only while the host's request equals that plan. The command shows what
`op inspect` shows, then asks at the terminal. NAME@INCARNATION approves the retirement and `refuse`
refuses it. A refused request ends as failed, and its group keeps serving. The answer counts for
the plan that was shown: the host decides nothing when another plan waits by then. The operation
ID goes to standard error before the decision is sent.

| The command ends when | Exit | `outcome.kind` | `effect` | `error.code` |
|---|---|---|---|---|
| the group is retired | 0 | `Completed` | `retired` | |
| the host has taken the approval and the group is still retiring | 0 | `Submitted` | `retiring` | |
| `refuse` was typed and the request has ended without retiring the group | 0 | `Completed` | `none` | |
| NAME@INCARNATION was typed and the retirement failed | 1 | `Failed` | `none` | `failed` |
| the request no longer waited for a decision when it was read, or `refuse` was typed and it was already approved | 1 | `Refused` | `none` | `conflict` |
| there is no terminal, the answer was neither of the two, or the request differs from the saved plan or the one shown | 75 | `AwaitDecision` | `none` | `held` |
| no complete answer came back to the decision | 75 | `Blocked` | `possible` | `unavailable` |

A request that changed names the first field that differs. After a lost answer, run the same command
again: it reads the request first, and one that was decided is never decided again. The host does
not say whose decision it recorded, so the command names the phase and not the person.

### Deciding a held deployment

`hirsel op decide` also takes a deployment that the host holds, by its ID or its saved plan. The
command shows what `op inspect` shows and says what a refusal deletes. Type the group's
NAME@INCARNATION to approve it or `refuse` to refuse it. A group that the host has not made yet has
no incarnation, so its NAME approves it. Any other answer decides nothing.
Without a terminal, `--approve DIGEST` approves the plan with that digest, the 64 hexadecimal
digits that `op inspect` shows. `--decision FILE` reads an approval or refusal. Use
`--decision -` to read the same `host_v1.Decision` from standard input. Both paths validate
the document and check the digest and held entries before sending the decision. Neither
option decides a retirement.

When the request is a member of a deployment, the command shows every member that waits and takes
one decision for all of them. The ID of any member will do. The digest then covers the deployment
revision and, for each waiting member, its request, its plan and its node and Place. The host saves
the approvals of all members together, or none of them. A refusal ends every waiting member.

An approval counts for exactly the plan shown. If a member changed since, nothing is decided, and the
command names the member and the part that changed. With only `--approve DIGEST` it has nothing to
compare with and says that the host holds another plan. After an approval the command installs the
members in the order of their dependencies and sends the reviewed placement of a new Fleet member. It
stops waiting when no member has moved for ten minutes. It uploads nothing.

The approval stays on the host. If the command or the host stops before the end, run the same command
again: it asks nothing and continues. A refusal at that point exits 1 with `conflict`. A member can
still need its own decision afterwards, when its plan changed during the installation or when it takes
a site from a member that leaves. The command then exits 75 and shows it.

For a change of Place classes, both commands show each class added or removed. For each changed
class they show the old and new grants, limits and code in full. An approval covers the class set
and any held runs in that plan. If the group, its classes or the plan changed, the command exits
75 without applying the decision. A later plan that asks for more needs its own approval.

Only the submitter has the files of a new release. A member whose files the host does not have yet
cannot be installed by this command. It installs the others, exits 75 with `pending` and names the
members that are left. Run the same `hirsel deploy` with the printed `--request-id` for those. The
host refuses an approval for a request outside the revision or for a revision that is not current.

| The request | Approving it |
|---|---|
| releases to an installed group, and waits at the admission or the prepared stage | installs the release |
| creates a group | makes the group and installs its first release |
| made the group, whose first release still waits | registers the group and installs its first release |
| waits on a change of its Place classes | applies the reviewed class set, then admits and installs the release |
| holds triggers | installs the release, and settles the held runs as the decision says |
| is a member of a parked release | refused with exit 1 and `conflict`: the operator who parked the release decides all its members |

The host checks the new pinned templates before it installs the class set in one commit.
Repeating the approval after a restart resumes the request. It does not apply the change twice.
Removing a class closes it to new Places. Its existing Places still run and wake on their old
code. Changing a class keeps its Places and their Stores too. A Place whose published template
the new class [no longer allows](launch.md#place-classes) cannot start until it moves to an
allowed template.

For a manual placement of a Fleet root held at `registration`, run
`hirsel fleet review --group NAME --registration OP --place P --node N` and keep its
`request_id`. Choose a free place number: the review refuses one that any host already
serves, because an approved registration cannot be reviewed again. The review also refuses a
node other than the one that the App's other members live on. Approve the checked registration with `hirsel op decide OP --approve DIGEST`.
This admission returns when the group needs its seat. Send it with
`hirsel fleet place --request-id ID`, then use `hirsel op get OP --wait` to follow the
installation. The catalog refuses approval until the review covers the registration.

A creation that was approved shows a decision again when nobody follows it any more, for example after the
person who approved it left or the host restarted. Anyone who may decide can then approve the rest or
refuse it. The digest of the creation decides nothing at that point.

Runs of triggers that started on the old release and have not ended are held. `op inspect` and
`op decide` list them by path, numbered, with their count and the reason. An approval gives each path
one answer: `release` continues its runs on the new release, and `cancel` ends them for good. At the
terminal, type NAME@INCARNATION and then `release` or `cancel` to give all paths the same answer.
`--approve` does not decide such a plan. For an answer per path, write a file:

```text
host_v1.Decision(
    plan_digest: "64 HEXADECIMAL DIGITS",
    verdict: Approve,
    entries: [("mail/send", Release), ("bill", Cancel)],
)
```

The file has to answer for exactly the paths that the plan holds, or give `all: Some(Release)` or
`all: Some(Cancel)` with `entries: []`. A plan without held triggers takes `entries: []`, and so does
`verdict: Refuse`. The path of the file is relative to the current folder. A file that does not have this form
exits 2. A file for another plan or with other paths exits 75. Neither sends anything.

A request that this version cannot approve can still be refused, and the command says why it cannot
be approved.

| What happened to an approval | Exit | Outcome | Effect | Code |
|---|---|---|---|---|
| the release is installed | 0 | `Completed` | `committed` | |
| the host still works on the release | 0 | `Submitted` | that of the phase | |
| every member of the deployment is installed | 0 | `Completed` | `committed` | |
| a member of the deployment failed. Each member that was not installed keeps the release it had | 1 | `Failed` | `possible` | `failed` |
| the approved members are installed, and the host needs the files of others | 75 | `Blocked` | `committed` | `pending` |
| the deployment was already approved, and the decision is a refusal | 1 | `Refused` | `none` | `conflict` |
| the release is installed but did not start | 1 | `Failed` | `committed` | `failed` |
| the release failed. An installed group keeps the release it had, and a new one has none | 1 | `Failed` | `none` | `failed` |
| the plan is another than the one shown, saved or given to `--approve` or `--decision` | 75 | `AwaitDecision` | `none` | `held` |
| the host took the approval and then holds the request on another plan | 75 | `AwaitDecision` | `none` | `held` |
| the host lacks a package or a file of the release, or asks to confirm another text than the plan shows | 75 | `Blocked` | `none` | `unavailable` |
| no complete answer came back, or Ctrl-C stopped the command | 75 | `Blocked` | `possible` | `unavailable` |

When the host lacks something, nothing is released and the request waits for a decision again.

A refused request always ends as failed, and what else happens depends on the group:

| The request | A refusal |
|---|---|
| creates a group that the host has not made yet | deletes nothing |
| made the group, whose first release still waits | deletes the group's registration: its settings, the settings of its Place classes and its Place namespace. The group has not run, so it has no Places and no Store |
| releases to an installed group | deletes nothing: the installed release, its Store and its Places stay |

The exits are those of a refused retirement in the table above. A saved plan counts only while the host's plan has
the same digest. A member of a parked release cannot be refused alone and exits 1 with `conflict`: the
operator who parked the release has to take it back first.

This version serves local and invitation login. It reads and inspects a host operation by its ID
or its saved plan, reads a host's groups and node ledger, retires a group, decides a held retirement, refuses a held deployment and approves a first or a later release.
It refuses an absolute `--context` file, a Store operation for `op get`, `op inspect` and `op decide`, and for `op decide`
also `--approve` with a file, `--decision -` and the options `--package-store` and `--wait` with exit 75.

Set `host.operator_listen` to a UDP/QUIC `IP:PORT` endpoint in the host settings (pairing uses QUIC profile `hirsel-operator-pair/3`, never TCP). On the host, `hirsel login STATE --local` checks the
owner, permissions and peer UID of the local operator socket and records the
catalog identity. Only the user the host runs as can sign in. STATE,
the `hirsel` configuration folder and the folders above them may have any owner or mode
that lets the user in, and may be reached through symbolic links. Login
opens each of the two once and works from that handle. The operator socket and
`contexts.json` must belong to that user, have mode 0600 and not be symbolic links. Login replaces only the
`local` context, in one step, and keeps every other saved context. When it
refuses, it names one reason, its path and the command that repairs it, and leaves the saved
contexts unchanged. On macOS the configuration folder cannot be on a volume that ignores
file owners. Local login works on Linux and macOS. On macOS the host is always [the one `hirsel dev` runs](launch.md#the-dev-loop). `hirsel host pair FILE [--context local]` requires the local host state/socket (not an arbitrary remote context) and creates a new,
operator-owned mode-0600 file carrying the issuing Catalog StoreId, founder ML-DSA-65 key, host Ed25519 transport pin, and invitation secret. Transfer it privately over an authenticated
out-of-band channel. On the workstation the file must belong to
the signing-in user with mode 0600 and must not be a symbolic link. The folders above it may
have any owner or mode and may be reached through symbolic links. On Linux, `hirsel login HOST:PORT --invitation FILE`
takes an IPv4 address and port or a bracketed IPv6 address and port. It
verifies the Catalog StoreId and founder's pinned ML-DSA-65 key and proves possession of the invitation
secret and the workstation's pairing key. After the catalog enrolls the
workstation's transport key, login atomically saves the host address, transport pin,
Catalog identity and workstation key in mode-0600 `contexts.json` in the
`hirsel` configuration folder. The address becomes the active context. Login preserves
all other contexts, including `local`. Use `hirsel host show` with the active context
or `hirsel ps --context HOST:PORT` to select the same address explicitly. The CLI never prints the secret or takes it as an argument.
The founder expires the invitation after 120 seconds. Anyone with a copy can
claim it first. Login deletes its file after saving the context. A refusal
after the hello directs the user to the founder's operator inventory.

`hirsel host operators [--context local] [--json]` lists each enrolled Ed25519
operator key by the lowercase hex SHA-256 digest of its 32 public bytes.
`hirsel host operators revoke FINGERPRINT [--context local] [--json]` revokes
that key. Both commands require the local host state/operator socket, not an arbitrary remote context. A revoked key loses
access at its next request, including requests on an open connection.

Login saves contexts and the active name in the private
`$XDG_CONFIG_HOME/hirsel/contexts.json` or `~/.config/hirsel/contexts.json`.
The local context is named `local` and each remote context is named by its
address. `--context NAME` selects a saved context for one invocation. An
absolute `--context` file is currently unsupported. `--group` selects
an explicit workload and can pin its incarnation. `user_v1.Config` configures
package and compiler settings. It refuses the former operator context fields.

The client checks the bound peer before sending `Identify` on the exchange.
After reading and checking the StoreId, it sends
`Pinned(high, low, encoded request)`. The host checks the StoreId against its
open catalog before dispatch. A missing pin, an invalid locator or a changed
identity stops the exchange.

Operator reads use the [v2 machine output](#machine-output). IDs use hex and
u64 counters use decimal strings. The declared exit classes are `ok` (0),
`negative` (1), `invalid` (2), `refused` (3), `needs_flag` (4), `transient` (5),
`trust` (6), `pending` (7), `rejected` (65), `missing` (66), `no_platform_host`
(74), `blocked` (75), `not_a_place` (104), and `interrupted` (130). A finite
command declares 0, 1, 2 and 75 and a registry command 0 to 7, each with its
own additions. A command may also forward the status of a program it runs.
The CLI treats an undeclared exit as an internal error.

When the reader of standard output closes it, as in `hirsel help | head -1`, the command
stops writing and exits 0 without a message. When the reader of standard error closes it,
the command exits 141. Any other failed write to either stream exits 74.

Reading a known failed operation succeeds. Its phase and effect describe the
observed operation. Pending and reconciling installations report possible
effects, and Installed reports committed even when the first start failed.

`hirsel help --json` lists the declared grammar. `hirsel help op get --json`
returns that command's declaration, including its read contract, target,
authority, completion, receipt and output properties. Both work offline.

### Submitting a release

`hirsel deploy [DIR|FILE|REF --as NAME [--root sha256:HEX]] [--package-store DIR] [--code-store DIR] [--source ROOT | --recipe HASH | --recipe MEMBER=HASH...] [--set KEY=VALUE]... [--context NAME|/FILE] [--group NAME] [--node N] [--place P] [(--plan | --plan-out FILE) [--offline] | --yes] [--wait[=DURATION]] [--request-id D] [--json]`
deploys the `app.hirsel` release in `DIR` (the current directory by default), a direct `app.hirsel` file, or an installed App archive/reference (`REF --as NAME [--root sha256:HEX]`). A `DIR` without `app.hirsel`, a direct `*.hdata` manifest file or `--source ROOT` deploys one standalone package (`--group NAME` selects a group for standalone deploys and is refused for `app.hirsel` compositions). Use `--plan --offline` for a local review without a host revision.

```sh
hirsel deploy notes.hpkg --as personal --request-id 00112233445566778899aabbccddeeff
```

This command plans, submits, approves and waits for the App to serve. The selected
operator credential authorizes the deployment. There is no terminal question. The
host checks the actual grants, dependencies and placement before activation. For a
new Fleet App the default destination is the controller node. Use `--node N` to
choose another node, and `--place P` to assign a specific number to a single
root. Otherwise the number follows from the request. All members of an App live on
one node: a new member of a deployed App goes there by default, and `--node` with
another node is refused before anything changes.

When every admission slot of the host is taken, the deployment
[waits for its turn](launch.md) and the command says so on standard error with a line that
starts with `waiting: `. An App that already serves keeps serving. If `--wait` ends first,
the deployment stays pending; repeat the command with the same `--request-id` to continue it.

Set `host.operator.require_approval=1` on the host that controls deployments to
hold every deployment for one explicit decision, also when only code changed. The
default is 0. The deploy builds each member and exits 75 before the installed App
changes, with an operation ID, the digest of the decision and the command that
approves it. A change of Place classes is decided before the build, and the release
then waits again only if it asks for permissions, a migration or held triggers. Use
`hirsel op decide` to [decide the whole deployment](#deciding-a-held-deployment), or `hirsel deploy ... --yes` to approve in the same run with
a credential allowed to decide. On a host with the default policy, `--yes` has
no additional effect. A denial of approval leaves the plan held. Automatic approval
releases held runs on the new revision. Use a separate decision to cancel them.

`--plan` only reads the host and reports the proposed revision. No request, group,
review or placement is created. A plan cannot also wait, choose a placement or give
approval. A live deployment can take `--wait=DURATION` to limit the wait. If it is
interrupted, rerun it with the same inputs and 32 hexadecimal digits in `--request-id`.
The catalog keeps the original revision, member requests, approvals and
placement review. A changed intent under that ID is refused. No seat file is needed
for a deployment started this way.

`hirsel deploy FILE.hpkg --as NAME --plan-out PLAN.json` plans a first install or an update for that tenant and name. Use `--set deploy.origin.SLOT=HOST` or `--set 'deploy.suffix.SLOT=*.HOST'` to choose a published site's name. The [installation review](app.md#installing-an-app-archive) gives the saved revision, old and new releases, changes to settings, members, publication trees and asset generations, and permission offers, and the proposed revision. Check both versions of every changed offer. A host or site name already claimed by another App is refused before submission. Removing a member keeps its Store, and removing a site stops serving it.

`hirsel rollback --revision REV --plan-out PLAN.json` plans a return to the named earlier deployment revision on this host. This works for Apps deployed from source and from an archive. Use the 64 hexadecimal digits from `result.revision`, which `hirsel status` and deploy output show. The host keeps the current revision and seven earlier ones. A revision outside that window is refused with the revisions you can choose in the error. An unknown revision and the one already running are refused too, and so is a revision whose saved settings this Hirsel version cannot read because another one saved them: deploy that release again from its source. All of these exit 1. While an operation of the running revision is open, the command exits 75 and names that operation. Rollback does not rewind Store data. A member that the named revision did not deploy keeps running when the App came from source, and the review names it ([details](cli-tools.md)).

Rollback uses the ordinary deployment plan, review, approval, Prepare and switch for both dedicated and packed Places. The older release must provide any Store row migration required to open the current data. If it does not, the plan is refused before a Place changes.

<a id="places-after-a-deploy"></a>
A deploy, update or rollback replaces the App's members. [Places using a pinned template](launch.md#updating-a-pinned-template) move to the new release individually. Once a member has its release, the command waits up to 15 seconds for running Places under the configurations that release carries. If any do not serve the release, the member's row includes `places` and the text output shows the same facts below the member. A repeated deploy that changes nothing reports them again.

Each member row of an installed App carries `member`, the group name the host uses, and `label`, the name you gave it, such as `board/api`. A member that the release drops has a row until the host has removed it. Its state is `retiring` with exit 75 while the host works on it, and `failed` with exit 1 and the host's reason when the host could not remove it.

`places` counts the Places that `moved`, `failed` to take the release, took it and are down (`not_started`), are still `moving` or are `stopped`. `behind` names the first eight that do not serve the release, in the order failed, not started, moving and stopped, each with its `class`, `key`, `group`, `state`, `reason` and the `assembly` it has. `unread` says why the host could not report them. `hirsel status --group NAME` shows their current state. A Place that never started is not listed, since it starts on the new release.

A deploy then waits until every member serves. If the process of a member ends before that, the command stops waiting: the member's state is `not_started`, its row gives the host's reason, and the exit is 1. The host keeps the release and starts the member again in its own time.

Once every member has its release, the command exits according to the state of the Places.

| State of the Places | Exit | `error.code` |
|---|---|---|
| all moved, or some are stopped and move at their next start | 0 | |
| one could not move, or does not start on the release | 1 | `failed` |
| none failed, and one is still moving | 75 | `pending` |
| the host could not report them | 75 | `unavailable` |

`outcome.effect` still says whether the command changed the members: `committed` after a deploy, and `none` when every member was unchanged.

Submit either live plan with `hirsel op decide @PLAN.json [--wait[=DURATION]]`. Submitting the reviewed revision authorizes its member decisions and waits for installation. After a lost reply, repeat the same submission. If a different revision has replaced the one you reviewed, the command exits 75 and submits nothing.

For an `app.hirsel` composition, `--package-store DIR` selects the operator's verified
library store for discovery, package-backed assets and revalidation. A missing or
damaged required entry fails even if the default cache contains a valid copy. Resolution
stays offline and checks an existing lock against the resolved packages. The compiler
cache and `--code-store` retain their own locations. The operator neither sends the
store path to the host nor saves it in a plan or operation receipt. Identical reviewed
inputs give the same desired and decision digests across stores. Standalone manifests
and `--source` do not accept this option.

When `DIR` holds an `app.hirsel` composition, deploy checks it once for the deploy selection (every hosted member; it takes no `--group`) and plans from that checked plan. Each hosted root and Pinned template is a required recipe slot. `--recipe MEMBER=HASH` repeats over that one namespace; a bare `--recipe HASH` binds the only slot of a one-slot release. Deploy refuses a duplicate, unknown or ambiguous binding and a malformed hash. A bound slot is reported `unverified recipe KEY` and an unbound one `missing required recipe KEY` in `unresolved`; neither is verified until its object is checked. The operator's `--set` assignments form the reviewed inputs of `operator_decision_digest`; they leave `desired_state_digest` unchanged. Immediately before any effect deploy reopens the reviewed inputs and refuses with `APP-STALE` if the composition, a package, its lock or an asset changed. An offline result is the checked plan with `mode: "offline"`; `ship.artifact_digest` stays empty because an offline plan builds nothing. A live deploy checks each bound recipe object against the selected host's target, then refuses while any slot is still unresolved; it saves the App release as a deployment revision named by the release key.
Pass `--plan --offline` (optionally with `--code-store DIR` and `--plan-out FILE`) to lower and validate a declaration locally with no host context or network calls. An offline plan applies the [hosted release limits](app.md#app-1-one-value-in-ordinary-hirsel) and exits 1 when a declaration breaks one, without writing `--plan-out`. A Pinned class template with no bound recipe does not fail the plan: its root lists it in `unbound_templates`, the root is reported in `unresolved` and the release in `app.unresolved`, and a live deploy refuses it.
Every plan reports `result.topology`. It has `policy_digest`, `snapshot_revision`, `sample_age_seconds`, `reasons` and `failure_scenarios`, plus one entry per root in `roots`. Each root entry lists `required_capabilities`, eligible `regions`, the evaluated `target`, `profile`, `carrier`, `dependencies`, `headroom`, the state of each fact in `facts` and the facts not yet `Verified` in `missing_evidence`. A fact is `Verified`, `Declared` or `Unknown`. A declaration or a supplied digest whose object is not local is `Declared`, never `Verified`. An offline plan reads no snapshot and measures nothing. It reports `catalog`, `contact`, `store` and `headroom` as `Unknown`, and leaves `policy_digest`, `snapshot_revision` and `sample_age_seconds` null. The text output adds one `blocker` line: the first actionable local blocker, or `no local blocker` followed by how to plan against the Catalog. An offline plan opens no socket, starts no process and saves no operation receipt.
An app release plan with `--offline --request-id D` also reads the parent operation this machine recorded for `D` and writes nothing. If no parent was recorded, `operation.recorded` is `false`. Otherwise `operation` carries the recorded `review_digest` and `children`, and `dispatch` is `none` before the first child could have been sent or `possible` after. When `dispatch` is `possible`, the `blocker` line is `OutcomeUnknown`, and a new plan never replaces the recorded children. If a child could have been sent but the recovery record is missing, the plan refuses with `OutcomeUnknown` and recreates nothing. A standalone package has no parent operation, so `--offline --request-id` refuses it.
A refusal whose message starts with a typed reason gets the same `blocker REASON: next action (BOUNDARY)` line in the text output. When known, BOUNDARY names each `catalog/AUTHORITY` the operation touches (or the target authority) and the `--request-id` to resume with. The typed reasons are `NoContact`, `NoPermittedPath`, `ProfileTooLarge`, `TransitExhausted`, `OperatorRequired`, `CatalogChanged`, `AdmissionHeld`, `StoreUnreachable`, `NoIndependentWitness`, `NoEligibleTarget`, `OriginUnapproved`, `StalePlan` and `OutcomeUnknown`. The exit status and refusal code stay those of the owning command. A release deploy also prints `review DIGEST` and one `child ROLE GROUP catalog/AUTHORITY request ID (OPERATION)` line for each entry in `operation.children`.
`--plan-out FILE` stops at the plan, as `--plan` does, and writes the JSON envelope to `FILE`. `FILE` may lie in any folder that exists, as an absolute path or through `..`. An existing file is never replaced. If the file cannot be written, the command exits 1 and names the path and the reason. The file is [used as written](#a-saved-plan-is-used-as-written): to change a plan, make a new one. A plan submits nothing: `hirsel op decide @FILE` submits the plan of an App archive or a rollback, and an App deployed from source needs `hirsel deploy` without either option. A deployment that the host then holds is [decided by its operation ID](#deciding-a-held-deployment).
The command uses the selected host context. A source deployment publishes that package. Supply `--source ROOT` to resolve the manifest and source packages relative to a larger tree.
For an attested recipe, `--code-store DIR` selects its local object store. Without it, deploy looks in the user's compiler store for loose or packed recipes. An offline plan with `--code-store` reports `recipe_resolved: true` when it reads and checks every bound recipe locally, with the objects it reaches; a damaged recipe or one built from other sources refuses the plan. If the default stores lack the recipe, the plan reports `recipe_resolved: false` and gives the hash and store paths in `recipe_unresolved`, and a release plan lists that slot in `unresolved`: a supplied digest whose object is not local is never reported as verified. The offline result lists roots whose templates, grants and sizing remain unchecked in `result.unchecked`. The list is empty when every root was checked. The outcome phase names any unchecked roots. The offline result also carries each root's sealed `secrets` by name and policy. Each HTTP front lists its `routes` in match order with prefix, exposure, methods and limits, header names only; each name reports `wildcard`; a TURN front reports `ttl_seconds`. The Program declares its grants.
The operator admits an attested publisher with `--set deploy.trusted=true` or `--set deploy.trusted.MEMBER=true`; a member setting overrides the global one. An installed App member keeps the value it was installed with: an update has to give the same one, and a plan that differs is refused with the setting to add. It also keeps its listeners and recording. A plan that changes `deploy.listen` is refused with the `--set deploy.listen=ADDRESS` that keeps the installed one, and a plan is refused when it adds the first stream or TURN site of an installed member or removes the last one. Other sites can change: the plan lists each added and removed site with its exposure, name, path and challenge. A plan that moves a site from one member to another is refused and names both. The default author class admits source only.
A release deploy uses a whole-host context. It saves the complete revision, then submits
the roots whose dependencies the catalog has satisfied. The reply includes
each member’s operation ID and the names of any dependencies still blocking submission.
The client retries while it waits for dependencies to become ready.
The deployment revision is named by the release key. A replacement follows the revision that the host
holds. `--set deploy.previous_revision=DIGEST` makes the deploy exit 1 without any change when that is
another revision. One decision covers every member operation, and any of their IDs names it.
The desired catalog digest in `desired_digest` covers the checked rows of the whole declaration.
The host's `plan_digest` also binds the decision to its catalog, request and observed predecessor.

Before exporting the Store, the running release sends its catalog snapshot to the
candidate's planner. A refusal ends the deploy while the running release continues
serving. A prepared deploy plan includes the evolution digest under
`facts.migration.plan_digest`.

Begin or Register includes the encoded recipe with its root. The host hashes the
recipe and answers with the exact missing object keys. The CLI sends those objects,
then ends the input. For source it sends only the manifest blobs the host requests.
The host checks the received bytes against their declared hashes before a release
can reach confirmation. A mismatch or incomplete closure leaves the installed
release in place and the request records an Invalid failure. When a Place declares
`app.assets(place, to, from)`, the CLI hashes that local tree
(preserving dotfiles such as `.svelte-kit/`, decoupled from `source_bytes`, and
refusing symlinks). A registration saved before the app release keeps the
`LibraryAssets` its desired row names; the CLI reads those selected files from
verified content in the operator's package store offline.
It includes the combined asset manifest in the registration and streams any
blobs the host requests on demand. Before release admission the launcher
builds them into an immutable, read-only generation on the host named by the
manifest's SHA-256. Each start of that release receives that generation's tree, and
its read-only grants over `<to>` open there, so a failed staging leaves the served
assets untouched. An authorized Wire
exchange uses the same frames, request ID and receipt as the Unix socket.
An ordinary deployment can proceed as soon as policy clears its effects. A hold returns 75. An explicit plan returns 0 at the hold with effect `none`.
If the target group is already active at the exact submitted recipe and desired release state (bindings, classes, approvals and desired row), the host answers `AlreadyAt { recipe, desired_digest }` immediately without opening an admission or creating a new operation; `hirsel deploy` (including `--wait`, `--json`, and unchanged members of a multi-member deploy) exits `0` with outcome `AlreadyAt` and effect `none`. In an App, a member's desired row covers that member, the children it creates and the bundles it publishes. A deploy or rollback that changes another member therefore leaves it running with its activation. When the workload of that unchanged release failed, the deploy names its failure and revision and exits 1. When the host does not report the workload, the deploy says that its state is `unknown` and exits 75 with `Blocked`, effect `none` and code `unavailable`. A failed member decides the exit before an unknown one. Submitting an already-recorded `--request-id` still replays that request's recorded outcome.

For `hirsel deploy --wait`, the observer defaults to a ten-minute idle deadline. Use `--wait=DURATION` to set the idle window. Matching progress replies renew the window. An idle deadline detaches the observer and leaves the operation on the host.

The host binds a loopback listener on an available port. The launcher derives
`STATE/groups/LEAF` from the group's name and keeps local runtime files and recordings there
([launch.md "Group directories"](launch.md#group-directories)). A Fleet Place opens its Store
through its seated bucket and journal. Operator settings `deploy.listen`, `deploy.stream_listen` and
`deploy.arguments` select these local bindings globally or per member
(`deploy.<field>.MEMBER`). No setting chooses a group's directory, moves its local store out
of it or sends its tapes elsewhere.
For members serving `Stream` or `Turn`, `deploy.stream_listen` selects a separate loopback
TCP listener (default `127.0.0.1:0`). The serving Place needs its own `Net(Listen)` grant
covering the bound endpoint. HTTP continues to use `deploy.listen`.
Use `--set deploy.memory_bytes.MEMBER=BYTES` to set the release allowance for an App member or a
standalone package's full name. Dev uses the same setting and checked declaration. `deploy.target` selects an explicit
target triple. `deploy.arguments` takes a JSON array of additional host-local arguments.
Deploy adds `--origin {origin}`<!-- doc-ref: external --> to them. At each start the host's launcher replaces an argument that
is exactly `{origin}` with `http://` and the address the Place's HTTP listener is bound to.

The host reports either an existing predecessor or an absent group at its last observed incarnation.
The host checks a proposed group’s name, listener, Store and policy. The first release shows its grants against empty authority. An explicit plan returns 0 with effect `none`.

An App binds a program's `Places` parameters to configurations. `app.create`, `app.manage` and `app.publish` grant separate rights. The deploy preview shows each configuration's grant ceiling, registration limit, memory allowance and removal disposition.
See [App hosted releases](app.md#app-8-hosted-release-and-durable-identity) and [Place classes](launch.md#place-classes).

A deploy can change a Place's memory and arguments. The plan shows each as `+ memory: N bytes` or `+ args: [...]` with the old value on a `-` line, and [restarts the Place](launch.md#the-launcher) on its existing Store. A changed listener or other fixed setting is refused by name.

The plan of a deploy that adds or changes a class shows its class line, with the full grant set and executor for each Place. The plan's text form prints the grant diff line by line, `+` for a line added and `-` for one dropped, so a class line shows the multi-line preview of [The class line](launch.md#the-class-line). A deploy that drops a class, and a retirement of a group that holds one, report the class and its count of registered Places.

See [deciding a held retirement](#deciding-a-held-retirement) and [deciding a held deployment](#deciding-a-held-deployment) for the decisions supported here. `--approve` takes a plan digest.

`hirsel op decide OP [--decision FILE] [--wait[=DURATION]]` reads a `host_v1.Decision`. Use `--decision -` for standard input. Without a decision option the command reads an explicit verdict and any held fates from the controlling terminal. The digest identifies the exact plan returned by the host. For example, a decision with no held entries supplies `verdict: Approve, entries: []` and the plan's `plan_digest`. A refusal has no fates. An approval covers every held path or supplies a single `all: Some(Release)` or `all: Some(Cancel)`.

When approving a held deployment that reopens a local composition, pass
`--package-store DIR` to `hirsel op decide` to select its library store again.
Other decisions do not accept this option.

Both `hirsel op get` and `hirsel op decide` accept `@PLAN.json` in place of a host or Store operation ID. The file must be a v2 plan reply with exit 0, effect `none`, an operation ID and a plan digest. Invalid input identifies the field in error. `hirsel op inspect @PLAN.json [--json]` reads the saved reply offline. It shows the operation ID, plan kind and digest, and the review facts for that kind, including the destination, parent, release binding and selected version or boundary for recovery.

`hirsel op decide OP --approve DIGEST` approves a plan with no held triggers by passing the 64-hex-digit plan digest reported by `hirsel op inspect`. `--approve` and `--decision FILE` are mutually exclusive; for plans with held triggers or custom per-entry fates, supply a `host_v1.Decision` via `--decision FILE` (or decide interactively without `--decision` or `--approve`). Every decision made using a saved plan requires that plan to match the held plan. Each later stage requires its own review and decision.

A wait ends on install, failure, decision, ambiguity, deadline or local interruption. Duration suffixes are `ms`, `s`, `m` and `h`. Interruption leaves the host operation running.

### Deployment revision requests

A deployment revision travels in the durable operator wire records
(`DeploymentSave`, `DeploymentStatus`, and `DeploymentDecide`), which stay
readable independently of `app.hirsel`. The client submits `DeploymentSave` to the same pinned
Operator socket as a single-group deploy. The server returns the desired revision
digest. The client keeps each root's ordinary deploy receipt and original input.
It can submit independent roots concurrently and use `DeploymentStatus` to discover
which roots are waiting, held, installed or failed. It resumes each root in its
ordinary Begin or Register exchange against the saved revision without
re-evaluating changed `app.hirsel` source.

Operators review a held deployment with `hirsel op inspect OP` and decide it with
`hirsel op decide OP`, where `OP` is any of its roots. The client sends one `DeploymentDecide` request containing
the revision digest and the reviewed `(request ID, plan digest, fates)` for each
held child. All entries must match, or the server saves none. A later hold requires another review. The
`DeploymentStatus` reply keeps the child's request ID alongside its old, candidate and selected
release so the operator can tell what took effect after a partial failure.

See [Deployment revision reconciliation](launch.md#deployment-revision-reconciliation) for dependency predicates
and catalog persistence.

## Output paths

Use `-o` or `--output` with a file path for `build`, `run`, `prof run` and `pack`,
or a directory for `vendor`, `sdk ts`, `sdk hirsel`, `sdk swift`, `sdk swift-remote`,
`sdk rust-remote`, `sdk ts-protocol`, and `sdk rust-protocol`.

For native Place bindings, `sdk ts`, `sdk json`, `sdk swift-remote`, and
`sdk rust-remote` accept a program directory or its built executable. See
[Program input](sdk.md#program-input) for a Place that only a library exports.
Native `sdk ts --describe-out FILE` also writes the binary Describe payload
behind the generated bindings to `FILE` from the same build; see
[Generated client bindings](sdk.md).
`vendor --archive FILE` writes one file in place of the directory.

`hirsel build -o PATH` creates the missing parent directories of `PATH` and replaces the
file there in one step. A relative `PATH` stays under the working directory: one that
leaves it through `..` is refused with `hirsel: cannot write PATH`. An absolute `PATH`
may name any directory you can write.
A build waits until the disk holds the file only when the output lies outside the working
directory. After a power cut an output inside the working directory may be incomplete. The next build
writes it again.

## Output kinds

The compiler always applies its optimizations. Every native function keeps its stack frame,
including leaves ([PACK-9](packing.md#pack-9-frame-information-and-the-pc-table)).
The root limit is optional.

`hirsel build` emits an executable by default (`--emit exe`). To publish a
recipe, use `--emit recipe --code-store DIR` without `-o`. Assembly with
`--recipe HASH` takes its target from the recipe. Combining it with `--target` fails with
`--recipe supplies its target`.
With `--json`, it writes a `hirsel-progress packed N` line to standard error each time a part of the
build is complete, and N only rises.
For ordinary programs the four [phone targets](embed.md#ordinary-phone-programs)
accept `--emit staticlib -o DIR`. Other ordinary builds refuse static libraries.
The standalone compiler refuses `--emit module`. Under `--product compute`, it accepts `--emit wasm` for
[Wasm compute](#wasm-compute) and `--emit staticlib` for
[native compute libraries](sdk.md#native-compute-library). See
[embedding](embed.md#emb-1-output-kinds) for embedded Place kits.

The [native options](#native-build-options) describe engine and target selection.

### Wasm compute

`build --target wasm32-unknown-unknown` (or `wasm32`), `--emit wasm` or
`--product compute` emits a freestanding Wasm32 module, written to `out.wasm`
unless `-o` names another path. Select at least one
public definition with the package manifest field `compute_exports`, for
example `compute_exports: Some(["ledger.read", "ledger.write"])`. Each name is
the dotted module and function path within the package. Repeated `--entry`
options with full definition paths select a different set for that invocation.
Repeated definitions fail validation. The build
derives entry IDs from sorted qualified definition identities and gives each
entry the same [role](#compute-export-roles).
The package manifest's [`compute`](hdata.md#compute) field declares the
module's memory, stack and cleanup extents.

The compiler encodes the module itself, with no installed compute kit,
external compiler or linker. Under `--product compute`, it also encodes
[native compute libraries](sdk.md#native-compute-library) directly with
`--emit staticlib --target TRIPLE -o DIR` on `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu`. A compute build accepts only `--target`,
`--emit` (`wasm` for Wasm32, `staticlib` for native), `--product`, `-o`,
`--entry`, `--state`, `--package-store`, `--locked`, `--frozen`, `--offline`
and, for a Wasm32 module, `--json`; any other option
exits 2 with `OPTION is unavailable for compute`. A Wasm32 module takes exports of
every [role](#compute-export-roles) with any codec types. A native library
takes stateless scalar call exports (immutable `u64` parameters and a `u64`
result) only, and a package that names a state type is refused there with
`a native compute library does not support stateful exports`.
`hirsel sdk ts` builds the same Wasm32 module and writes its
[TypeScript bindings](sdk.md#freestanding-compute-bindings). The bindings
accept any revision of that interface when the caller provides its exact
SHA-256 digest. The generated `artifact.js` exports the digest of the module
written alongside it.
`sdk swift --product compute` refuses to generate Compute bindings.

With a Wasm32 build, `--json` writes a size report to standard output. The
`result` lists the selected `exports` and `state`, the module's `sha256`, its
`raw_bytes`, and its `compressed` byte count at Zstandard level 9.
`retained_symbols` lists the module's code bodies and data blocks, each with a
`section`, a `name` and its `bytes`. A code symbol that comes from source also
has a `definition`, the full definition path; one that begins an export is named
`DEFINITION$entry`, and a closure or generated helper is numbered after the
definition that holds it. Symbols exclude section headers and the compute
descriptor, so their sizes add up to less than `raw_bytes`.

## Compute export roles

A Wasm32 compute artifact may name one **state type** `S`: a value of `S`
stays in the instance between calls
([compute call ABI v2](sdk.md#compute-call-abi-v2)). The package manifest
field `compute_state` names it, for example `compute_state: Some("doc.Doc")`,
as the dotted module and type path within the package. `--state DEFINITION`
with a full definition path names a different type for that invocation of
`build`, `sdk ts` or `compute parity`, beside `--entry`. With neither, the
artifact has no state type and every export is a call. Such an artifact, and
the call exports of an artifact that names a state type, are a full surface
and not a reduced mode: a pure function over values that cross the boundary
on every call needs no state type.

The role of each selected export follows from its signature and from nothing
else. No keyword or annotation marks a role.

| Signature | Role | Example |
| --- | --- | --- |
| No parameter of type `S`, result `S` or `Result[S, E]` | **open** | `pub fn open(peer: u64) -> Doc`, `pub fn restore(image: Bytes) -> Result[Doc, Corrupt]` |
| First parameter `mut s: S` | **step** | `pub fn apply(mut d: Doc, op: Edit) -> Result[Receipt, Refusal]` |
| First parameter `s: S`, unmarked | **view** | `pub fn window(d: Doc, range: Range) -> Window`, `pub fn snapshot(d: Doc) -> Bytes` |
| `S` nowhere in the signature | **call** | `pub fn digest(b: Bytes) -> Hash` |

An open makes the state. A step holds it through its `mut` parameter and may
change it. A view reads it and cannot write through it
([OWN-7](ownership.md#own-7-parameter-modes)). A call never sees it. There is
no export that ends a state: a machine ends when its host closes it, which
runs no guest code. A snapshot is any view that returns bytes, and a restore
is any open that takes them.

Admission checks the state type's shape and each export's signature here, and the code the
exports reach under [compute admission](#compute-admission). Each refusal names the
manifest field or the export's definition path, then the reason.

| Refused | Reason text |
| --- | --- |
| `compute_state` or `--state` names no type of the selected package, or a generic, resource, scoped or region type | `compute_state: expected a closed owned type` |
| The type is not `pub`, so the generated boundary cannot name it | `compute_state: expected a public type` |
| `S` holds a callable | `compute_state: state carries a callable in NAME` |
| `S` in a position other than the whole result of an open, the success type of an open's `Result[S, E]`, or the first parameter of a step or view. This covers `S` as a later parameter, inside another parameter or result type, as the error type of a result, and as both a parameter and the result | `state type outside the state position` |
| `take s: S` | `take state parameter` |
| A `mut` parameter that is not the first parameter of type `S` | `mutable export parameter` |
| A state type with no open among the selected exports | `compute_state: no open export` |

`S` never crosses the boundary, so it does not have to be `codec`, and it may name handles
compute lacks ([compute admission](#compute-admission)). Every
other parameter and every result follows the rules of a call: codec, owned,
synchronous, closed and free of generics, with one exception. A Wasm32 open
may take two leading owned `Secret` parameters, send first and receive second.
The [trusted SDK host](sdk.md#browser-packet-grants) supplies them as directional
traffic grants. The remaining arguments use the ordinary codec frame.
In an open's `Result[S, E]`, `E`
is such a result type. A nominal type that is not declared `codec` never
crosses with a guessed encoding: the export is refused with
`TYPE is not declared codec`, naming the parameter's or result's type.

## Compute admission

A compute artifact is admitted by the code its exports reach, not by the types that code names.

The **reached set** is the least set of function instances that holds each selected export, its
frame adapter and the codec functions of its boundary types, and, for each member, every instance
its retained code ([PROG-6](programs.md#prog-6-one-meaning)) calls, takes as a function value or
names in a codec descriptor, the initialiser of every constant it reads, and the finalizer and
clone function of every type its layouts use. A generic function is reached once per instance. The
set is the same at any job count.

A reached instance is refused when it may wait, when it is a foreign function, when its
retained code reaches `target.unsupported`, or when its retained code holds a
[runtime operation compute does not provide](core.md), a dynamic pack export call, a host file
buffer allocation, or an indirect call whose targets are not all reached functions.

A Wasm32 artifact with a directional grant open admits `schedule.import_traffic`,
`schedule.sealer`, `schedule.opener`, `schedule.retire`, `packet.seal_into` and
`packet.open_into`. The available traffic profile is TLS 1.3 AES-128-GCM/SHA-256.
Packet operations authenticate the seven-byte wire header and require empty
extra AAD. Secrets, schedules and packet handles stay inside the instance.
`compute parity` requires entries that can run with encoded arguments alone.

Outside the [boundary](#compute-export-roles) a type is never a reason for refusal. A record, a
variant, a parameter of a function that is not an export, a local and the state type may name
`Clock`, `UdpSocket`, a task, a channel end or any other handle compute lacks. No operation that
makes such a handle is admitted and none crosses the boundary, so an admitted artifact holds no
value of one: an `Option` of one is `None`, a `List` of one is empty, and a function that takes
one outright is never entered. Dropping a value whose type names such a handle releases nothing
for it.

Reach is not narrowed by that. A `match` arm that binds such a handle is retained and its calls
are reached:

```hirsel
fn phase_ns(timing: Option[Clock], prev: u64) -> u64 {
    match timing {
        Some(clk) => host.mono_ns(clk),
        None => prev,
    }
}
```

An export that reaches `phase_ns` is refused for `host.mono_ns`.

A reached instance that drops a `Served` or a `Call`, or a value whose type holds one, is refused
with `served ports require the task runtime`. Code that names a [port](provider-operations.md) and
is not reached is no reason for refusal, so an export may use `std.sim.world.plan`.

A refusal names the export, the reason, and the functions from the export to the one whose
retained code holds the refused instruction, each the function through which the next was first
reached:

```text
hirsel: local/app@1/main/tick: compute reaches unavailable runtime operation host.mono_ns
  local/app@1/main/tick -> local/app@1/main/hot_tick -> local/app@1/main/phase_ns at byte 412
```

The [authority ceiling of a dependency](packages.md#11-dependency-authority) is judged over the
dependency's checked definitions and does not depend on what a compute export reaches.

## Checking compute parity

`hirsel compute parity DIR --export DEFINITION --input HEX` builds the selected
compute exports from one source snapshot for the host native target and
Wasm32. The native participant is a host program made from the same
generated frame as the Wasm32 module. It runs in a child process, and an
unexpected exit of that process, a native engine fault included, fails the
command. It never counts as a guest outcome.
`--export` takes the same full definition path as `--entry`.
Repeat `--export` or `--input` to run each supplied input against each selected
export. An empty hex string encodes an empty argument frame.
`--max-steps N` and `--max-memory BYTES` set the per-frame step and logical
memory limits on both participants. They use positive decimal integers and
default to 20000000 steps and 33554432 bytes. `--max-memory` accepts at most
4294967296 bytes, the Wasm32 memory ceiling. The module itself has the fixed memory that
`memory_pages` in the manifest's [`Compute`](hdata.md#compute) declares, 128 pages (8 MiB) by
default. A frame that needs more stops with `HostMemory` whatever `--max-memory` says, and the
command then names that field.

`hirsel compute parity DIR --inputs FILE` reads a JSON array of objects with
`export` and `input` string fields. Each object names a full definition path
and a hex-encoded input for that export. If `--export` is also present, each
selected export must have at least one input and every row must name a
selected export. The current directory is the default for `DIR`.

An object of the `--inputs` array may be a **trace** in place of a single
pair. A trace has a `frames` array and, for a machine, an `open` object. `open` and each
element of `frames` hold the same `export` and `input` string fields as a
pair. `open` names an open export. Each frame names a step, a view or a call,
and its input is the argument frame without the state. A trace with an open
in `frames`, or with a step or view of an artifact that has no state type, is
an invalid request, and so is a step or view in a trace with no `open`.

```json
[{"open": {"export": "app@1/doc/restore", "input": "00"},
  "frames": [{"export": "app@1/doc/apply", "input": "0a01"},
             {"export": "app@1/doc/window", "input": "0000"}]}]
```

A trace may leave out `open`. Its frames are then calls only, and each
target runs them in order on one instance that holds no state. Such a trace
is valid for an artifact with or without a state type.

Each target runs a trace against one machine, in order, and the command
compares the open and every frame as it compares a pair. The Wasm32 side runs
each trace twice, under two distinct map keys, and both runs must agree with
the native run. If the open gives no machine on a target, every frame has the
outcome `NoMachine` on that target. After a failed step, every later frame
has the outcome `Retired` on that target. Frame zero is the open, and frame
numbers after it start at one.

Each pair, open and frame gets the same SEM-10 argument frame and the limits
selected by `--max-memory` and `--max-steps`. On both targets the credit of a
frame covers the state its machine holds. When a frame reaches either limit,
the command names the limit, its value and the option that raises it. The
command accepts at most `compute.wire_bytes` per frame (1 MiB by default). It
reports the first differing byte or the differing outcome for each pair and
each trace frame on stderr.
Input numbers start at one and byte offsets start at zero. It exits 0 when
all pairs and traces agree and 1 when any diverges. See
[freestanding compute parity](compute.md#freestanding-compute-parity) for the
outcome comparison.

## Updating foreign file pins

After intentionally replacing a native archive or a Wasm module in a local
package, run `hirsel pkg pin DIR [MODULE] [--json]`. Use `.` for the current
package. For example, `hirsel pkg pin ./codec audio.native` updates every
target of `audio.native` and leaves the other modules alone. Omit the module
to update all foreign files in the package.

Each changed pin gets one line in manifest order, `MODULE TARGET FILE OLD -> NEW`.
Both digests are full SHA-256 values in lowercase hex. A Wasm file has one
pin for all targets, printed as `all`. If every selected pin matches, the
command prints `no pins changed` and skips the write. With `--json`, read the
same report in `result.message`.

An unknown foreign module or an unreadable file stops the whole
[edit](packages.md#updating-foreign-file-pins) and names the problem.

## Checking packages

`hirsel check [package-dir] --gpu PLAN [--emit PRODUCT]` validates the
[selected shader product](gpu.md#plans-and-command-behavior).
Use this in an editor or CI when no output file is needed. It checks the
declared sources, links paired stages, and emits the product into the same
build cache used by `build --gpu`. Choose `--no-cache-write` for read-only
use. A successful JSON reply includes `result.accepted`, the product digest
and byte count, `result.gpu` and a null `result.artifact`. GPU checks support
pinned source trees, `--remote`, phase reports, metrics and tracing.

`hirsel check [package-dir]` checks a package and its tests and prints its
diagnostics ([PROG-7](diagnostics.md#prog-7-one-rule-one-site)). It exits 0
when the package is accepted, 1 when it has diagnostics, and 2 when the request
is invalid or the compiler could not finish the check. See the
[first-day test grant example](../FIRST-DAY.md#read-a-file) for
suite grants and per-test overrides.

For `check`, `build`, `run` and `sdk ts`, an absolute package directory beneath the
working directory means its path from there. One that leaves the working directory is refused
with `package path PATH escapes the workspace`.

When the checked directory holds an [App](app.md#app-2-discovery-and-selection) beside its
manifest, `check` enters each program that the App makes of a package it checks, whatever its
kind, with the function and the grants the App gives it, as `build` does. It refuses:

- an entry that does not match the grants its program keeps
- a manifest grant that every one of the package's programs leaves out, as `CAP-4`
- an App that does not check or evaluate, as `inspect` does

A package that the App makes no program of is checked with the entry and the grants of its
manifest, and so is one in a directory without an App. `check` does not look for an App above the
directory it is given, does not read one that a member holds when it checks the workspace above
it, and reads none with `--entry`. It asks for no approval and starts nothing.

When the manifest names `compute_exports`, `check` also refuses what a Wasm32 build of them refuses
under the [boundary](#compute-export-roles) and [admission](#compute-admission) rules, for the same
reason. An export refused only for `target.unsupported` does not refuse the package, because a
native compute build may admit it. `check` does not judge what only `--entry` or `--state` names.

At a workspace root, `hirsel check` checks every member in one session, including
the root package if present. `hirsel check --workspace [DIR]` requires a workspace
manifest in `DIR`, which defaults to the current directory. Name a member to
check it alone. Workspace requests follow the member order and exit rules under
[Workspace commands](#workspace-commands).

With `--json` it writes the [v2 envelope](#machine-output), with contract `read`. A refused
package sets `error.code` to `check_refused`. A request that cannot be made, or
a check the compiler could not finish for another reason, sets `error.code` to
`invalid_input`. A compiler resource refusal sets it to `compiler_resource_refused`,
with exit 2. `result` is null when the request could not be made. Otherwise it has these
fields:

| Field | Value |
| --- | --- |
| `accepted` | Whether every checked definition is accepted. The checked definitions are all those in the sources the request read; none is left out for being unreached from an entry. |
| `root` | The content root of the checked program. |
| `files` | The number of source files the request read. |
| `checked_definitions` | The number of definitions checked in the sources, including checks answered from cache. |
| `rechecked` | The number of bodies recomputed by the run that made this report. A body counts once, even when the check without the tests and the one with them both recomputed it. |
| `reused` | The number of bodies taken as an earlier check proved them. With `rechecked` it adds up to the bodies the check came to, each once. It is null when that is not known. |
| `invocation` | What this request did itself: `reused` is true when it answered with the report of an earlier check of the same sources, and `rechecked` is the number of bodies this request recomputed, 0 when `reused` is true. The other fields are always those of the run that made the report, so a repeated request keeps the earlier check's `result.rechecked`. A request with `--metrics`, `--report-phases`, `--self-profile`, `--generate-trace` or `--entry` always checks, from the saved proofs, and its report answers no later request. |
| `source_bytes` | The total size of the source files in bytes. |
| `image` | Null. `check` loads no library image. |
| `native` | Null. `check` builds nothing. |
| `reachable` | Null. `check` does not walk a program from an entry. |

An ordinary `check` of sources the same compiler has already checked reuses that report, whether it
accepted or refused the package, unless the App now makes other programs of the package. A request with `--entry`, `--metrics`, `--report-phases`,
`--self-profile`, `--generate-trace` or a `--set` root limit always runs, and so does one after a
check that could not finish.

Refusals, compiler gaps and resource limits appear in top-level `diagnostics`.
The envelope's `next` lists deduplicated `explain` actions for catalogued rules
and a `fix` action when a single safe fix applies.

`hirsel check [package-dir] --against REV|live[:GROUP]` also plans the
package's schema against a [catalog snapshot](cli-tools.md#store-commands) of a Store, as
`hirsel store rehearse --snapshot` does: the release built from the working
tree runs the planner `Migrate` runs on the snapshot and writes no store. The
package must be a Place. `--against` refuses `--metrics`.

- **`REV`**: a Store written by the package at the Git revision REV of the
  repository that holds it; the package must be a Place there too. The command
  builds the release at REV from a copy of that revision's tree and has it
  declare its schema on an empty store and write that store's snapshot. It
  prints `schema: against a Store written at REV (OBJECT); exact only for a
  Store whose rows were all written there`, where OBJECT is the first 12
  characters of the object name REV resolved to. That snapshot has no rows, so
  a Store that holds rows written by earlier releases can be refused where
  this plan is accepted, and the plan reports no SE301 and reads and writes 0.
  A revision whose name is `live` or starts with `live:` is written by its
  full ref or object name.
- **`live[:GROUP]`**: the Store a served group writes, and the authority. The
  command asks the host of the workstation's default context (as `hirsel
  deploy` picks it) over its operator socket for the group's snapshot, which
  its serving place takes at its Store's head while it serves (`hirsel store
  snapshot --state DIR --group NAME`), before it builds anything. GROUP is a
  name, or `NAME@INCARNATION` to require the serving incarnation; with no
  GROUP, the group the context pins. It prints `schema: against the live
  Store of GROUP (incarnation N), taken at its head while it serves; this is
  the authority`. The snapshot holds each collection's row count, not its
  rows, so the plan still reports no SE301 and reads and writes 0. A host
  that does not answer the snapshot ends the check with the operator refusal
  (a cold group is `Conflict`, exit 2, naming its store directory; a deploy
  or backup in flight is `Busy`, exit 75; no listening host is
  `Unavailable`, exit 75).

It then prints the plan as `store rehearse --snapshot` prints it. It exits 0
when the plan has no refusal and as the release does when it has one
(nonzero). A Store of another platform (its format word or Describe version is
not this release's) has no plan: the check prints no report and refuses with
the release's `new store: ` text, which ends `no upgrade exists; this release
needs a new Store`, never as a schema difference (nonzero). It exits 1 when
a build has diagnostics, which are printed; 104 when the package is not a
Place; and 2 when REV cannot be read, or when no context is
configured or GROUP contradicts it.

With `--json` and `--against` the document's `result` has `against`, with the
`revision` as given and the `object` name it resolved to, or, for `live`, the
`group` and the `incarnation` the host answered for; and `report`, the plan's
text. `error.code` is `schema_refused` when the plan has a refusal,
`new_store` when the Store is of another platform,
`check_refused` when the working tree's package has diagnostics,
`reference_refused` when the package at REV has diagnostics or its release
writes no snapshot, `not_a_place` when the package is not a Place, and the
operator refusal's class when the host does not answer the snapshot.

`hirsel fix [package-dir] [--maybe] [--placeholder] [--max-rounds N] [--dry-run] [--fixture NAME=DIR]` applies the
fixes of a package's diagnostics to its files and checks it again, as
[Applying fixes](diagnostics.md#prog-7-one-rule-one-site) specifies. It applies
`safe` fixes only. `--maybe` also admits `maybe` fixes and `--placeholder` also
admits `placeholder` fixes. `--max-rounds N` sets a positive limit on applied rounds (default 5). It writes only source files of the workspace's own
packages and their `hirsel.hdata`, where a `safe` fix adds a missing grant.
It checks each round's changed files together before it writes any of them, and
writes nothing of a round that check refuses. After a run that wrote files, a
last `check` request reads the files again. The command exits as `check` does
for the files it leaves.

A test is judged by the grants its own run gets, its `tests.runs` entry
included. A missing grant gets a `tests.grants` fix only when no `tests.runs`
entry replaces that test's grants; otherwise the diagnostic names the entry and
offers no fix. `--fixture NAME=DIR` checks tests with fixture NAME bound, as
`hirsel test --fixture` binds it.

`--dry-run` makes the same rounds and checks and writes no file, `hirsel.lock`
included. Its diagnostics and exit are those of the files the run would leave.

With `--json` it writes the v2 envelope. Its contract is `execute`, and the
outcome effect is `committed` when a file was written and `none` otherwise.
With `--dry-run` the contract is `plan` and the effect is `none`. `result` is
`{ check, fix }`: `check` is the `check` result of the files the run leaves or
would leave, and `fix` is the applier's report, with the grant lists it
changed and any round it refused.

## Building packages

`hirsel build [package-dir]` checks a package, walks it from its entry and
builds the output its options select. It checks every definition in the
package's sources and in the sources of the packages the request supplies,
whether or not the entry reaches it, and a refusal of any of them refuses the
build: the build checks exactly the sources `check` checks, apart from the
package's tests, which only `check` and `test` read, and its [compute exports](#checking-packages),
which a build for the host does not select. A build also refuses a function
whose machine frame is past the ceiling of
[FAIL-17](failure.md#fail-17-stack-exhaustion). The frame depends on the target
and the build options, so `check` does not report it. `run`, `dev` and every
other command that builds follow the same rules. `hirsel build` exits as `check`
does, 1 when it refuses such a frame, and 2 when the build stopped for another
reason after an accepted check. `run` and `test` exit 1 when they refuse such a
frame or one of the package's [foreign files](foreign.md), and 70 when the
compiler, the linker or the launcher fails. `build` and `run` exit 1 for an
`--entry` outside the package.

To build a target-specific C archive, generate the header with `hirsel inspect . --foreign-header MODULE`.
See [One program, several platforms](../building.md#one-program-several-platforms) for the recipe.

With `--json` it writes the [v2 envelope](#machine-output), with contract `execute`. The outcome kind is
`Built`, with effect `committed` when the build delivered its output and `none`
otherwise. A refused package sets `error.code` to `build_refused`. A request
that cannot be made, a check the compiler could not finish, or a build that
stopped for another reason sets `error.code` to `invalid_input`. A compiler resource
refusal sets it to `compiler_resource_refused`, with exit 2. `result` is null when the request
could not be made. Otherwise it has the fields of the `check` result, with
these differences:

| Field | Value |
| --- | --- |
| `native` | On a successful native source build, includes `backend`, `plan`, `identity`, the runtime digest `runtime_sha256`, `compiled` and `reused` counts and the executable's [`policy`](#embedded-policy), or null when the output has none. Null when the package was refused or the build stopped. |
| `reachable` | The walk from the entry: `bodies`, `declarations`, and the first stop of each refused definition as `first_stops`, counted by construct in `census`. The walk decides what is built, never what is accepted. |

Use `--emit-evidence --json` on a local x86-64 Linux package executable for
build evidence. Omit `--emit`, `--recipe`, `--remote`, workspace selectors,
`--product`, `--image`, `--show-settings` and `--manifest`.
`result.native.evidence.whole_stack` then has one row in `rows` for each linked function, sorted by
`function`:

| Field | Value |
| --- | --- |
| `compiler_revision`, `target_cpu`, `runtime_abi_revision` | The compiler, the processor level and the runtime that the row holds for. |
| `function`, `body_digest` | The function's name, and the SHA-256 digest of its machine code before the link. |
| `grants` | The capability types among its parameters. |
| `noalloc`, `waits` | Whether it is declared `noalloc`, and 1 when the instance may wait or else 0. |
| `body_steps` | The places in its body that charge work. |
| `free_call`, `small_task_leaf` | Whether a call to it charges nothing, and whether it runs without a stack check. |
| `ir_counts` | The `calls`, `drops`, `ticks`, `places`, `reads`, `stores` and `branches` in its body. |
| `frame_bytes`, `code_bytes` | Its static frame and its machine code. |
| `homes` | The registers it `saves` because a call destroys them, the places it `loads` them back, and the values left `unhoused`, in memory. |
| `runtime_import_classes` | The kinds of runtime function it calls: `Pure`, `Metered`, `Task` and `Provider`. |
| `remarks` | The optimizations that native selection missed, each as `KIND: REASON`. |

A build writes no [debug bundle](../debug-bundle.md); `hirsel debug bundle` does.

`--withhold AT=GRANT` builds a recipe without one grant that the manifest lists. `AT` is the grant's
place in `program.grants`, from 0 and with directories counted, and `GRANT` is how a review spells
it, as in `--withhold '1=Clock'`. Repeat the option in rising order. The build fails when the
manifest has no grants of its own, when `GRANT` is not what stands at `AT`, or when the entry takes
a grant it leaves out. It needs `--emit recipe`. An App narrows its members with
[`app.grants`](app.md) instead.

### Replay requests

`hirsel build PACKAGE --replay-request-out FILE` builds an executable and writes a replay request for
it. `hirsel build --replay-request FILE` makes that build again:

```sh
hirsel build app --locked -o app.bin --replay-request-out app.replay
hirsel build --replay-request app.replay -o again.bin
```

The request holds every byte that the compile reads: the manifests, `hirsel.lock`, the source of each
package and the grants. It also states the contract those bytes give: the compiler, target, CPU,
build options, packages, grants, and the path and SHA-256 of each file. A replay reads no
workspace file, runs no workspace task and fetches nothing. Later edits to the workspace do not
change its output.

A replay checks the manifests against the lock, and each package against its pin, as every build
does. It then works out the contract again from the held bytes and refuses a request that states
anything else. It also refuses a request that is damaged, lacks a file, has another version or comes
from another compiler. The caller chooses whether to review a replay.

A replay takes only `-o`, `--json`, `--review`, `--plan`, `--store`, `--local`, `--no-remote-cache`,
`--no-cache-write`, `--timeout` and `--compile-timeout`. The request decides the rest. A build with
no `hirsel.lock`, with foreign code, a guest image or an Exec policy file, or with an option that a
request cannot carry, writes no request.

### Selected assembly

`hirsel build PACKAGE --selection FILE` uses the machine code in a selection from
[`hirsel optimize select`](cli-tools.md#optimize-commands) in place of the code the compiler
makes for that function. Repeat `--selection` for more functions. Nothing else activates a
selection: no manifest, dependency, directory or environment variable does.

A selection made [from a Lean proof](cli-tools.md#code-with-a-lean-proof) also needs that proof.
Give it with `--proof FILE`, and repeat it for more proofs. The build puts the proof together from
[its files](cli-tools.md#the-files-of-a-proof), applies the theorem to the function as it is compiled
now, and has Doppio check all of it, on every build. It fetches none of those files.

The build compiles the function again, proves the selected code again and compares it, and the
failure records after it, with the bytes in the finished executable. What the selection file says
about itself counts for nothing. The code of the other functions may come from the
[user cache](#portable-compilation-cache), as in a build without `--selection`. The build changes nothing there
and keeps no verdict, so it proves everything again each time, and a later build without
`--selection` gives the compiler's own executable. It fails, with no output, when:

- the function's lowered body, signature, package, target, ABI, processor features or own code
  differ from the ones in the selection
- the function is gone, is not called, or has no code of its own because it is embedded in its
  callers
- the check finds an input for which the code does something else, or can't decide
- two selections replace the same function
- a proof belongs to no selection, is rejected by Doppio, or is about other code or another
  computation
- a proof or a part of it is missing or damaged, or Doppio gives no verdict on it. The build then
  exits 3, and the selection may still be good

`--selection` needs a build of a package for x86-64 Linux, or a
[recipe](#selected-assembly-for-a-recipe). It goes with none of `--emit`, `--remote`,
`--workspace`, `--member`, `--product`, `--image`, `--inputs`, `--show-settings`, `--manifest`,
`--store`, `--emit-evidence`, `--prof-markers`, `--disable-pass` and `--target-cpu x86-64-v3`, and
with `--code-store` only for a recipe.

With `--json`, `native.assembly` has a row for each replaced function:

| Field | Value |
| --- | --- |
| `package`, `function`, `instance` | The function, and the digest of its lowered body. |
| `disposition` | `replaced`. |
| `original`, `selected` | The digests of the compiler's code and of the selected code. |
| `plan` | The build plan the code was made for. |
| `file_offset`, `bytes` | Where the executable has the code, and its length. |
| `verification` | `established`. Any other verdict fails the build. |
| `derivation`, `method`, `scope`, `assumptions` | How the code was established: `translation-validation` compares it with the lowered body, `theorem` had a proof checked, and `stock-reencoding` rebuilds the compiler's own code with other encodings of the same instructions, listed in `choices`. |
| `proof` | For a `theorem`, the SHA-256 of the proof's file, which lists the SHA-256 of each part. |
| `unchanged_inline_copies` | The functions that embed a copy of this one, which stays as the compiler makes it. Null for a recipe, which doesn't record them. |
| `performance` | `unmeasured`. A shorter function is not always a faster one. |

#### Selected assembly for a recipe

`hirsel build --recipe HASH --code-store DIR --selection FILE` replaces code in the same way when
it builds a published recipe. Make the draft from that recipe with
[`hirsel optimize extract --recipe`](cli-tools.md#optimize-commands). The build changes nothing in
the code store, and a later build without `--selection` gives the recipe's ordinary executable.

A recipe is built with one of two plans, which the draft and the selection name:

| Plan | Used for |
| --- | --- |
| `standalone` | A program that is linked alone. Its code never checks the stack, so it calls nothing recursively and its deepest chain of calls takes at most 1 MiB. |
| `runtime` | A program that runs in the runtime's shell, as one with grants does. |

Code for one plan is refused with the other, and so is code from a source build. The message names
both plans. These are refused too:

- a function whose code refers to the runtime or to data. With the `runtime` plan that is every
  function outside `core` that checks the stack
  ([FAIL-17](failure.md#fail-17-stack-exhaustion)), because the check refers to the runtime
- other code for a function of `core` or `std`, which may have to run in constant time. It takes
  only other encodings of the same instructions
- `--proof`, because a recipe has no checked definition that a proof could be about
- a recipe for another target than x86-64 Linux, or one that this build can't link

### Embedded policy

Every program that `hirsel build` links carries the
[policy record](exec.md#exec-11-a-standalone-executable-carries-its-policy-record)
of its grants: rules only, with no environment value, working directory, secret
or open resource of the build. A `Dir` path the publisher wrote is a rule, so it
is included. An `Exec` policy file's path and a secret's location are not.

`hirsel build` prints the policy on standard output when the program takes
anything besides `Stdin`, `Stdout`, `Stderr` and `Args`, and `--json` always
includes it. `hirsel inspect --binary FILE [--json]` reads it back from the
file. It takes no other option. It runs nothing from the file and opens
nothing the policy names, so it works for any supported target on any host.

With `--json`, `inspect --binary` puts in `result` the same object that the
build puts in `native.policy`:

| Field | Value |
| --- | --- |
| `target` | `linux-x86_64`, `linux-arm64` or `darwin-arm64`. |
| `entry` | The definition path of the entry. |
| `process_mode` | `none`, `fixed_profiles` or `host_commands`. |
| `filesystem_root` | Whether a `Dir`, `ReadOnlyDir` or `DirView` grant has an absolute path whose text resolves to `/`. |
| `child_authority` | What the mode lets a child do: `none`, `named_profiles`, or `os_user` for the whole authority of the user who runs the program. |
| `grants` | One row for each grant, with its `origin`, `name` and `scope`, in the record's order. `origin` is `root` for a grant the application's manifest declares and `build` for one a `--grant` gives. |
| `disclosures` | One row for each [disclosure rule](secret.md#secret-7-plaintext-delivery): `origin`, `recipient` (`stdout_plain` or `host_stdin`), `role` (null for `stdout_plain`), `sources` (a list of the [rule's sources](secret.md#secret-7-plaintext-delivery)) and `warning`, which says who receives the plaintext. Empty for a program that discloses nothing. |
| `secret_fns` | One row for each [`secret fn`](secret.md#secret-2-protected-invocation) that the file links: `right`, the right that a secret names to let it read, and `sha256`, its [code hash](secret.md#secret-2-protected-invocation), which covers the function, every function it can reach and the constants they read. It is read from the file's [`.note.hirsel.secret-fns` section](exec.md#exec-11-a-standalone-executable-carries-its-policy-record), not from the policy record, and no build or run is refused for it. |

A file with no policy, more than one, or a policy that is malformed or
contradicts itself is refused with exit 1. The policy is what the file says about
itself. It does not prove who built the file, or that the code obeys it.

`hirsel build --recipe HASH --json` builds from a published recipe without
checking source. Its `result` is `{ accepted, native }`.
`hirsel build --emit recipe --json` publishes the recipe and does not build.
Its outcome kind is `Published` with effect `committed`, and its `result` is
`{ recipe }`, the recipe's hash.
Both refuse the options that measure, order or instrument the compile of an executable:
`--report-phases`, `--report-frames`, `--self-profile`, `--generate-trace`, `--metrics`,
`--randomize`, `--prof-markers`, `--target-cpu`, `--disable-pass` and `--logical-charge-report`.
`--recipe` also refuses every
`--set` except `build.recording` and `host.remote.*`.
`--recipe` takes [`--selection`](#selected-assembly-for-a-recipe).

### Workspace commands

For a package in D, `hirsel check D`, `hirsel build D` and `hirsel test D` accept
`--workspace-root DIR`. The [workspace search](packages.md#3-finding-the-workspace) includes
DIR and stops there, both when choosing the lock and when reading the package. DIR must be D
or a directory above it. For example, `hirsel test copy/site --workspace-root copy --frozen`
can use a workspace in `copy` without reading a manifest above the copy. The option refuses
`--workspace`, `--remote`, `--inputs` and `--recipe`.

`hirsel check --workspace [DIR]`, `hirsel build --workspace [DIR]` and
`hirsel test --all --workspace [DIR]` run the
request across the workspace whose root manifest is in DIR, the
current directory by default, in one compiler session. A DIR without a
workspace record is refused. The members are the root's `members` in the
order listed, after the root itself when its manifest also has a package
record ([packages](packages.md#4-workspaces)).

Each member is checked, built or tested with the same options as a direct
request on `DIR/MEMBER`. A
build delivers its executable to `program` in the member's directory. A
member's outputs are the same bytes as that member's request alone, on any
number of jobs. The members share the session's exact derivations, so the
parse, resolution and materialized instances of a package that several
members supply are made once, and their check, instance walk, code generation
and link run on the `HIRSEL_JOBS` threads at once.

`--generate-trace FILE` and `--metrics FILE` hold one compile, so a check or build of a workspace,
with `--workspace` or from its root, takes them only when it has one member. With any other number
it exits 2 before it compiles; select a member by its directory instead. A `hirsel test --workspace`
trace covers the whole run.

A signal that ends `hirsel test`, such as Ctrl-C, also ends the test programs it started. On
macOS SIGKILL is the exception: a test program that is running then can stay behind.

`hirsel test --all --exact TEST --expect-try-sends DEFINITION=N` runs one local
Linux native test without reading or writing cached verdicts. Both paths are
fully qualified. The test must pass and make exactly `N` explicit
`channel.try_send` calls on channels created in `DEFINITION`. The count includes
unsuccessful attempts and excludes blocking sends. `N` must be positive.
An unknown or ambiguous channel creator is refused.

`hirsel test --all --workspace --exact DEFINITION` routes each fully qualified definition to
its workspace member by package name and major version. Repeat `--exact` to select tests
in one or several members. Repeating a definition selects it once. Members with no
requested definition are skipped. The command refuses malformed paths, unknown definitions,
and definitions outside the workspace. With or without `--workspace`, an `--exact`
definition that exists but is not a test of its package is refused with status 2, naming
the selector. `--locked` checks the same workspace lock as a package-directory invocation.
`--filter TEXT` selects the tests whose definition path contains `TEXT`. Repeated `--filter`
options select the union: a test is selected when its path contains any of them, and a test
that several match is selected once. `--filter` applies to each member and intersects with
`--exact`. A member with no matching test instances is skipped and shown as `skipped: no
matching test instances`; if no member runs a test or refusal case under `--failed`, execution
exits 2. Each filter must match a checked test allowed by the exact selectors, before failure
history is considered. A filter that matches no such test in any
member, or in the one package of a direct invocation, is refused with status 2 naming that
filter, whether or not the other filters match. Both package and workspace invocations refuse before running
any test. To select one
package, pass its directory to `hirsel test`.

The command prints each member's standard output after a line `== MEMBER`,
and its standard error, in member order. `test` runs each member's tests
after printing its output, one member at a time. A member that fails, or
whose request panics (status 101), leaves the others to finish. A last line
on standard error, `hirsel: members that failed: MEMBER (exit CODE), ...`,
names each member that exited nonzero, and the command exits with the first
such member's code, or 0.

A member whose native modules have no [archive for this system](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking) is not run, and
its missing grants don't stop the command. The others run. The command reports each selected
test of that member as not run, with the FFI-3 reason, and exits 1. In JSON the member has the
status `not_run` and a `reason`, and so do its tests. A member that can run but lacks a grant, or
whose archive is damaged or out of date, still fails.

`hirsel test --all --workspace --list` lists every member in manifest order and gives a
reason for each skip. `--json` writes one document with `mode: "list"` and a
`members` array. Each row has a directory path in `member`, a `status`, and
a `tests` array. Skipped rows give a `reason` of `no_test_suite`, `not_selected`
or `no_matching_tests`. A member whose listing fails has status `failed` and an
`exit_code`. Diagnostics go to standard error. Listed members have status `listed`.

`hirsel test --all --workspace --json` writes one document with `mode: "run"`,
an overall `passed` boolean, and a `members` array in manifest order.
Completed members include the same `tests`, `summary` and optional coverage or
reach report as a package run. A passing test row with `source: "executed"`
records a fresh pass. A row with `source: "cached"` records a reused pass.
Each member has a `member` path and a `status` of `passed`, `failed`, `not_run` or
`skipped`. All but skipped members give an `exit_code`. Skipped members give a `reason` of
`no_test_suite` or `not_selected`. Skipped members and members that fail
before reporting any verdicts have an empty `tests` array. The exit code
and standard error follow the workspace rules above.

Workspace JSON is available for tests, including
`--explain` and `--link-only`. `--workspace` refuses
`-o`, `--entry`, `--recipe`, `--inputs`, `--against`, `--emit`,
`--metrics`, `--manifest`,
and `--logical-charge-report`, which name one package or one output.

### Inspecting GPU declarations

`hirsel inspect --gpu [--interface] [--module gpu] [--filter TEXT] [--json]`
lists the device types and function overloads available to [GPU code](gpu.md).
It requires the toolchain's pinned `hirsel-gpu` program. It works outside a package
and needs no plan, shader source or graphics device.

```console
$ hirsel inspect --gpu --filter vec2
gpu@1/gpu/vec2	pub fn vec2(x: f32, y: f32) -> F2
  /// Build an F2 with x and y in order, for example a texture coordinate.
```

In the v2 JSON reply, `result.modules[0].items` holds each matching
declaration with its `signature` and `doc`. The `--filter` option also searches
the documentation. The field `result.compiler` gives the same SHA-256 digest as `result.gpu.compiler`
on a GPU build. A filter with no matches yields an empty `result.modules` array.
GPU inspection refuses `--source`, `--libraries` and other inspection targets.

### Inspecting source

`hirsel inspect --source` prints source text where `--interface` prints signatures. It takes the
same package, core and std operands and `--module`, `--filter` and `--json`. Each top-level declaration, private ones
included, is printed whole with its documentation comment and attributes, after a
`// FILE:LINE` line. `--filter` reads a declaration's path, documentation, attributes and
signature, not its body. FILE is relative to the library root for `std` and `core`. With
`--json`, `result` has the `package` and its `declarations`, each with a `definition`, `path`,
`line` and `source`. A selection with more than 65536 bytes of source is refused with exit 1 and
its size, before any of it is printed. The package need not check.

### Comparing checked effects

Save the effects of the production sources of one package. After editing a body or a
callback, compare the next check with that file.

```console
$ hirsel inspect . --effects --save before.effects
$ hirsel inspect . --effects --since before.effects
local/app@1/main/append  allocate  no -> may  direct  list.push at main.hirsel:4:10
local/app@1/main/fill  allocate  no -> may  transitive  local/app@1/main/append at main.hirsel:8:5 -> list.push at main.hirsel:4:10
```

`hirsel inspect DIR --effects` checks the package without executing it. It reports private and
public functions by full definition path. A direct cause names an operation. A transitive
cause follows a shortest path through checked calls, including generic specializations,
known callbacks and cleanup. The report follows invocations. Passing a function to a helper
that never calls it adds no effect. A callback with no known target retains its callable
bound for waiting and can leave allocation unknown.

`wait` reports the checker's suspension effect. `allocate` reports possible
[budget admissions](budgets.md#mem-21-admission) found at checked operations and calls.
`no` means the inspection found no such site. Only a declared
[`noalloc`](language.md#lang-8-signatures) promise gives the language guarantee.
Neither row measures execution or counts host allocations. A violation of `nowait` or `noalloc`
still fails checking and leaves the saved file untouched.

`--save FILE` writes a binary summary after a successful check. `--since FILE` reads it
without changing it. The comparison ignores source line changes and reports both directions
of each effect change. A new or removed definition has `unknown` on its missing side. An
unreadable file, invalid summary or different package is an error. A change alone exits 0.
With `--json`, `result` contains `package` and `effects`. Each row has `definition`, `effect`, `change`, `before`, `after`, `origin` and `path`. An unchanged comparison has an empty list.

### Library sources

`--libraries ROOT` names a library root: `ROOT/core`, `ROOT/std` and, under
`ROOT/programs`, toolchain package sources. `test` and `check` compile `ROOT/std`, whose manifest
names its files, as `std`, and print a diagnostic in it at its own file and line. Its contents
key what they compile, and a recorded pass answers only for a test that reaches the same code. An
edit of `ROOT/std` does not start another `--watch` run. `fix`,
`build` and `run` refuse a `ROOT/std` file that differs from this toolchain's std, and
`test --remote` does not take `--libraries`. Core is compiled into the toolchain, and no compile
reads `ROOT/core`. When it differs, `test` and `check` say on stderr that they use this
toolchain's core, and a `ROOT/std` that needs a newer core is refused for the name it does not
find. Testing an edit of core takes a toolchain built from the edited tree.
`inspect --std` prints the
standard library this toolchain holds, or `ROOT/std` with `--libraries`; `inspect --core` prints
the core library in the installed toolchain directory, or `ROOT/core` with `--libraries`.
`inspect std.MODULE` and `inspect std.MODULE.NAME` are short for `inspect --std --module MODULE`
and `inspect --std --module MODULE --filter NAME`; `core.` selects core the same way. The longest
module path that begins the operand is its module. A file or directory of that name wins, and
a name that matches no declaration is refused. Every command that
resolves a package (`check`, `fix`, `build`, `run`, `test`, `inspect`, `lock`, `update`, `remove`,
`pack`, `vendor`, `publish` and the others that take `--libraries`) binds toolchain packages by one rule:

- A toolchain package the closure binds, whether a member's `Toolchain` dependency or a
  published library's toolchain binding, resolves to `ROOT/programs/NAME` when that
  directory exists, with its path dependencies there. Only a package the root does not
  hold resolves to the installed copy. `ROOT/programs/hirsel.hdata` names its source
  workspace; without one, the packages `ROOT/programs` holds form it.
- A held package that cannot stand in for the binding is refused, naming the package and
  the reason, and the request exits 2: a directory without a readable package manifest,
  a manifest of another package or another major, a path dependency on a package the
  toolchain does not supply, or dependencies that differ from the installed package's.
  The installed copy never answers in its place.

A package supplied this way keeps its toolchain lock row and is not a workspace member. A
workspace member that a build reaches by path from `ROOT/programs/NAME` stays a member, and the
build's recipe records it as the toolchain package it is.

### Request settings

`hirsel check`, `hirsel build`, `hirsel test` and `hirsel run` take
`--show-settings`. The command prints its decoded settings and exits before
reading package sources, resolving dependencies, or opening the stores. The
preview includes the target, engines, explicit grants, lock mode,
paths and launch settings selected by the command line and user configuration.
Settings determined by the package or the selected entry are resolved when the
command runs. `--json` puts the same settings in the CLI envelope's `result`.

`grants` lists one object per command-line grant, ordered by kind. All directory
forms stay together in their original relative order. The command's own decoder reads them, so a grant that `build`, `run` or `test` would refuse
is refused here with the same message. An object starts with `kind`, and these kinds add
fields:

| Kind | Fields |
|---|---|
| `Dir`, `InstalledDir`, `DirView` | `path`, `access` (`read_write` or `read_only`), and `rights` for a view |
| `LaunchDir` | `parameter`, `access` |
| `Net` | `rules`, one text per rule |
| `Env` | `names` |
| `Exec`, `InstalledExec` | `policy` (the file), `profiles`, `identity` (the digest of the selected profiles) |
| `LaunchExec` | `profiles`, `identity` |
| `Secret`, `Cred` | `parameter`, `source` (`file`, `sealed`, `env`, `sts` or `imds`), `policy` |
| `Cores` | `count` |
| `Foreign` | `interface` |
| `UnixClient` | `path` |

The source of a `Secret` or `Cred` is not opened, and its path, role or key name is not
printed. `inspect --binary` shows a manifest's `Secret` that the program holds no source for with
a scope that starts with `unbound`. An `Exec` policy file is read because its rules decide whether the grant is
valid. `test` compares the typed grants with what each test declares, so it reads no policy
here and prints no `identity`.

The native preview reports `result.native_build` in JSON. Compare its
engine, target, ABI, runtime policy, linker and tools
with the build's `result.native.plan` ([native selection](programs.md#prog-10-code-addresses)).

## Native build options

`hirsel build MEMBER --gpu PLAN -o FILE` compiles the ordered Hirsel sources in a
[GPU plan](gpu.md#plans-and-command-behavior). The plan selects the stage,
entry and product. Choose raw SPIR-V, MSL, WGSL, native bindings or a
[linked product](gpu.md#linked-metal-vulkan-and-webgpu-products) with a
reflected interface and source locations. The same
request works with a Codebase source tree, the build store, phase reports,
metrics, tracing and a matching remote builder. With `--json`, read
`result.gpu.origin` for the source of the bytes, `result.gpu.compiler` for the
shader compiler pin and `result.sha256` for the artifact digest. A remote
result also records `result.gpu.remote_cache` as `hit` or `miss` for the
initial signed lookup.

There is no option
to choose a code generator, C compiler, sysroot, emulator or embedded line table.
Cross-build with `build`. Local `run` requires the host target.

On a Linux host `test --target` accepts the other Linux target when the toolchain
has its shell. The kernel executes each test program through its `binfmt_misc`
handler, such as QEMU's, which needs the `O` flag (open the binary for the
interpreter). Without a handler the command fails and names it. `--entry`,
`--coverage` and tests that take `Exec` require the host target.

`test --link-only` links the tests and starts none, so on any host it accepts
every target whose shell the toolchain has and needs no handler.

| Target | Linker |
|---|---|
| `x86_64-unknown-linux-gnu` | `direct` |
| `aarch64-unknown-linux-gnu` | `direct` |
| `aarch64-apple-darwin` | `direct-darwin` |
| `x86_64-pc-windows-msvc` | `direct` (native PE32+ standalone emission) |

A Windows program is a console program, so Windows opens a console for one that starts without.
`hirsel build --no-console` makes a program that never gets one, for an application with windows
of its own. Its standard streams are those that its parent gives it. The option needs the target
`x86_64-pc-windows-msvc`.

`--runtime` selects a compatible shell for an executable build, recipe
assembly or `test --entry`. It cannot add recording support. Recipe assembly takes the
shells a source build for the recipe's target takes: one that the installed toolchain pins,
or for another target one that matches its descriptor. It refuses any other before it writes.
`--set build.recording=false` is valid for local source builds and runs.
On Linux x86-64, `--set build.recording=true` selects the recording shell for
[supported programs](../recording.md#recording-builds). `hirsel run PACKAGE --record PATH`
also enables capture, as `hirsel test … --record PATH` does for one selected test. Replay the
retained image with `hirsel tape replay PATH`.

`hirsel build --target-cpu x86-64-v3` compiles for x86-64 processors of the `x86-64-v3` level,
which have AVX2, BMI2 and FMA. It needs the target `x86_64-unknown-linux-gnu`.
`--target-cpu baseline`, the default, runs on every processor of the target.

`hirsel build --disable-pass NAME` compiles without an optimization pass, to measure what the
pass does. Repeat it, or separate names with commas. `HIRSEL_DISABLE_PASSES` holds such a list
too, and a build leaves out the passes that either one names. The passes are `promote`,
`rewrite`, `reuse`, `loops`, `vectors`, `unroll`, `loop_tests`, `reuse_after_unroll` and
`doubled`. The executable does the same as any other build of its sources.

Both options change the build identity, so no build reuses the code of one that chose otherwise.
Neither `x86-64-v3` nor a left-out pass goes with `--recipe`, `--emit recipe`, `--remote`,
`--code-store` or `--selection`. `--disable-pass` also refuses `--emit-evidence`,
`--report-frames` and `--prof-markers`. An unknown processor or pass is refused.

Use `--code-store DIR` to reuse authenticated native members. The checker
still discovers the definitions for the current request. `DIR` may be absolute or
begin with `../`, for `--emit recipe` too, when it passes through the working directory
or the user cache root.
The user cache root is an absolute `HIRSEL_CACHE_DIR`, else `$XDG_CACHE_HOME/hirsel` if
`$XDG_CACHE_HOME` is absolute, else `$HOME/.cache/hirsel` if `$HOME` supplies
an absolute path. A build that needs the user cache refuses if none is
available. The content store is `store` beneath that root (`packages` holds
fetched packages, `guest-archives` holds guest archives and `machine-proofs` holds what
[proofs about machine code](cli-tools.md#the-files-of-a-proof) share). Every command
that reads `HIRSEL_CACHE_DIR` refuses a relative value with
`HIRSEL_CACHE_DIR must be absolute`; it never resolves it against the working
directory, so `cache clean` and `cache gc` act on the same tree wherever they
run. An explicit
`--store DIR` selects a request store. An accepted `check` or `build` also puts there the
sources it read, and a `build` the linked objects; without `--store` neither is stored. A build keeps checked code objects in
packs that a MAC under the user's store key vouches for. The key is
`hirsel/store.key` under an absolute `$XDG_STATE_HOME`, or
`$HOME/.local/state/hirsel/store.key`, created on first use. A cache directory
copied from elsewhere fails its MAC and is a miss.

### Build reports

`hirsel build --report-phases` reports how long a native build spent in each phase, in
monotonic nanoseconds and in this order:

| Phase | The time spent |
| --- | --- |
| `packages` | Resolving registry versions and fetching the packages that the package store lacked, before the compiler starts. |
| `restore` | Waiting for another build of the same program, then looking for a finished executable or component. |
| `parse` | Reading and parsing the sources. |
| `check` | Checking them, with the read of the saved revision. |
| `load` | Reading compiled members from the disk cache and then from the remote cache. |
| `lower` | Lowering. |
| `codegen` | Native selection and encoding together, which parallel workers interleave. |
| `lower_codegen` | Both of the above, for a build that interleaved them. `--report-frames`, `--prof-markers` and one-worker builds do. |
| `link` | Placement and the finished image. |
| `save` | Saving the revision, with any upload to the remote cache, and writing the executable. |
| `report` | Making the frame census, the debug file and the build evidence. |

A phase the build did not enter, or could not measure because its clock is unbound, is left
out. `packages` is left out when nothing was resolved or fetched, as with `--offline`. A build
that restored its executable reports `artifact_hit` as its only compiler phase. One that replayed
its saved component parses nothing.

The same flag reports the work inside those phases, in monotonic nanoseconds: `probe`
(planning known call results, or replaying the saved plan), `discover` (reading the saved
revision and matching its proofs), `identity` (naming the launch by the code it reaches,
which the `lower` phase includes), `lower`, `compile` (native selection and encoding),
`layout` (runtime members, reference checks and placement) and `facts` (fingerprints,
proofs and the saved revision, which only a later build uses). Work is summed over
parallel workers, so it can exceed the elapsed time, and coordination between workers is
not attributed. A `lower_codegen` build that keeps its bodies for a report does not time
these. A build that compiles both the whole program and its reusable component
counts the second compile as `facts`. Three more rows are elapsed time: `wait` (for another
build of the same program), `fetch` (reading the remote cache) and `upload` (writing it).

It also reports what each cache tier answered, as `cache NAME TIER KEY=N ...` lines and
`result.cache`. The caches are the finished `executable`, the reusable `component`, the saved
`checks` and the compiled `members`. The tiers are `disk` and `remote`; `hirsel build` keeps no
cache in memory between requests. A row has its `hits` and `misses`, and a remote row its
`requests` with the bytes `received` and `sent`. A member the remote supplied is a `disk` miss
and a `remote` hit, and `reused` counts it. A `disk` row of `members` misses what the build
compiled or received. A tier the build did not reach has no row, so a build that restored its
executable from disk shows no remote row. `reason` says why a tier missed:

| Reason | Meaning |
| --- | --- |
| `absent` | It holds no record. |
| `changed` | It holds a record of this program, but not for these inputs. |
| `stale` | The executable it holds was made with different inputs. |
| `unreadable` | The record is there and its contents are damaged or gone. |
| `embeds an Exec helper` | The executable carries a helper for `Exec`, so it is never saved. |
| `paused` | An earlier request failed, so this build did not ask. |
| `unavailable` | A request to the remote failed. |
| `unanswered` | The remote build service gave no executable. |
| `untrusted` | No builder is trusted, so this build only uploads. |

A build with `--emit-evidence` or `--report-frames` is restored whole with its reports, which are
saved with its executable. A build that may not be restored whole does not ask for its executable.
Its row has null `hits` and `misses`, and `reason` names what rules it out: `keeps profile markers`
for `--prof-markers` without either report, `links outside the compiler`, `has no build request`,
`binds an Exec policy`, `has grants the build refuses` or `has inputs too large for a key`. A program that
links foreign libraries is restored like any other. Its key holds each library's pin, symbol
prefix and system libraries, and the build reads every library to compare it with its pin before
it asks. One that differs gives `a foreign library differs from its pin`, and the link then
refuses it ([FFI-3](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking)). The other
foreign reasons are `a foreign library cannot be read`, `no foreign library for the target` and
`no source tree for its foreign libraries`.

`hirsel build --report-frames` reports each
linked function's static frame, the bytes its prologue reserves below the saved
frame pointer, largest first and then by name. Plain output prints `phase NAME NS ns`,
`work NAME NS ns` and `frame BYTES FUNCTION` lines after the build. `--report-phases` also
prints `count NAME N` lines: the `reachable` bodies linked, the `definitions` outside the standard library,
the function bodies `rechecked`, and the bodies `compiled` and `reused`. A build that restored its
executable checked nothing, so it prints no `definitions` and its JSON value is null. JSON
always carries these counts, as `result.reachable.bodies`, `result.checked_definitions`,
`result.rechecked`, `result.native.compiled` and `result.native.reused`. `result.reused` has the
bodies the check took from an earlier one, as opposed to compiled code, and is null when the build
checked nothing, as when it restored its executable. `compiled` and `reused` are 0 in such a
build, because it took the whole executable and no function on its own; `result.native.artifact_hit`
is true then. With `--report-phases` one object, `result.counters`, has them all by their line's name:

| Counter | Meaning |
| --- | --- |
| `reachable` | Source bodies linked. |
| `definitions` | Declarations outside the standard library, or null for a restored executable. |
| `rechecked` | Function bodies this build checked rather than resumed, those of the standard library and generic copies included. It is not a part of `definitions`. |
| `compiled` | Functions this build compiled. |
| `reused` | Functions whose code a cache supplied. |
| `relinked` | Functions the link placed anew. A restored executable placed none. |
| `std_prelowered` | `false` only when this build compiled every standard-library body it linked. A restored executable reports `true`. |

A comment changes no function's code, so a build after one has `compiled` 0. The exception
is a comment that moves an `assert` or another check to a new line. The function that prints
that line number is compiled again.

For a resident build, look for `resident_request` in the metrics file, in the
trace's `otherData` or in `result` with `--json` and phase or profile reporting.
Its `client_wait_for_compile` row can include
`resident_plan_ns` and `inputs_reacquired`. The resident times planning from
classification of the parsed request until just before it offers to compile.
A true flag means it recorded a fresh set of inputs, including on the first
request. A false flag means it replayed the retained plan, which can include
refreshing edited files. This interval overlaps the client's wait. The two
clocks start at different points, so subtracting them cannot identify time
spent in the queue or on a previous save.

When the preceding request on that resident also had a measured compile grant,
the wait row can report how much of the first client receive overlapped each
of these intervals on the shared monotonic clock.

- `previous_service_overlap_ns` covers the preceding request from classification
  through reply and disconnect.
- `previous_flush_overlap_ns` covers the flush following that disconnect.
- `previous_settle_overlap_ns` covers settlement steps before this request.

These intervals can include pauses or a flush with nothing to save. They do
not establish why the client waited. Zero means no observed overlap. All three
fields are omitted if observation was incomplete, including an intervening
ordinary request or a wait that reaches back into a discarded settlement step.

`hirsel build --self-profile` (and `hirsel check --self-profile`, `hirsel test --self-profile`)
reports everything `--report-phases` does, and the cost of each phase as
`profile NAME instructions_u=N heap_bytes=N` lines and `result.profile`, an array of
`{"name", "instructions_u", "heap_bytes"}`. `instructions_u` counts the user-space
instructions of all the compiler's threads. It is null in JSON and left out of the line where
the host does not allow the count or did not take it for the whole phase. `heap_bytes` is the
change in the bytes the compiler's main thread holds, so it can be negative, and leaves out
what its workers hold.

`hirsel build --generate-trace FILE` (and `check` / `test`) writes the compile as Trace Event
JSON, which Perfetto and `chrome://tracing` open. Times are microseconds from the start of the
trace. `pid` is the compiler's process, and `tid` the thread that did the work. The categories
are:

| `cat` | Event |
| --- | --- |
| `phase` | A phase of the build, on the main thread. |
| `stage` | One measured interval on the main thread. `args.within` names its parent in `otherData.stages`. |
| `unit` | A function one thread checked, lowered or compiled. |
| `pass` | A pass over that function, which `args.unit` names. |
| `limit` | An instant event. The function in `args.unit` reached the limit the event names. It is empty for a constant evaluated outside any function. |

Repeated visits to a stage appear separately. Its row in `otherData.stages` combines them.
Worker totals and stages with only a duration have no interval to put on the timeline.
Give a build trace its own file, separate from the executable and the metrics file.

For an observed package check or build, `compiler_route` identifies the entry
point that handled the request. Look in the metrics file, `result` of the JSON
phase report or `otherData` of the trace. A `resident` request can use state kept
between commands. A `direct` request can still load results from disk. Compare
times for the same route.

An ordinary package build can use the resident with `--generate-trace FILE`,
`--self-profile` or both. Each request starts a new recording. A check or test
with either flag uses the direct compiler, as does a build with an explicit
compile timeout or one the resident cannot serve.

A direct build writes the trace before writing the executable. A resident build
includes the final write of the staged executable in the trace, under
`save/image_write`. Its interval begins when the compiler starts that write.
It excludes the client's later rename. The resident stages the trace beside
its destination and the client publishes it after installing the executable.
Both routes include the write in the final metrics and JSON phase reports. On a restored executable, `artifact_hit`
can be the only phase in the phase report.

On a `check` pass within the `bodies` stage, look for `args.reason`, `args.cause`
and `args.path` to see why the compiler checked that body again. The trace adds
these fields only when it can match the full declaration path to a measured
attempt. It omits them when records were dropped, the account is incomplete
or the attempt is ambiguous. A missing explanation says nothing about reuse.

`args.instructions_u` and `args.bytes` of a `phase`, `unit` or `pass` are the instructions the work took
and the change in the bytes its thread holds. A `unit` or `pass` is recorded directly for the
first 512 events of a compile (so short warm edits emit unit events without needing to cross a
10 ms boundary) and thereafter whenever it crosses a multiple of 10 ms from the start. The
limits are `const.steps`, `const.activations`, `const.bytes`, `const.memory` and `const.depth`
for a constant's evaluation, `rewrite.exploration` for the search of a rewrite and
`attribution.budget` for a frame report. `otherData.dropped` counts the events
the trace had no room for. A refused build writes the trace too, without its phases. Both flags need a Linux
x86-64 host, and a build elsewhere is refused.

`hirsel build --randomize SEED` checks and lowers functions in an order drawn from a
positive integer. The order cannot change the executable or the refusal a build reports,
and this flag lets a test look for a compiler that breaks that. A build that restores its
executable has nothing to order, so give each seed an empty cache.

With `--json`,
`result.phases` and `result.work` are arrays of `{"name", "ns"}` and `result.frames` an
array of `{"function", "frame_bytes", ...}`. For Linux targets each entry also has `names`,
the values and addresses the compiled body gave the register allocator, and the code offsets
of its stack accesses: `traffic` on x86-64, and `stack_traffic` on Arm64. An access to a place
where the register allocator keeps a value is a spill or a reload, and any other is a frame store
or load. An Arm64 access too far from the stack pointer for one instruction is not listed. Both
objects have:

- `spills`, `reloads`, `frame_stores` and `frame_loads`: the offset of each access through an
  integer register.
- `vector_spills`, `vector_reloads`, `vector_frame_stores` and `vector_frame_loads`: the same
  for accesses through a vector register, each as `[offset, bytes]` with the number of bytes the
  instruction moves. An access that covers several of the allocator's places counts once. On
  x86-64 a float's access is here too, with 8 bytes.
- `branches`: the code offset of each conditional branch.
- `loops`: each loop's first instruction as `start`, the `code_bytes` of the instructions in
  it, and the `function` it was written in. That is the innermost function whose code holds
  the whole loop, so a loop that came with an inlined call belongs to the function called.
- `inlined`: for each function with code inlined here, its `function` name, `code_bytes`,
  number of `branches`, `spills`, `reloads`, `vector_spills` and `vector_reloads`, and
  `ranges`, the start and end offset of each stretch in turn. The rest of the code is the entry's own.

Neither report changes the executable: a build with them writes the same bytes as one without.

`--report-frames` also reports who asked for each generic function, as `result.generics`. A
request is a call, a function value or a text field in a checked body that names one copy of a
generic function. Its members count the whole program:

| Member | Count |
| --- | --- |
| `requests` | Every request. It is `checks` + `pending` + `reused`. |
| `checks` | Distinct copies, each checked once. The first request for a copy counts here. |
| `pending` | Later requests from callers as few calls from ordinary code as the first caller, which ask before the copy is made. |
| `reused` | Later requests from callers further away, which find the copy made. |
| `ranges` | Distinct ranges of linked code that hold those copies. |
| `code_bytes` | The bytes of those ranges. |

`rows` groups the requests by `generic`, `requester` and `origin`, most requests first and then
by name. `requester` is the function, constant or finalized record that asked. When that is
itself a copy, `origin` is the ordinary item whose request first led to it. Otherwise both are the
same. A copy only compiler-derived code asks for has the requester `{derived}`. Each row has the
same members and `shared_bytes`, the part of its `code_bytes` that another row also reports.
Copies with identical code share one range, and two callers can ask for one copy, so adding the
rows' `ranges` or `code_bytes` counts shared code again. Use the totals. A copy that was
inlined everywhere or is unreachable has no range.

The counts come from the finished program in source order. The number of workers, the caches and
the order bodies were checked do not change them. Plain output prints one `generics KEY=N ...`
line of totals and a `generic NAME requester=NAME origin=NAME KEY=N ...` line for each row.

`--report-phases` also reports what each optimization pass did, as `pass NAME KEY=N ...` lines
and `result.passes`: the bodies it visited and `changed`, the instructions before and after,
the `code_bytes` emitted, the bodies where it reached its `limited` budget, and its time. A
number the pass or tier does not measure is left out of the line and is null in JSON.

`hirsel build`, `hirsel check` and `hirsel test` with `--report-phases` report where the
compile spent its time and why it did the work, and do not answer from a saved outcome. A
number that was not measured is null in JSON and left out of a line. Zero is a measurement.

`result.stages` is an array of rows, and `stage NAME within=PARENT KEY=N ...` lines:

| Member | Meaning |
| --- | --- |
| `name` | The stage. |
| `within` | The stage it is part of, or null for a phase of the whole command. |
| `elapsed_ns` | Time on the main thread. It is null for the parts of `bodies`, which threads share. |
| `self_ns` | `elapsed_ns` without the measured parts of the stage, as its `unaccounted` row has it. It is null when one of those has no `elapsed_ns`. |
| `worker_work_ns` | Time summed over the threads that did the work. |
| `queue_ns` | For work split over threads, the elapsed time beyond the busiest thread's. |
| `cpu_ns` | CPU time that all threads of the process used while the stage ran. |
| `instructions_u`, `heap_bytes` | As in `result.profile`. They need no `--self-profile`, and are null where the launcher keeps no record, as on macOS, and when that record is incomplete. |
| `bytes` | The size of what the stage handled. |
| `bytes_read` | Of those, the bytes that it read from source files or a cache on this machine. |
| `bytes_written` | Of those, the bytes that it wrote to a cache on this machine. |
| `count` | How many items it handled. |

`cpu_ns` is a measurement of its own and no part of `elapsed_ns`. It is more than `elapsed_ns` when
several threads were busy, and less when the stage mostly waited. It leaves out processes that the
command started, such as tests. It is null where the host's CPU clock is not read, as on ARM64
Linux and macOS, and for the parts of work that threads share.
`worker_work_ns` is time by the clock, and includes the time a thread waited for a processor.

A byte is in the `bytes_read` or `bytes_written` of one row, so either column adds up. Sizes are
those before compression and encryption. A stage that neither reads nor writes has null in both, and
so has one whose bytes another row counts: `proof_write` has the size of the proofs it packed in
`bytes`, and `object_write` stores them. No row counts the files of the toolchain, what a remote
cache or a `--store` transfers, or writing the executable where the command puts it.

A stage with parts has a last part named `unaccounted`, which is what the others leave of it. So
the parts of a stage add up to it, in each of `elapsed_ns`, `worker_work_ns` and `cpu_ns` that was
measured for all of them. Two rows can have the same `name`, and `name` and `within` together tell
them apart.

The rows whose `within` is null add up to the command. They are `source_read_parse`, `check`,
`lowering_passes` and `codegen` (or `lowering_codegen` when they interleave), `layout_link`,
`save` and the other names in `result.phases`. The stages of a check are within the phase
they ran during, by the clock and not by the phase's name. A phase that starts a check
therefore shows the check's stages, and its `self_ns` leaves them out. A stage that ran
outside every phase has a null `within` and adds to the command. `hirsel check` checks a
package whose manifest has `tests` first without them and then with them. Each is a parse and a
check, and `result.phases`, `result.profile` and `result.stages` add them up by name. A stage
that ran in more than one phase has a row in each, with a null `count` and `worker_work_ns`. The
stages of a check are:

| Stage | Work | `count` |
| --- | --- | --- |
| `imports` | Resolving packages, aliases and schemas. | Packages and aliases |
| `headers_bindings` | Checking declarations and binding names. | Declarations |
| `proof_read` | Loading the last check's saved proofs. | Proofs |
| `keys_hashes` | Naming and hashing declarations to compare with the last check. | Names |
| `bodies` | Replaying or checking function bodies. | Bodies |
| `bodies_merge` | Joining what the threads found. | Bodies |
| `generic_rounds` | Making the generic copies the last round asked for. | Rounds |
| `ownership` | Move and borrow checking of bodies that did not replay. | Bodies |
| `constants` | Evaluating constants and the checks of the whole program. | Constants |
| `proof_write` | Packing proofs to save. | Items |
| `finish` | Checking the whole program last, and preparing it for lowering. | Function bodies |
| `release` | Collecting cleanup advice, and freeing the checked program before the next check. | 0 |

Within `source_read_parse`, `source_scan_hash` covers discovery and cache lookups separately
from `source_parse`. Both `source_parse` and its first part, `parse_prepare`, count original
units. `parse_serial` and `parse_workers` count the units parsed on each path. The elapsed
time of `parse_workers` includes dispatch and collection on the main thread. `parse_retry` counts attempts
abandoned before a serial retry. `parse_assemble` counts all original units assembled from
pages, including cache hits. `parse_libraries` selects and appends library sources,
`parse_derive` generates additional source, and `parse_resume` counts units read after the
assembled prefix.

Within `constants`, `constant_validate` checks whether a plain check can reuse saved
constant values under the current targets and evaluation limits. `constant_checks` covers
cycle checks for `nofail` functions and finalizers. `constant_descriptions` counts generic instances inspected for type descriptions.
`constant_plan` checks dependencies and plans evaluation. `constants_ran` times the loop
that produces values and counts only evaluations it performed. `constant_replay` restores
a complete set of saved values. `constant_pack` packs results for the next check.

A stage that did not run has no row. Within `bodies`, `body_keys`, `proof_decode`,
`dependency_visits`, `recheck` and `proof_capture` divide `worker_work_ns`. Their counts cover every
round: `dependency_visits` counts each time a declaration that a proof names was looked up to
compare the two, `proof_decode` the proofs unpacked, and `recheck` the times a body was checked. A
proof that asks for nothing replays without being unpacked. The elapsed time in
`bodies/wait_inference` covers the propagation of waiting effects after body checks.
Its count is the number of recorded dependencies, including uses in callable types.
The same call can be recorded again when a new effect requires another round.

`one_thread_retry`, within `bodies` or `ownership`, appears only when a round split over threads
gave no answer, because a thread crashed or could not be started. One thread then did the whole
round again, so the results are the same. `elapsed_ns` is the time lost, and `count` the bodies
done again. A host short of threads or memory can cause it. On any other host it is a fault in the
compiler.

`reach_walk`, within `finish`, is the time spent finding what the entry reaches, which decides
the closures and function values a program links. Its `count` is the bodies visited. A program
without closures, function values or services that depend on use has no such row.

Reading what an earlier compile saved has rows of its own, within the phase or check stage that
did the reading. `bytes` is what was read, after decryption, and one row adds up every read of
its kind there:

| Stage | Work | `count` |
| --- | --- | --- |
| `publication_wait` | Looking for a queued save of the same executable and waiting for it to finish. | Pauses while waiting |
| `history_open(…)` | Opening the file of saved compiles and choosing the newest whole index. The name in brackets is the part of the command that opened it, as `request` or `test check`. | Files opened, or 0 when the command or its resident checker still had the file open |
| `history_read` | Reading the part of the index that names the saved compiles of these packages, and what they have in common. | Saved compiles and checks read |
| `body_hash_read` | Choosing the saved compile to start from, by the bodies it shares. | Compiles compared |
| `checkpoint_read` | Reading and decoding that compile's proofs. | Saved objects |
| `parse_read` | Reading the index of parsed files and the parses it needs. | Files read |
| `code_read` | Reading and decoding the compiled functions of an earlier build. | Saved objects |
| `image_read` | Reading a finished executable. | Executables |

On an executable hit, `flight_wait` includes the check for an executable still in
memory and, when needed, the attempt to acquire the build lock. The trace places
`flight_attempt` inside that interval. Waiting for an earlier save begins after
that interval. A miss can also have a `publication_wait` row.

Within `publication_wait`, `publication_unclaimed` means the save slot appeared
free before a pause. `publication_claimed` means its lock was held, possibly by
the sender. A `_copying` suffix means the history copy was also locked at that
point. Each detail includes the pause and the following recheck. The parent
counts all pauses, including those in the details. These observations cannot
identify the lock owner or tell how long it held the lock.

Saving for the next compile has rows too. `parse_write` is within `source_read_parse`, and the
others are within `save`. A test run saves its proofs during the check, so it also has them within
`proof_write`. A command that leaves the save to a background process has the `generation_` rows,
and no `object_write` or `history_write`. `bytes` is the size before compression and encryption:

| Stage | Work | `count` |
| --- | --- | --- |
| `parse_write` | Saving newly parsed files and their index. | Files written, with the index |
| `generation_wire` | Measuring what the compile made for the background process that saves it. | 1 |
| `generation_handoff` | Starting or reaching the process, telling it, and waiting until it can take a large one. | 1 |
| `generation_transfer` | Sending that to the process, which writes nothing until it has all of it. | Pieces sent |
| `history_encode` | Encoding and hashing what the compile made. | Objects |
| `history_lock` | Waiting for another command that is writing the same saved history. | 0 |
| `history_open(save)` | Opening that history to add to it. | Files opened, or 0 when the command still had the file open |
| `object_write` | Writing the objects that the cache does not have. | Objects written |
| `history_write` | Adding to the index, and removing objects that no saved compile uses. | Saved compiles and checks added |
| `store_growth` | By how much the save made the file of saved compiles longer. | 1 |

The background process has no report of its own. The next build of the same program reports the save
that it finished: `history_open(publisher)` counts how often it opened the file and the bytes it read,
and `store_growth(publisher)` the bytes by which the file grew. It keeps the file open from one save
to the next, so the count is 0 for a save that follows another.

A resident workspace checker gets the next build ready between two requests. The next build it
compiles reports that with a `settlement` row in `result.cache`, whose `reason` has the time it took
and the files of saved compiles it opened.

`result.invalidation` counts the bodies the command `reused`, on the strength of their saved
proofs, and `rechecked`. A body counts once in the two together, however many rounds and checks
came to it, and as `rechecked` if any of them checked it. `attempts` counts every time a body
was checked, so it is more than `rechecked` when one was checked again. That includes work whose
result was dropped, as when a thread fails and one thread checks all the bodies again.
`proofs_decoded` and `proof_bytes` are the saved proofs unpacked and their size. `hirsel check`
leaves a proof packed when neither its body nor anything the body uses has changed and no later
pass needs it, so `proofs_decoded` can be less than `reused`.

`hirsel check` of a package with no saved check of its own starts from the saved check, among the
newest eight of other packages in the same cache, that has the most bodies in common with it. So
the members of a workspace share the checks of their dependencies. A saved check with fewer than
one body in sixteen in common is not used.

`hirsel test` starts from whichever saved check of the package has the most bodies in common with
the program it builds, whether `hirsel check` or an earlier test run saved it. It saves its own
check beside that of `hirsel check`, in place of the last one a test run saved. So a test run
after a check, or after another test run, checks only the bodies that changed or that no saved
check had.

`checks` has a row for each check of the command, in order, with a `name`, the same five counts for
that check alone, and its `proof_digest`. A build has one, `program`. `hirsel check` has `program`,
once for each program an App makes of the package, and, for a package whose manifest has `tests`,
`tests`. `hirsel test` calls a check of chosen tests
`selected_tests`. A body in two rows counts once in the command's `reused` or `rechecked`, so only
`attempts`, `proofs_decoded` and `proof_bytes` add up. `reasons` divides the command's `rechecked`
by the reason each body was first given.

`proof_digest` is a SHA-256 of what the check proved: every body with its proof and what that proof
rests on. Checks of the same sources by the same compiler have the same digest, whatever they took
from an earlier check and however many workers they had. So a check after an edit can be compared
with one that starts from nothing. It is null when the check kept no proofs. As text it is
`proof_digest=HEX` on the `check` line.

The reasons are:

| Reason | The body was checked because |
| --- | --- |
| `unrecorded` | This check keeps no proofs, as in a `hirsel run`, or a `hirsel test` with a fixture, a seed or a directory bound with `--dir`. |
| `no_saved_revision` | No saved check of this program, or of another member it could start from, could be used. There was none, or it was made by another compiler or for another kind of build: a `build` after only a `check`. |
| `environment_changed` | One running compiler checked it before under other conditions. A command that starts afresh gives `no_saved_revision` instead. |
| `new_body` | A saved check could be used but did not have it, as when the function was just added, the last check chose other tests or the check was another member's. |
| `body_changed`, `signature_changed` | Its own text changed. |
| `dependency_changed` | A declaration that its body or its signature names changed. |
| `lookup_changed` | A name it looks up now finds something else. |
| `instances_changed` | A generic copy it uses changed. |
| `proof_unreadable`, `replay_failed` | Its saved proof could not be used. |
| `started_over` | It is a generic function taken as unchanged that a change elsewhere reached, so the check started again and checked every generic function. |

`bodies` names the first 32 in source order as `{"name", "reason", "path"}`, and `unnamed`
counts the rest. `path` is a list of declarations. The first is the changed one that the body or
its signature names, each names the next, and the last names no other that changed, so the change
started there. A declaration that was itself edited and also names a changed one is not the last.
Types that name each other change together, and a path into such a group ends at the first it
meets. The list is empty when no declaration is the cause, or none is known. As text these are
an `invalidation` line, `rechecked NAME reason=REASON path=NAME>NAME` lines and a `check NAME`
line for each check, with the counts as `KEY=N`.

Each row of `result.cache` also has the time its tier took, as `queue_ns` (waiting for a lock),
`connect_ns`, `transfer_ns` (requests that read), `validation_ns` (checking and unpacking what
was read), `serialization_ns` (packing and signing), `upload_ns` (requests that write) and
`blocking_ns`, the time the build waited on the tier for all of these.

`hirsel test` reports these phases. `result.phases`, `result.profile` and `result.stages` have one
row per name, which adds up every program it builds, and the trace has each phase where it ran:

| Phase | Work |
| --- | --- |
| `plan` | Reading the sources and choosing the tests. A plan that has to parse reports that as `parse`, and the trace shows `plan` before and after it. |
| `lookup` | Reading recorded passes. |
| `wait` | Waiting for another run of the same tests. |
| `inputs` | Reading what a program is built from, and looking for the linked program. |
| `parse`, `check` | As in a build. The stages of a check are within `check`. |
| `case_check` | Preparing and checking the refusal cases. |
| `setup` | Choosing the program's runtime and grants. |
| `keys` | Working out what each test depends on, and which passes still hold. |
| `lower`, `codegen`, `link` | Making the program. `codegen` includes lowering when the two interleave. |
| `save` | Keeping the compiled functions for the next build. |
| `prepare` | Saving the program, and making it ready to start. |
| `run` | Running the tests. |
| `report` | What follows the last test. |

Within `run`, `tests` is the time spent on the test processes and `cleanup` the time spent removing
their directories. The processes overlap, so within `tests`, `test_startup` and `test_body` have
only a `worker_work_ns`, which sums the time they took to start and to run, with the number of
tests as `count`. Counters cover the compiler and not those processes.

`result.plan_digest` is a SHA-256 of what the command chose to test: its settings, and the member,
fixtures, tests, cases and seeds of each program in order. It covers names and not what they hold,
and leaves out verdicts, saved passes, the cache and the number of workers. Two runs with the same
digest chose the same tests. As text it is `plan_digest=HEX`.

`result.total` has the command's `elapsed_ns` and `cpu_ns`. The rows whose `within` is null add up
to it, and the one named `unaccounted` is what no phase covers.

`result.programs` has an entry for each test program that the run built or took from the cache, in
order. `program` counts them from 1 and `tests` is how many tests ran in it. Its `elapsed_ns`,
`cpu_ns`, `cache`, `stages` and `invalidation` have the form they have for the command, and its
stages add up to it in the same way. A program starts after its recorded passes were looked up, and
ends with its last test. Planning, those lookups and `report` belong to the command alone. As text
the command has a `total KEY=N ...` line, and each program a `program N KEY=N ...` line followed by
its own lines, each led by `program N`.

The caches of a test run in `result.cache` are all on `disk`:

| Cache | A hit is | Reasons for a miss |
| --- | --- | --- |
| `test_passes` | A test answered by its recorded pass. | The first input that changed since this test was last looked up: `compiler`, `target`, `grants`, `options` or `sources`. `first_run`, it never was. `not_recorded`, nothing changed but no pass is recorded, as after a failure. `refused: `, what the test reaches that keeps its passes from being recorded, and the function that has it. `uncacheable`, the tests take something that may not be reused, or an earlier run of the same sources refused them. `coverage`, a recorded pass cannot give the coverage the run reports. |
| `test_binary` | A program that was already linked. | The first input that changed since these tests were last built: `compiler`, `target`, `grants`, `options` or `sources`. `first_run`, they never were. `evicted`, nothing changed but the program is gone. `pass_keys`, the program is kept, but this run must build once to record passes. `uncacheable`, the build may not be reused. `unavailable`, the cache cannot be opened. |
| `member_check` | A package whose own bodies an earlier run checked. | `not_recorded` |
| `selected_check` | A smaller check, of only what the chosen tests reach. | `refused: ` and the diagnostic. The full check ran instead. |
| `members` | A compiled function taken from saved code. | `changed` |
| `saved_members` | The saved code of one earlier program of these tests, in a row that also has misses. | `damaged`, the code could not be read. Otherwise, why this program's code could not be saved. |

A cache with misses for two reasons has a row for each. When the run did not look for recorded
passes, the row of `test_passes` has null `hits` and `misses`, and its reason is `rerun`,
`uncacheable` when the tests take something that may not be reused, or `unavailable`.

The names of stages, caches and reasons in this section, up to a colon, are stable. A later version
can add names, and a reader should keep a row whose name it does not know.

`--metrics FILE` on `hirsel check`, `hirsel build` or `hirsel test` writes the same measurements
to FILE as one JSON object, whose members are `phases`, `stages` and `invalidation`, and does
not change what the command prints. With `--report-phases` too, the file and the report hold the
same numbers in the same order. The object of a build or test also has `cache`, that of a
build also `work`, `passes` and `counters` when measured, and that of a test `total`, `plan_digest`
and `programs`. A restored executable has no pass measurements. With `--self-profile` each object
also has `profile`. A refused check or build has empty `phases`. A test run writes FILE when its tests have run, whether they passed or not. One
that selects no test, or stops before running any, writes nothing. `hirsel test` refuses
`--metrics` with `--workspace`, `--list`, `--explain`, `--link-only` or `--remote`.

A native build reports the following in metrics and the trace's `otherData`.

* `execution` gives the requested and actual cache, read and save modes, store state,
  fallback reason, selected path and schedule. A formatted store with misses can be
  `cold` even in read-only mode. An unavailable store can force `one-shot`. A parse
  hit without a member or executable hit counts as `attempted-reuse`.
* `accounting` covers the foreground build interval. `critical_path_ns` ends at link
  and `post_link_drain_ns` covers the rest through save. Their sum is `process_wall_ns`.
  Process CPU and the sum of overlapping workers' elapsed times are independent measures.
  Save overlap is unknown when publication can continue after that interval.
* Each dispatch in `waves` gives its width, worker count, wall time, total worker time,
  difference between longest and shortest worker and serial merge time. Ordered replay,
  discovery and deferred jobs are in `accounting`. The pass rows separate inline
  work during lowering, loop rewrites, unrolling, loop tests, reuse, selection, plan
  verification and encoding. `invalidation.rounds` counts attempts and distinct bodies
  in each checker round. The same body can occur in several rounds.
* `largest_function_start_spread_ns` is the range of start times among the four longest
  recorded unit events. It is null with fewer than four or a truncated log. `dropped`,
  `dropped_waves` and `invalidation.dropped_body_rows` count lost events, incomplete
  dispatches and omitted per-body rows respectively. An unavailable measurement is null.

An [App](app.md) build with `--report-phases`, `--report-frames` or `--self-profile` compiles
each selected member separately and reports each one. With `--json` the member's entry in
`result` has `phases`, `cache`, `stages`, `counters` and the other members above, with the
`checked_definitions`, `native`, `reachable` and `rechecked` of an ordinary build, and `helpers`
lists the same for each program it bundles, by `name`. `hirsel prof builds` reads each of them
as one build. As text the lines follow the member's own line, and a `helper NAME` line leads
those of a bundled program. An executable whose phases were not measured has `phases` null, or
the line `phases not measured`. `bundle.json` holds no measurement, and an App build writes no
debug file.

`--generate-trace FILE` and `--metrics FILE` hold one compile, so an App build takes them only when
it compiles one program, such as one `--member` that bundles none. An App build passes the package,
cache and worker options to every member's build. It refuses any other build option by
name before it writes anything.

`hirsel build --prof-markers` makes the diagnostic executable `hirsel prof run` uses: its
`if prof.enabled()` guards run and Tasks programs pass `core.prof` markers to the runtime
(see [profiling](profiling.md)). It changes the build identity and is not built remotely.
On Linux it also writes the debug file that `--report-frames` writes.
For a local x86-64 Linux Tasks program, `--prof-markers` links the task recorder from
the installed kit. Use `hirsel prof exec ./app --tasks` to start recording. Programs that
require the Exec shell and builds with an explicit `--runtime` keep their own runtime.
For a debug file matching the ordinary executable, use `--report-frames` alone.

### Structured execution

The entry leads its own session, so a terminal's signals reach only the CLI. The CLI
forwards each SIGHUP, SIGINT, SIGQUIT and SIGTERM to the entry and waits for the entry to
finish handling it. A signal that arrives while the entry starts is forwarded once it has
started. The CLI leaves alone a signal that its caller ignored. Before the CLI starts the
entry, a signal ends the CLI and no entry runs. If the CLI dies, Linux kills the entry
through its parent-death signal. On macOS the native entry watches the CLI's exit before
acquiring its grants.

The CLI reaps the entry and returns its exit code, or 128 plus the signal number if a
signal killed it. The first signal after the entry has ended does not replace that status.
The plain command also reports a nonzero outcome on stderr.

The entry sees the caller's environment through its `Env` grant, except the names
[no `Env` grant covers](launch.md). A package or source that `hirsel run` refuses exits 1
and starts nothing.

`hirsel run app.hirsel --attach CONSUMER/SLOT=ADDRESS` gives the App entry `CONSUMER` the
address of a running service for its declared input `SLOT`. Repeat it for more inputs. The
address is `http://`, `https://`, `tcp://` or `udp://` with `HOST:PORT`, in the input's
protocol. An `Env` input replaces the caller's variable of that name, and one that is left
unattached is removed from the entry's environment. An input cannot bind a name that no `Env`
grant covers.

`hirsel run --member KEY --instance NAME --tenant ID [--context NAME]` runs an App entry that
takes `Places` as [that member of the installed App](app.md#places-of-a-command). The three
options are those of `hirsel call`. An entry that takes no `Places` needs no installation and is
refused with `--instance`. When the host ends the connection before the program ends, the command
prints the reason on stderr and keeps the program's exit status.

The App may be in a folder below its workspace's manifest, and the workspace may lie above the
working directory. The entry starts in the workspace directory, however the App's path is spelled
and also when the command is given from above the workspace. The relative directory grants in its
manifest are found there, so the program doesn't see the caller's directory through one. The
foreground program of `hirsel dev` starts there too. `hirsel run` of an App takes no `--grant` and
no `--dir`, so nothing on the command line approves a directory of the caller's for it. To use the
caller's directory, run the package itself or the built program: a plain package starts in the
caller's working directory, and a built program resolves its relative directories from the one it is
started in.

The paths that the command line names stay relative to the working directory: `-o`,
`--package-store`, `--libraries`, `--runtime`, `--metrics`, `--generate-trace`, `--record` and
`--store`. The program's own arguments are passed on unchanged. Without `-o`, an App build writes to
`dist` in the workspace, or in the working directory when the workspace is outside it. For a user
with no cache directory, it keeps its store, `.hirsel/store`, in the workspace, and works without
one when the workspace is outside the working directory.

For `build`, `run` and `test --entry`, different kinds of `--grant` may appear in
any order. The CLI orders grants by kind for the request and matches them to
the entry parameters for launch. Directory grants, including `--dir` and
`--grant ReadOnlyDir=PATH`, fill successive `Dir` parameters in command-line
order. Reordering other kinds leaves the build key unchanged.

`run` and `build` ask the operator for what a package's manifest declares, as they do for
[an App](#approving-what-an-app-asks-for). `--grant` answers for one grant beforehand and changes
none of the others: for `run`, `Exec=FILE NAME[,NAME]` or `InstalledExec=FILE NAME[,NAME]` with the
policy path and some or all profiles of the manifest, and `Secret:NAME=SOURCE POLICY`. With a different policy
path or another profile, `run` exits 1 and names the declared grant. Any other `--grant` of `run` beside a
manifest that declares grants is refused.

`hirsel test` never asks. A test uses the grants that its manifest declares for it, except that a
`Foreign` interface of native code needs a `--grant` on the command line. A typed grant that gives a declared `Net`, `Cores`,
`Exec`, `Secret`, `Cred` or directory another value stands in place of the declared one, and the test
is refused if it does not match. A `--grant 'Exec=...'` may narrow a declared `Exec`
grant ([EXEC-1](exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them)).
A test program gets no variable of its caller except those that the `Environment` sources of its
own `Secret` grants name. A variable that is unset, or whose name starts `HIRSEL_` or `LISTEN_`,
ends the program with its ordinary refusal of that source.

`Exec=host` is a `--grant` for `hirsel build` alone ([EXEC-10](exec.md#exec-10-a-host-command-runs-a-program-the-user-chose)).
`run`, `dev`, `test` and `deploy` refuse it. `run` starts a program that declares `HostExec`
without it, and asks first only [with `--review`](#approving-what-an-app-asks-for).
A `Disclose` rule ([SECRET-7](secret.md#secret-7-plaintext-delivery)) is no `--grant`: the
manifest alone declares it, and every command refuses a typed one by name.

With `hirsel run --json`, redirect guest stdout to file descriptor 3 and guest
stderr to file descriptor 4: `hirsel run app --json 3>guest.out 4>guest.err`. Standard output
carries one JSON document. `result.guest.exit` is the guest's exit code and
`result.guest.signal` the signal that killed it; the other one is null. `outcome.kind` is
`Exited` for exit 0. Any other end is `GuestFailed` with error code `guest_failed`,
and the command returns the guest's status as the plain command does. A descriptor 3 or 4
that is closed, not writable or the same file as standard output exits 2 with
`invalid_input` before the guest starts.

### Approving what an App asks for

`hirsel dev`, `hirsel run` and `hirsel build` use the grants declared by the package and
permitted by the App. They start without a prompt or a saved approval, including in CI.
A program with `HostExec` can run commands with your full access.

- Use `--plan` to see what the program may reach and exit without starting or building it.
  With `--json` the plan is in `result.review`.
- Use `--review` to ask before granting access beyond the workspace. A prompt needs a terminal
  on standard input and standard error. Without one or with `--json`, an unanswered request
  exits 1 with `approval_required`. The command prints the rows or returns them in
  `result.review`. A saved answer counts for all three commands, including for `HostExec`.

For an App the workspace is the directory of the nearest manifest at or above `app.hirsel`.
Relative directories, `Exec` policies and key files are the ones in the workspace, both in the
review and for the program that `run` or `dev` starts, wherever the command is given. The review
shows one row for each of these grants, after the App has narrowed them:

| Grant | Asks |
|---|---|
| `Dir`, `ReadOnlyDir` and their views | When the real path, with symbolic links and `..` resolved, lies outside the workspace. A writable directory that is, holds or lies in a `.git`, and any directory inside one, asks as well. Nested repositories are not searched for. If the workspace is `/`, the home directory or a parent of it, every directory asks. |
| `Exec` | Always, with a row for each profile: image, `argv0`, argument forms, environment names, directories and whether the program may give it a terminal, which is a new one and never the caller's. A profile that takes arguments its policy does not fix is marked `full access as you`. |
| `HostExec` | Always. Such a command has full access as the caller and may use the caller's own terminal, and the row says so. A warning below the rows says that the program gets the caller's full access and that its other grants do not limit it. |
| `Foreign` | Always, with the archive's SHA-256 and its system libraries. |
| `Clock`, `Random`, `Tasks`, `Telemetry`, `Cores`, `Process`, `Args`, `InstalledDir` and the standard streams | Never. |
| Any other grant, loopback `Net` included | Always. |

At a terminal the command shows the rows and asks `[once / remember / deny]`. `once` allows this
invocation. `remember` also records the rows, so that later commands ask only for what the record
does not cover. A narrower grant and an edit to source ask nothing. Denial, end of input and an
interruption start nothing and record nothing.

For a package outside an App, `run` and `build` use the same review rules with these differences.

- The workspace is the nearest enclosing workspace root (stopping at `--workspace-root` when given),
  or the package's own directory for a standalone package, and the program goes by `NAME@MAJOR` of
  its package.
- Relative directories, `Exec` policies and key files of a program that `run` starts are the ones in
  the caller's working directory; paths inside the workspace count relative to it, and those outside
  show their real path. So `Dir(".")` counts as `.` from the workspace root and asks when the
  command is given from outside the workspace.
- The rows hold the values that `--set` and `--rebind-dir` give.
- A grant that `--grant` approves is not asked about, except that `run` of a program with
  `HostExec` still asks and lists every `Secret` supplied via `--grant` in the review. Where
  `--grant` or `--dir` replaces the manifest's grants, only `Foreign` asks.
- `run` refuses a program that combines `HostExec` with fixed `Exec` profiles.
- Nothing asks for a `.hirsel` file, or for a build with `--recipe`, `--inputs`, `--workspace`,
  `--built-program`, `--show-settings` or an `--emit` other than `exe`. These do not offer a review.

The record lies in `$XDG_STATE_HOME/hirsel/approvals/`, or `~/.local/state/hirsel/approvals/`, and
holds for one user, checkout, App key and target. A copied, moved or recreated checkout asks again.
Where the file system does not report when a directory was created, the command cannot remember the answer. `hirsel approval forget [DIR] [--json]` removes every record of the checkout at `DIR`, by
default the current directory. Running sessions keep what they were given.

The program compiles from the manifest, and starts with the `Exec` policies, that the review read,
and with `Foreign` from the sources it read. An edit to one of them in between is refused, or has no
effect until the next review.

A build review lists a relative directory without asking, because whoever starts the built program
decides what it means. It lists each `Secret` too, and neither opens its source nor puts it in the
program ([TLS-5](tls.md#tls-5-secrets)). A built program never asks. `run --review` and `dev --review` ask for each
`Secret` before anything reads it. A `File` source shows the file with every link above it
followed, and the program opens that file. A key file that is itself a symbolic link is refused
before the question.

`hirsel dev --review` asks once, before anything starts. An edit that asks for more leaves the last allowed
version running, and the session names the new rows. It takes the edit once a record covers them,
or at the next start. The session's host holds a Place that adds `Net`, `Env`, `Dir` or `Secret`
([FLT-6](fleet.md#unattended-releases)). `dev` then names the digest of that decision, because it
sends the exact files that this review covered. It names none that asks for anything else.

### Rebinding a local directory

`hirsel run DIR --rebind-dir PARAM=ABS_PATH` replaces the root of an existing
manifest `Dir`, `ReadOnlyDir` or `InstalledDir` grant for the named parameter of the checked
entry. `hirsel test --all DIR --exact DEFINITION --rebind-dir PARAM=ABS_PATH` does the
same for one checked test, using that test's effective manifest grants.
Repeat the flag for distinct parameters. The first `=` separates the parameter
from an absolute path to an existing directory.

Rebinding preserves slot order and read/write rights. It cannot add a grant,
replace a scoped or simulated slot, or replace a directory supplied by a
`--fixture`. Fixtures for other parameters and separate Exec and Foreign
approvals keep their usual rules. `run` refuses it with `--dir`, `--install-root` or a `--grant` that
replaces the manifest's grants. Omitting the flag uses the manifest unchanged;
rebinding does not write the manifest or lock.

The CLI reports `definition`, `parameter`, `old_root`, `new_root` and `rights`
(`read_only` or `read_write`) on stderr, or under `result.rebindings` in local
JSON. Test repro commands retain the explicit flag. `test --explain` reports
the rebound plan as live, with no pass key. Its snapshot ID identifies the
local plan and is not saved for `--since`.

Rebinding requires local execution (or a local test explanation); it is not a
workspace, remote, replay or export option. The launcher opens the new root for
each execution. Rebound runs do not reuse a request record or executable image,
and rebound tests neither reuse nor publish a cached pass. Each
invocation links a private executable for the new root. Neither it nor the replacement
path is stored in a cache or sent to one.

### Fixing hosts, ports and directories in a build

A build can fix values that the manifest leaves to it. They become part of the executable,
which then takes no such option at startup:

- `--set program.NAME=VALUE` gives a host or port that the manifest declares in
  [`Program.settings`](hdata.md#program-settings). `run` takes it too.
- `--rebind-dir PARAM=ABS_PATH` gives the `Dir` parameter `PARAM` of the entry another root.
  The grant keeps its kind and its rights.

For an App, the name starts with the member's key, as in `--set program.api.host=VALUE` and
`--rebind-dir api.data=/srv/api`. `hirsel run` of an App takes values for the entry it starts.
`hirsel inspect app.hirsel` with the same options shows the values under `build_values`, and
`hirsel inspect --binary` shows the finished rules and roots of an executable.

A build refuses:

- a kept rule whose setting has no value
- a value for a setting that the manifest does not declare or that no kept grant of the
  program names
- a value of the wrong form, and a name given twice
- a directory path that is relative or has a `.`, `..` or empty part
- another root for an `InstalledDir` or `ScopedDir` grant
- the root of another directory grant of the program
- these options with `--dir`, `--remote`, `--emit`, `--recipe`, `--inputs`, `--workspace` or
  `--built-program`, or with a `--grant` that replaces the manifest's grants. `Exec=host`
  only approves a declared grant, so it can stand beside these options.

The values are part of the program's identity, so builds with different values never share a
cached executable. The manifest and lock stay as they are. `hirsel dev` takes none of these
values and refuses a member that keeps a rule with an open setting.

### Remote cache

A request can also use a remote cache, configured in
`$XDG_CONFIG_HOME/hirsel/config.hdata` (default `~/.config/hirsel`):

```hdata
user_v1.Config(
    routes: [],
    cache: Some(Remote(url: "https://cache.example.test", trusted: ["<64 hex digits>"],
        trusted_checkers: ["<checker public key, 64 hex digits>"],
        trusted_testers: [Tester(key: "<tester public key, 64 hex digits>", tier: Sentinel)],
        signing_key: Some("/path/to/builder.pk8"),
        verdict_epochs: [],
        settings: Some(RemoteSettings(record_bytes: Some(268435456),
            blob_bytes: Some(1073741824), work_bytes: Some(2147483648))))),
)
```

Every configured remote requires a transfer policy. [`host.remote.record_bytes`](../launch-settings.md#host-remote-record-bytes) bounds each
record. [`host.remote.blob_bytes`](../launch-settings.md#host-remote-blob-bytes) bounds each blob and the entries of each pack a
request writes, so a whole std side. [`host.remote.work_bytes`](../launch-settings.md#host-remote-work-bytes) bounds the entries one
lookup receives (a record and its blobs, or a whole std side) and each catalog
and pack index. All three are positive and `work_bytes` is at least
`blob_bytes`. The same limits apply to reads and uploads. A size refusal does
not mark the endpoint down.

A plain `hirsel build` uses local inputs and the local cache, even when a remote
cache or a worker pool is configured. Only `build --remote` asks the builder for a
cached executable or sends it work. See [remote compilation](#remote-compilation).
The `test` command has its own [offload rules](#local-builds-and-default-test-offload).
`hirsel cache info` reports the configured Depot.

`signing_key` is the absolute path of an unencrypted PKCS#8 Ed25519 key in DER form.
Verified catalogs and pack indexes are kept in `packs/depots` of the user's build
cache. A request using that cache reports a configuration error before compiling.
An answer that fails a check is a miss.

An unknown field in the `Remote` record is an error. The remote is a depot of
`.hpack` packs in their signed form, in namespaces: `m/`, the main one, and
`e/<namespace>/`, a pull request's. A remote without `namespace` reads and
writes `m/`; with `namespace: Some("<repo>/<pr>")` it writes
`e/<repo>/<pr>/` and reads it and `m/`. A namespace is one or more segments
of letters, digits, `.`, `_` and `-` separated by `/`. Each namespace holds
`p/<sha256>`, a pack named by the SHA-256 of its bytes, and
`c/<key id>/<scope>`, a builder's catalog of its packs, where a key id is
`hirsel.builder-key.v1` over the public key and the scope binds the store
version, the verify domain `host:<triple>:<compiler>` and the namespace. A
pack's `AUTH` section holds one Ed25519 signature per signing key over
`hirsel.pack.v2\0` and the root of the pack's head and index, which carries
every entry's SHA-256; a reader requires exactly the keys it lists, so a pack
is refused when any signature fails. The ML-DSA-87 algorithm tag is reserved
and refused. A pack of an older format is refused. An HTTP depot answers `GET` with `Range` (206), tags a catalog
with an `ETag` and answers `If-None-Match` (304), and refuses with 412 a `PUT`
whose `If-None-Match: *` or `If-Match` does not hold. A stored file that does not
hash to the name of its pack is not that pack: `If-None-Match: *` holds and the
`PUT` replaces it, so a 412 there means the pack is stored intact. If a catalog `PUT`
returns 409 because a pack is missing, the publisher uploads its packs
again and retries the catalog once with the same condition. A 404 on a
pack range read is a cache miss.

The following trust rules apply.

- A catalog or pack index is used only when a key in `trusted` (or, for
  package images, `trusted_checkers`, or for test passes, `trusted_testers`) signed it.
  A pack is used only when its every entry is a record, or a blob named by its own SHA-256. `trusted` is
  empty by default, so a remote with no listed key is never read. Every entry
  is checked against its signed SHA-256 before it is kept. A received record is
  kept in the local store under the builder's key id and checked again on every
  read; removing a key from `trusted` withdraws every record it signed.
- On its first local miss a request reads every listed builder's catalog at
  once, asking with the tag of the copy it kept, then the index of each pack it
  has not kept, by a ranged `GET`. A name no catalog lists then costs no
  request, and a request whose catalogs are unchanged asks only for them. A hit
  fetches its entries by ranged `GET`s, those of one pack close together in one
  range.
- The Depot carries standard library records and blobs in one pack,
  signed partitions, object records for program parts and unit objects,
  package images and signed test
  passes. No kind exists for an executable, coverage or a `.hirsel-mod`
  ([PACK-1](packing.md#pack-1-trust));
  a coverage build and a program with foreign grants (FFI-8) neither read nor
  write the remote.
- A key may appear in only one of `trusted` (builders), `trusted_checkers` and
  `trusted_testers`. To publish test passes, list the public key for `signing_key`
  in `trusted_testers`. Its catalog scope hashes the store version, verify
  domain and namespace under `hirsel.depot-verdict-scope.v2`.
- Each tester is listed at a trust tier: `Ephemeral` (T1, pull-request
  runners), `Sentinel` (T2, main CI and Sentinel) or `Release` (T3, the
  offline release root). A pass a host records for itself is `Local` (T0)
  and never travels as such: an upload seals it by the signing key at the
  tier of the namespace it is written to, `Ephemeral` in `e/` and `Sentinel`
  in `m/`, resting on that tester alone. A reader counts a received pass only
  when its tester is still listed at the pass's tier or above, and the tier
  is at least its own session's (`Ephemeral` with a namespace, else
  `Sentinel`). Demoting a tester withdraws every pass it sealed above its new
  tier. The depot server maps each credential to the namespaces it may
  write; the client's claim is checked against the reader's list, never
  trusted.
- `verdict_epochs: [VerdictEpoch(domain: "host", epoch: N)]` raises the
  verdict epoch of a verify domain (`host` for every native test, or a
  tool's `tool:<name>-v<N>`). Every pass key folds its domain's epoch, so a
  raised epoch misses every verdict recorded before, at once, with nothing
  deleted. An epoch only rises.
- An installed native recipe may share a determined test pass or a complete
  `--laws` observation. The reader derives the execution key from its own plan.
  It checks the original tester, every contributing builder and checker in its
  original role, and each evidence blob's SHA-256, byte length and decoded
  observation mode. It can try another listed tester if one pass is inadmissible.
  A received pass stays under its tester's key ID. Reusing it publishes nothing.
  Driver links use host-local pass records. Coverage, diagnostic recording,
  sweeps, corpus runs and replay do not share passes through the Depot.
- A package image record ([packages §10](packages.md#package-images)) is keyed
  by the image key. Its payload is the image root and the list of
  **contributors**: the builder of every received image the signer's own check
  rested on. Its blobs are the image's pages. The signature says that the
  signer's checker accepted the package in the environment the key names. A
  checker that lies can make refused source build, so this is a separate
  trust: the record is used only when its signer and every contributor are in
  `trusted_checkers`, which is empty by default. A key in `trusted` alone
  grants nothing for images, and a key in `trusted_checkers` alone grants
  nothing for the other kinds. Every page is checked against its digest and
  the root against the format before the image is opened. The local store keeps
  the received record and its page blobs under the signing checker's origin. Removing a key from
  `trusted_checkers` withdraws every image it signed or contributed to and
  every local result derived from one.
- A builder signs only images its own checker produced. An image checked over
  a received image names that image's builder and contributors among its own.
- For a private HTTP depot, set `read_auth` for catalog and range GETs and
  `write_auth` for pack and catalog PUTs. Each takes
  `Some(Bearer(Environment("VARIABLE")))` or `Some(Bearer(File("/path/to/token")))`.
  An omitted field sends that method without credentials. Bearer credentials
  require HTTPS or loopback HTTP. Authenticated requests do not follow redirects.
- The client verifies the catalog's signature and every listing before replacing
  its cached copy. A failed refresh preserves the verified copy for reads.
  Only a verified catalog with an ETag, or an explicit 404, allows a conditional
  catalog write.
- Without `signing_key` the remote is read-only. With it, the request writes
  what it built itself when it ends, in the background: the entries its own
  catalog does not list yet, as new packs, then the catalog extended by a
  conditional write, read again and retried when another writer moved it
  first. If the builder also trusts its own key and had to make an entry that
  its catalog lists, it reads that entry back and uploads it again if every
  stored copy is damaged or gone. A reader tries the other packs that list an
  entry when one copy fails its check. A request that exits waits for its writes up to [`host.remote.drain_s`](../launch-settings.md#host-remote-drain-s)
  and drops the rest; a request `hirsel serve` answers never waits for them. A
  401 or 403 on a write stops the request's writes and none of its reads. A
  received record is never signed again.
- Received records never enter `keys/`. The launcher and the serving host reuse only mappings this host produced, and an executable
  linked over received content is stored under a link key apart from one
  linked over none. A recorded request answer names the builders and checkers
  whose records it rests on and is reused only while the request trusts every
  one of them. Withdrawing a key, or an `--offline` or `--frozen` request that
  skips the HTTP endpoint, makes the request build again.
- A transport failure pauses reads and uploads to that URL for
  [`host.remote.down_s`](../launch-settings.md#host-remote-down-s). A 5xx answer
  starts a shorter pause capped at 15 seconds. No other answer starts a pause.
  A cache client reports the failure and continues locally. The user cache remembers
  the pause across commands. The first request after it expires tries again.
- [`host.remote.connect_s`](../launch-settings.md#host-remote-connect-s) bounds connection setup.
  [`host.remote.read_s`](../launch-settings.md#host-remote-read-s) bounds each read,
  with a shorter limit for the first byte after the client finishes sending each request.
  A lookup can revalidate a catalog and fetch a pack from object storage, while
  a PUT can also verify referenced packs and commit a conditional write.
  The request binds these settings before connecting. `hirsel build --remote --set host.remote.NAME=VALUE`
  supplies a field omitted in the file. `run` and `check` refuse these names.

#### Portable compilation cache

A CI job can set the private user configuration's `cache.url` to
`file:///absolute/path` under a job-private parent directory. A Depot client reads
and writes the same packs and catalogs there as at an HTTP endpoint, reading
ranges by `pread`; a write holds the directory's `.lock`. A file endpoint
makes no connection, so an `--offline` or `--frozen` request still reads and
writes there; such a request skips an HTTP endpoint.

To carry a cache between jobs, run `hirsel cache export DIR` and save DIR
(for example with the Actions cache). A runner whose configuration lists the
builder in `trusted` reads it like any depot: every catalog, index and entry
is checked against the builder's signature again, so a damaged or foreign
directory only misses.

`hirsel cache info --json` reports in `result` the depot form (`format`, always `hpack`),
its URL (`depot`) and, for a `file://` depot, its directory (`location`), the
`store_version`, `compiler` identity, `host` and `namespace` that scope its
catalogs, the `trusted_builders` IDs, `trusted_checkers` IDs, the `signer` ID and the
transfer `limits`. `remote` holds the state of the remote `client` (`absent`, `offline`,
`other-compiler` or `ready`) and the `pool_compiler` its configuration records. `store`
holds the compiler store's path, files, bytes and capacity.
`restore_prefix` and `export_key`, which appends the `cache_key` below, name a saved
export for CI. A configuration or signing key it cannot read exits 1.

The user cache root (`HIRSEL_CACHE_DIR`, else `$XDG_CACHE_HOME/hirsel`, else
`$HOME/.cache/hirsel`) keeps five directories: the compiler store with its
package images (`store`), fetched packages and each registry's verified state (`packages`), guest
archives assembled from package sources (`guest-archives`), what proofs about machine code share
(`machine-proofs`), and the private directories of running tests (`tests`). The self-hosted
toolchain also keeps sealed build packs in `native-build-cache`, with
`native-build-cache.key` and `native-build-cache.lock` beside it. Self-host
staging and the native `check`, `build` and `test` share it across every
workspace when no explicit cache or `--store` is given. Only stores in the
workspace or the user cache root are written: `check` and `build` refuse any
other absolute `--store`, and `test` only reads one. `hirsel cache clean` empties
them. Nothing else under the cache is Hirsel's.

An offline App plan with `--code-store` and bound recipes also keeps one sealed pack there for
each App directory: the recipe function bodies it found valid. A later offline plan of that App by
the same toolchain does not check those bodies again. It still hashes every object it reads and
makes every other check. The pack never holds a refused body, and a body that answers for its recipe,
such as an entry or an export, is always checked. A pack that is missing, damaged or written by
another toolchain is a miss, and failing to write one changes nothing. A live deploy or live plan
never reads it, nor does applying a saved plan: each checks every body itself.

`hirsel cache stats [--json]` reports the files and their bytes in `native-build-cache`
(under `store`), `packages`, `guest-archives`, `machine-proofs` and the test pass cache (`test-passes`).
`hirsel cache gc [--max-bytes N | --capacity N]` first removes the files of the saved history
that no index names and that are over an hour older than the last save. It holds the store's
lock for a few hundred files at a time, and leaves a history alone when one of its indexes
cannot be read. If the saved history takes more than a quarter of the capacity, `gc` next drops the
oldest saved compiles, and what only they use, until the rest fit in that quarter. It then evicts
sealed build packs from `native-build-cache` until the whole directory fits its capacity, then files from `guest-archives` until that directory fits
10 GiB. Each goes longest unused first. A read of a pack counts as use, and a read of an archive
does not. It prints, for each
directory, the bytes and files freed and the bytes kept, and says when the kept bytes still exceed the limit: only saved
compiles, packs and archives are evicted, never the store's `FORMAT`, lookup counts, locks or temporary
files, nor the shared parts of a proof, which only `cache clean` removes. Sizes are file sizes, as in `cache stats`.
The capacity is the one `native-build-cache/FORMAT` records, 20 GiB in a new store.
Commands keep the shared store to it by themselves. Its saved history takes at most a quarter, and
a save keeps older compiles only while they fit in three quarters of that. What no saved
compile uses is removed by copying the rest to a new file, once in many saves and while other
commands go on reading and saving. The copy never takes the history over half of the capacity.
A save also removes the history of an older format: a day after its last save, or an hour after it
while the histories together take more than that quarter.
A command holds `native-build-cache.lock` only while it publishes a file or an index, or
removes a few hundred files, and never while it compiles, sends or receives, or writes the saved
history, which has a lock of its own. A command waits for a lock as long as another holds it. After
a second it says so once on standard error: `hirsel: waiting for another hirsel command to release
native-build-cache.lock`. The system releases the lock of a command that ends in any way.
A command that stores a pack then removes others from that pack's directory, at most 16 at a
time, while the directory holds over 1/256 of the other half: packs over 1 MiB first, and
among those the longest unused. It keeps any pack stored or read within the hour before, so a
store can be over its limit meanwhile. A removed compiler or linked program is made again when
next needed. A `--store` directory and the test pass cache are never trimmed this way.
`--capacity N` records `N` there and then collects to it. `--max-bytes N` applies `N` to
each of the two directories for this invocation only. Builds may run meanwhile: a
missing pack is a miss, and the build that needs it stores it again. `gc` evicts nothing
from a store whose `FORMAT` is missing, malformed or of another format, and exits 1. It
does not collect fetched packages, which a lockfile may pin, or the test pass cache.
`hirsel cache clean` removes the sealed build packs, the test pass cache's records, every
fetched package and every guest archive, and prints the bytes and files freed from each
directory. It keeps each registry's verified state, the checkpoints the package store
trusts, and each store's `FORMAT`, lookup counts and locks. It checks all four directories
before it removes anything: when one holds an entry Hirsel does not write, or a store's
`FORMAT` is missing or not current, it exits 1, names that path and removes nothing.
Builds may run meanwhile, and a removed pack is a miss.

`cache export DIR [--max-bytes N] [--older-than D]` copies signed packs from the
configured `file://` depot into a depot at `DIR`, which must be absent or an empty
directory. It takes the packs of the current compiler and namespace that a trusted builder
or the configured signer listed, newest written first, while they and their catalogs fit
`N` bytes. A pack that does not fit is skipped. `--older-than D` leaves out packs written
more than `D` ago, a duration in seconds, minutes, hours or days (`s`, `m`, `h`, `d`).
Every catalog must verify and every copied pack must match its catalog's digest, or the
command exits 1 naming the file. The signer's own catalog is signed again for the packs
that were copied, and another builder's is copied unchanged.

`cache verdict get --domain DOMAIN --key HEX [--config HEX] [--tier TIER] [--signed-only] [--stdout FILE] [--stderr FILE] [--test-cache DIR] [--offline] [--no-cache-write] [--json]`
looks up a verified positive `VerdictRecord` for `DOMAIN` (`host:<triple>:<compiler>`
or `tool:<name>-v<N>`), 64-hex-digit `KEY`, and the current configured
`verdict_epochs` value for `DOMAIN`. It reads `--test-cache`, else the user's test pass cache. It exits 0 on a verified
hit, writing standard output and error evidence to `--stdout` and `--stderr` when given, and 1 on a
miss (`error.code: verdict_missing` and `result.hit: false` in JSON). A verdict recorded
without evidence that was asked for is a miss. On a JSON hit, `result.hit` is true,
`result.outcome` contains the verdict and `result.wall_ms` the recorded time or null.
`cache verdict put --domain DOMAIN --key HEX --outcome JSON [--config HEX] [--wall-ms MS] [--stdout FILE] [--stderr FILE] [--tier TIER] [--test-cache DIR] [--offline] [--json]`
records a strictly positive verdict (`Passed`, `Exhaustive`, `Proved`,
`RefutedExpected` with non-empty label, or `Sampled` with `seeds_lo <= seeds_hi`)
in the same store. Negative or unclosed outcomes are refused. Each evidence file holds at
most 64 MiB. Its JSON reply reports `result.stored` on success.
Both commands use only local records. A `--tier` above `local`, and `--signed-only`, need
verdicts signed by a tester's remote, which they do not read or write, and exit 1.

Use the `result.cache_key` returned by `hirsel -C DIR cache info --json` verbatim
as the Actions cache key. The command discovers the workspace containing DIR.
It is null when the workspace, its lock, or builder identity is absent.
The lowercase SHA-256 digest binds the depot form, store version, namespace,
sorted builder IDs (trusted keys plus the signer), sorted trusted checker IDs, compiler identity,
host triple, installed receipt's archive SHA-256 (null for a local compiler),
sorted target set, build-settings fingerprint, and SHA-256 of the exact
workspace lock bytes. The default target is the host. Pass repeatable
`--target TRIPLE` and build `--set KEY=VALUE`
choices to describe the job. Settings cover the backend,
root limit, native instance limit, stack reservation, Place allowance and recording, including
the workspace members' declared launch settings. An ordinary source edit
with unchanged lock and settings preserves the lookup key. Each record's
compilation key still decides each hit.

Transfer package
dependencies separately as a closure archive: `hirsel vendor info --json`
gives `result.key`, `hirsel vendor --archive FILE` saves the locked closure and
`hirsel vendor import --archive FILE --package-store STORE` restores it
into a new store ([Packages §7](packages.md#7-package-archives-fetching-and-the-store)).
Skip dependency caching when `vendor info` reports a `result.skip` reason.

See [panic symbolization](../building.md#symbolize-a-runtime-panic) for the
build identity and symbols needed to resolve a particular image.

Native commands default to the compiler host's target. Use `--target` for a
different target.

Installation discovery uses the running compiler's filesystem path. If the
image is anonymous or its path has been deleted, Hirsel refuses with
`compiler was launched from an anonymous file with no install prefix`.

Product kits may provide additional target archives. The standalone
compiler selects its shell from checked reach unless the request supplies
a compatible runtime. `--logical-charge-report FILE` requests charge
observation for that build. Do not use instrumented images for timings.

An `--offline` or `--frozen` request reads, offers and uploads nothing at an HTTP remote cache: its
transport permission ([packages §8](packages.md#8-hirsellock)) is absent, so that cache
is skipped for that request as if none were configured, with no connection attempt, no name
lookup and no endpoint marked down. A `file://` remote cache needs no transport and is used as
in any other request. The Depot and worker pool below are separate: `--frozen` may use them and
`--offline` may not.

### Local builds and default test offload

`hirsel build` uses only local resources. It never contacts a registry, the Depot or a
worker pool. Fetch missing packages before building. Use `hirsel build --remote` to look
up an executable in the Depot and submit a miss to the trusted builder, which publishes
the result.

When the kit carries a remote client and the user's configuration names a
worker pool (`hirsel/native-build/client/depot.addr` under `$XDG_CONFIG_HOME`,
or `~/.config`), `test` uses it without a flag.

`test` without coverage sends the captured member to the pool. Only a pass is reported from
  there. A repeated request with the same inputs reuses the recorded pass
  unless it uses `--rerun`, `--grant` or `--sim`.

Everything else runs on this machine, as if no pool were configured: a package
or option the pool does not support, a busy or unreachable pool, a refusal, and
a failing test run, whose failure is reported from the local run. Default
offload therefore never exits 75 and never adds a refusal. `hirsel cache info`
counts the requests that fell back because the pool did not answer or runs
another compiler.

Identical requests that start together on one build cache ask the pool once. This holds for
`build --remote` and for a `test` without coverage, `--rerun`, `--grant` or `--sim`, with or without
`--remote`. The first request asks, and the others wait up to ten minutes, then check and use the
result it recorded. If it fails, is refused or is stopped, it records nothing and the waiting
requests ask for themselves. `test --remote` runs its tests even when an earlier run recorded a
pass; it uses only a pass recorded while it waited, and reports it as `cached`.

Only remote builds with the same origin share an executable. A local build does not use a
remote result. The cache does not share executables linked from a compiled batch after
the builder declines a request.

A build cache does not record which pool configuration received an executable. Give users who
trust different pools separate caches.

For automatic test offload, `client/compiler` must match this compiler’s digest.
A mismatch disables automatic offload and leaves test Depot lookups on. `hirsel cache info` then
shows `other-compiler` in place of `ready`, and the pool's digest. `HIRSEL_REMOTE=0`
also turns offload off. `HIRSEL_REMOTE=1` enables automatic test offload without a configured
`client` directory. Neither value enables remote builds.

`--local` compiles and runs one request on this machine, contacting neither the
pool nor the Depot. Use it for timings. It cannot be combined with `--remote`.
`--offline` and `HIRSEL_OFFLINE=1` forbid both as well. `--frozen` allows both.

### Remote compilation

Bare `--remote` on `build` or `test` selects the trusted kit's
configured coordinator. An explicit HTTPS origin must match the configured
origin. The client declares each action once in a single authenticated
coordinator session, and uploads source only to the worker run the
coordinator pins for that attempt.

The trusted client reads its coordinator and credentials from one directory, whose path is fixed in
its own image and which no environment variable moves. When this machine has no such directory,
`--remote` sends nothing, names the path it looked for and exits 75.

`hirsel build --remote [HTTPS_URL] [package-dir]` requires one
x86-64 Linux executable. A remote build accepts the same launch grants as a
local build, including `HostExec` when the client is given
`--grant Exec=host`. That approval is bound into preparation and reuse keys,
then the client attaches the host capability at the local standalone link.
When the program needs an `Exec`
policy or a foreign archive the client links the compiled partition with the
local policy and verified archive. The worker receives no vault values, policy
bytes or directory contents. Explicit worker counts, native instance limits and
program arguments remain refused before compiling.
`--store` and `--metrics` are unavailable remotely.
The client checks the package locally and sends a batch containing the
compiler identity and normalized recipe closure to the trusted builder.
Treat that closure as source code because it contains names and literals.

With `--json`, a remote build has the result of a [local build](#building-packages) of the same sources,
with the same values, without the fields that count work on this machine: `rechecked`, `reused`, and
`compiled`, `reused`, `lowering_hits`, `probe_hits` and `probe_misses` in `native`. When the
executable comes whole from the cache or the builder, `checked_definitions`, `reachable` and
`native.runtime_sha256` are null, because this machine did not work them out.

`hirsel test --remote` sends the captured member with the package store entries
and Git commit records its lock selects, so `--package-store` and published
dependencies work as they do locally.

With [coverage](../coverage.md), the worker runs the selected tests and returns the
merged profile, including run rows for `--coverage-runs`. The client writes `--coverage-out`
and reads `--coverage-base` and `--coverage-targets`. A missing profile or a compressed reply
larger than 65,472 bytes is an error. Without `--remote`, coverage always runs locally.

The worker reads a toolchain package from its own toolchain. A request can pin such a package by
its content root and size instead of holding its bytes. When a request pins any package, the worker
refuses it before it compiles anything if a toolchain package that the build reads has no pin,
has another root or size in the worker's toolchain, or is missing or damaged there.

The worker always reads the standard library from its own toolchain, and no request holds it. The
compiler's digest does not cover it. So a request can pin the standard library by the SHA-256 and
size of its capture, whether it pins packages or holds them whole, and one that pins a package must.
A worker with another standard library refuses the request before it compiles anything.

The client pins the standard library in every request, so a worker too old to read that pin refuses
the request rather than run it unchecked. The client also pins the toolchain packages when all of
these hold. Otherwise it sends every package whole.

- The request names no explicit origin.
- `client/compiler` records this compiler's digest. The listener refuses a request for any other
  compiler before a worker starts.
- `client/toolchain-pins` agrees on the standard library and on every one of those packages.

The pool's operator writes `client/toolchain-pins`, and the client never does. It is ASCII of at most
16 KiB, and every line ends in LF. The first line is `HIRTEST-PINS-1 COMPILER`, with the compiler's
digest. Each other line is `NAME@MAJOR ROOT SIZE`: a toolchain package that every worker holds, its
content root, and the length of its content in bytes. The line `std@1` is required, and has the
SHA-256 and length of the standard library's capture. Digests are lowercase hex, and numbers are
decimal without leading zeros. The lines are in byte order of `NAME@MAJOR` and none repeats. A file
in any other form counts as absent.

When that file lists another standard library, no request can suit the pool: `--remote` without an
origin refuses before it sends anything and names both, and default offload runs the test on this
machine.

A pool can change these libraries and keep its compiler. The operator therefore removes the file
before changing any worker and writes it once every worker has the new ones. The client reads it
again immediately before it sends a request that pins packages. If it changed, `--remote` refuses with
nothing sent, and default offload runs the test on this machine. A request already sent is never sent
again: a worker with other libraries refuses it before it compiles anything.

Every published, archive, Git and path dependency is always sent whole.

It also carries the directories the selected tests read, when both of these hold:

- the manifest declares each one as `ReadOnlyDir("PATH")`, for the tests or in the
  selected test's run;
- the command approves it, with `--grant Fs` for every declared directory or
  `--grant ReadOnlyDir=PATH` for one of them. `--grant Dir=.` approves only `Dir(".")`.

`PATH` is relative to the invoking directory, as it is locally. That directory and
the package must be in one Git checkout. The client sends every file beneath `PATH`
in the request, so an edit there makes a new request, and an earlier result does not
answer it. The worker checks the paths again and opens the directories read-only.
A declared directory is not approval to send it: without one of these options, `--remote`
refuses the tests that read it with `missing --grant Fs`.

A worker gives a test only `Clock`, `Random`, `Stdout`, `Stderr`, `Tasks` and `Telemetry`, the
directories above, and `Stdin` when the command names it. A test that declares and takes `Net`,
`Exec`, `Secret`, `Cred`, `Cores` or `Compiler` needs this machine. `--remote` refuses a selection
with such a test before it sends anything, and names the grant and its tests. Default offload runs
the whole selection on this machine. `hirsel test --list --json` names these tests in
`result.needs_host`, as `[{"grant": KIND, "tests": [DEFINITION, …]}]`.

`--grant Fs` also approves `Dir(".")`, the
[private directory of each test](capabilities.md#the-private-directory-of-a-test). It is empty,
so the client sends nothing for it, and the worker makes one for each test as a local run does.

The command is refused before anything is sent when:

- a selected directory is writable and is not `Dir(".")`, or is an `InstalledDir`, a directory view or a
  path that the launcher resolves;
- `--grant ReadOnlyDir=PATH` names a directory that the selected tests do not declare;
- `PATH` is absolute, or has a `.`, `..`, `.git` or `@store` component;
- `PATH` or anything beneath it is a symbolic link, a special file, an empty directory
  or the root of another Git checkout;
- the request would exceed 128 MiB with each pinned package counted whole, 8192 files or 256 directories. It is never truncated.

The following describes the builder service protocol for clients with
a configured Depot. Configure one trusted builder key and supply its bearer
token through `HIRSEL_BUILD_REMOTE_TOKEN`. Use an HTTPS origin without a
path, query or user information.

The client speaks to the builder under the same TLS policy as `test --remote`,
and never follows a redirect. See the [builder guide](../remote-build-runner.md)
for credentials, size limits and installation.

- `POST /v1/compute/session` with
  `Content-Type: application/vnd.hirsel.compute-session.v2` sends one
  length-prefixed `Declare` frame (u32 little-endian, at most 64 KiB) under a
  fresh random 128-bit attempt ID in lowercase hex. The declaration binds the
  64-hex action, kit, source manifest and compiler identities, the epoch of
  the rollout selection the client read, the caller,
  principal, role, target, builder or tester identity, profile, canonical
  grants and options, trust policy, audience, isolation approval, input and
  output bounds, and the retry class. A `Net` grant or a single handle always
  declares `Effectful`. It sends no program data. The coordinator answers 415 to
  any other version of the declaration. Otherwise it answers
  with zero or more `Queued` frames, then one decision: `Placed` with the
  worker, run and generation, `Terminal`, `Rejected` or `Undecided`.
- `PUT /v1/compute/run` sends the source (the batch for a build, at most
  32 MiB) with `Content-Type: application/octet-stream` and the
  `Hirsel-Action`, `Hirsel-Attempt`, `Hirsel-Worker`, `Hirsel-Run` and
  `Hirsel-Generation` of the pinned run, and answers with one decision frame.
  The client declares an attempt only while the rollout's selection is
  unfenced and matches its configured policy and generation. A fenced, different
  or changed selection exits 75. An unreadable or invalid one, or one under
  another policy, exits 2.
  The client accepts a placement only on its configured generation. A
  placement on another generation sends no source and exits 75.
  When the source arrives, the worker compares the declared generation and epoch
  with its own copy of the selection. If that selection is fenced, or differs in
  either, the worker runs nothing and the client exits 75. The caller runs the
  command again, which reads the selection again and declares a new attempt.
  A `Terminal` result is accepted only when it is bound to the exact
  declaration and within its output bound. A build publishes its results
  to the Depot and returns an empty result.
- When the session or the run is lost, the client makes exactly one
  `Status` lookup for its own caller, principal and attempt. It never
  declares the action again.
- Ctrl-C closes the session and exits 130.

A 429, 502, 503 or 504, a transport failure, an expired wait, a capacity
refusal, or custody that stays `Queued`, `Placed` or `Undecided` after the
lookup exits 75 and names the coordinator as unavailable. Any other refusal
or answer exits 2. The client never retries an attempt and never compiles a
missing partition locally. Running the request again reads the Depot first,
so it reuses whatever an earlier attempt published.

## Resident workspace checkers

Local `check`, `test`, and compatible `build` requests may reuse a
resident workspace checker. Hirsel keeps a per-user registry below the cache
directory and evicts the longest-idle workspace checker before exceeding the
default cap of four. A checker serving a request is ineligible for eviction.
If there are too few idle checkers to admit a new workspace, the command
compiles it directly. Evicting an entry whose checker is already gone starts
no process. Publisher daemons use a separate key and are never evicted.

For a local test suite that fits in one launch, the checker can discover the
tests and compile their image. It keeps the test sources and checked bodies
separate from the program's, so alternating `build`, `check` and `test` can
reuse both. The command still runs the tests and reports their results.
With `--report-phases`, each line about the checker's compile starts with
`resident` and goes to standard error, and the other lines are about the command.
Test requests with `--metrics`, or with both `--json` and `--report-phases`, compile
in the command that measures them.

A request that no checker answers is compiled by the command itself, with the
same result. `HIRSEL_RESIDENT_TRACE=1` says on standard error which happened:
`hirsel: resident pid N`, or `hirsel: no resident answered: ` and the reason.
Without it, the command still says so when a checker took the request and
stopped before it answered.

With or without resident workspace checkers, a build hands what it saves to a
publisher daemon, and saves it before it ends if no publisher takes it.
`HIRSEL_RESIDENT_MAX` sets the cap, and `HIRSEL_MAX_RESIDENTS` is accepted as
an equivalent name. Values are clamped to 16. A value of `0` disables resident
workspace checkers. The cap applies per user and newly admitted workspaces
evict the longest-idle entry when needed.

`HIRSEL_RESIDENT_IDLE_MS` sets the idle timeout in milliseconds for a resident
workspace checker. The default is 300000 ms and values are capped at 600000 ms.
An empty, malformed, or zero value uses the default. `HIRSEL_RESIDENT_MIN_AVAIL_MB`
sets the minimum Linux `MemAvailable` floor before a new checker may spawn. The
default is 4096 MiB, and the 15% `MemAvailable` to `MemTotal` floor also applies.
A value of `0` sets the absolute floor to zero while retaining the 15% floor.
Existing checkers remain reusable when the floor blocks a new process. Hosts
without `/proc/meminfo` continue without this guard.

A resident compiler is an explicit session. `hirsel serve` answers one session on standard
input and output and exits 0 when its input ends. The input is the line `session v1`, then
requests. Each request is the line `request MODE BYTES [ARGUMENT...]` followed by exactly
that many payload bytes, at most 134217728. Each answer is the line `response STATUS META BODY`,
naming the two byte counts, then that many bytes of JSON metadata and of result. Requests
are answered in order. A definition whose inputs did not change since an earlier request of
the same session is not checked again, and the metadata counts the definitions `checked` and
`reused`. A request that is refused answers with its status and the session continues. Input that
does not start with `session v1`, a malformed request line or a truncated payload ends
the session with status 64. State ends with the session, so two sessions share nothing.

`hirsel serve` takes no package. It refuses an unknown, repeated or out-of-range
[resident setting](../launch-settings.md#host-compiler-resident-idle-exit) with status 2 before it reads a request. It
listens on no socket and owns no other process, so it has no server to stop and no option
that stops one.

A host that wants a compiler to outlive one client owns it. The
[pack host](../../tools/pack-host/README.md) listens on a socket private to the user, gives each
connection its own `hirsel serve` child, applies the idle limit and answers
`pack-host serve --stop`. It lets running sessions finish before it exits.

Add `--watch` to a local `check` or `test` to run it once and then repeat
it when a source or manifest it reads changes. File discovery follows the
request's package and source inputs. A save that leaves every source token
and its location unchanged skips the next run. A newer edit cancels the
outstanding request. Checks and tests reuse their usual caches. With
`--json`, each completed request writes its own envelope. Ctrl-C ends the
watch session with status 130.

For `check --gpu PLAN --watch`, file discovery follows the plan and the
exact source bytes. Each completed check reports the current input revision,
including failures. Repairing a plan or creating a missing source resumes
checking. This mode requires a local plan and compiler. To replace a file
after successful edits use [`dev --gpu PLAN -o FILE`](gpu.md#editing-and-replay).

After an accepted upload, `test --remote` uses the Runner's
`Hirsel-Custody-Remaining-Ms` response header to bound polling and artifact
downloads. A peer that omits the header gets the historical 30-minute client
wait. An invalid header fails the protocol and triggers best-effort authenticated
cancellation.

The compiler reads two settings from its environment before any command runs:

- `HIRSEL_MEMORY_LIMIT` is a count of bytes, or a count followed by `K`, `M`, `G` or `T` for
  binary multiples, and is at least `65M`. On Linux it lowers the compiler's soft `RLIMIT_DATA`,
  which the processes it starts inherit. It never raises a lower limit the compiler inherited.
- `HIRSEL_JOBS` is a count from 1 to 999999. It caps the compiler's threads and the default
  `hirsel test` width.

Both counts are decimal without leading zeros. An empty, zero, malformed or out-of-range
value fails every command with status 2 and one line on standard error that names the
setting. The compiler does no work first.

`hirsel build` also reads `HIRSEL_FORCE_BUILD_ID`, any non-empty text of at most 4,096 bytes.
The build cache's keys then name that text instead of the running compiler, so two compilers
that generate the same code write the same keys in the same cache directory. It never changes
the executable. Such a build asks no remote cache. The cache records which compiler used each
text, and a build by another one refuses with status 1 rather than read records it did not
write; `hirsel cache clean` forgets them.

`hirsel build` also reads `HIRSEL_DISABLE_PASSES`, the names of
[passes to leave out](#native-build-options). An empty value names none.

If the compiler reaches its own limit during `test --workspace`, it exits 71
and prints the workspace member and phase in progress to standard error, if
known. It does not emit a completed JSON test verdict.

## Time limits

`hirsel check`, `build` and `test` take two wall-time limits. Each takes a
positive whole number followed by `ms`, `s`, `m` or `h`, or `none` for no limit.

| Limit | Bounds | Default |
|---|---|---|
| `--timeout DURATION` | The whole command, including the tests it runs. | `none` |
| `--compile-timeout DURATION` | Parsing, checking, lowering, code generation and linking of one package. | The manifest's budget, else `15m`. |

A package sets its own compile budget for each command with
[`Build.compile_timeout`](hdata.md#build-and-place). The flag replaces the manifest's
budget, and the manifest's budget replaces the default. A workspace command starts a
new compile budget for each member. Running tests spends none of it, since
`--test-timeout` bounds each test.

When a limit runs out, the command stops the processes it started and exits with
status 71. It writes one line to standard error and no completed report or verdict. The
line names the phase and package, or the pass and function when one is being
compiled, then the limit and the elapsed time:

```text
timeout: parse(local/app) exceeded 20ms --compile-timeout after 20ms
timeout: x86_64.encode(local/app@1/main/table) exceeded 60s compile budget from hirsel.hdata after 60.0s
```

If several functions are being compiled, the line names the one that has run longest.
Only a compiler running on x86-64 Linux names functions. Elsewhere the line names the phase.

A limit never changes an answer. A command that finishes within its limits gives the
same result as one without them. An invalid duration, either flag with `--watch`, and
`--compile-timeout` with `--remote` exit 2. An invalid budget in the manifest exits 1.

## Creating packages

| Form | Does |
|---|---|
| `hirsel new DIR\|SCOPED_NAME [--lib] [--flat] \| --place` | Creates an application, a library with a runnable main (`--lib`), or a Runner Place with live notes, a local issuer, a browser client, a transaction test, and a service test that serves the Place through its real request binding (`--place`). `--flat` puts an application's or library's sources beside `hirsel.hdata`. `--place` takes neither other flag. |
| `hirsel init [DIR] [--lib] [--flat]` | Creates the same application or library in an existing directory, by default the current one. |
| `hirsel init [DIR] --migrate [--dry-run]` | Moves a flat package's listed sources into `src/` and `tests/`. `--dry-run` prints the plan and writes nothing. |
| `hirsel init [DIR] --rollback` | Undoes a migration from its receipt. |

`hirsel new` creates `src/main.hirsel`, with `--lib` also `src/lib.hirsel`, and
`tests/tests.hirsel`, whose modules are `main`, `lib` and `tests`. With `--flat` the
same modules are `main.hirsel`, `lib.hirsel` and `tests.hirsel` at the package root.
The layout is only a starting point: `sources` and `tests.sources` in `hirsel.hdata`
list every file, and no command discovers a source from its directory. A Place keeps
its own [layout](../PLACES.md). `new` prints the files it created and the commands to
run next.

A directory argument such as `app` or `examples/app` creates `local/app` at
version `1.0.0`. An absolute directory names its package: `hirsel new /srv/work/notes`
creates `local/notes` at version `1.0.0`, and any missing directories above it. Its last
component must be a lowercase letter followed by lowercase letters, digits or `_`, at most 64
in all, and no component may be a symbolic link. `--place` and `hirsel init` take a relative directory only. A relative argument with a dotted first component followed
by `/` is read as a [scoped package name](packages.md#1-canonical-library-content).
For example, `hirsel new github.com/sam/json` creates `json/` with package
name `github.com/sam/json` at version `0.1.0`. An invalid scoped name is refused
before any files are written. Prefix a relative directory with `./` to use it
as a directory when its first component contains a dot.

In a fresh Place directory, run `hirsel dev` and open the printed public address over HTTP.
Dev generates the declared web SDK and admits its own public address as the browser Origin.
Run `hirsel dev token` in a second terminal in that directory and paste the token into the page.
The starter's `README.md` also shows how to make a sign-in link. Its fragment carries the
local credential. The page removes the fragment and presents the credential to the Place's
normal binding flow.
The `main.note_edits` event feed publishes each committed edit's note ID and text.

### Setting up an existing directory

`hirsel init` and `hirsel new` in an existing directory never overwrite a file. Both exit 2
and write nothing when the directory holds `hirsel.hdata`, `hirsel.lock` or a starter source
of either layout. Existing `.gitignore`, `AGENTS.md` and `README.md` files are kept.

`hirsel init --migrate` moves each file that `sources` lists to `src/` and each file that
`tests.sources` lists to `tests/`, keeping the path below the package root:
`views/page.hirsel` becomes `src/views/page.hirsel`. It changes those paths in
`hirsel.hdata` and nothing else there. Module names stay, so definition paths, test names and
dependents' references do too. Diagnostics name the new paths. These stay in place:

- a source already under `src/` or `tests/`
- assets, and every file the manifest does not list, such as an App's root `app.hirsel`

It refuses, with exit 2 and before writing anything, if a destination exists, a listed file
is missing or is not a regular file, a listed path leaves the package or uses `\`, or an
earlier receipt is present. `--dry-run` makes the same checks. With nothing to move it says so
and exits 0.

The files are copied first, then `hirsel.hdata` is replaced in one step, then the originals are
removed. An interruption at any point leaves a manifest whose listed files are all whole. The
receipt, `.hirsel-debug/layout-migration.json`, is written before the first copy and holds
each move and the manifest before and after it. `--rollback` moves each file back with its
current contents, so later edits survive, restores the manifest paths and removes the
receipt. It also finishes or undoes an interrupted run. Delete the receipt to keep the
new layout for good.

## Dev loop

`hirsel dev` requires an App and rebuilds each selected Place as its sources change and keeps its store across
sessions. A failed compile leaves the last activated edit serving. It does not apply
`app.memory` limits, which only an installed host does, and says so on standard error
unless `--json` is given.

| Form | Does |
|---|---|
| `hirsel dev [DIR\|FILE] [--member NAME] [--attach CONSUMER/SLOT=ADDRESS] [--disconnected] [--listen IP:PORT \| --port PORT] [--state DIR] [--fresh] [--link] [--no-reload] [--review \| --plan] [--json] [-- ARGS...]` | Runs the selected members of `app.hirsel` (or an explicit `.hirsel` App file). Repeat `--member` to select App keys (several services and at most one foreground entry). JSON edit receipts name the App member and its attempted, active and superseded identities. It refuses a selected member with a pinned class, whose recipe only a release can carry. Use [--review](#approving-what-an-app-asks-for) to ask before starting. |
| `hirsel inspect [DIR\|FILE] [--member NAME] --json` | Inspects the checked App plan (`Ship`, `Connect`, `Own`, `Release`), delivered files, inclusion reasons, bindings, effective rights, and unresolved checks without launching any program or running project setup ([APP-3](app.md#app-3-one-checker-four-independent-decisions)). |
| `hirsel dev [DIR] --record` | Refuses the request before starting a session. The diagnostic reads “hirsel dev does not support --record”. [Recording refusals](../recording.md#recording-builds) |
| `hirsel dev token [DIR] [--subject ID] [--lifetime SECONDS]` | Prints a signed local Place starter token. |
| `hirsel dev link hold in\|out\|both [DIR] [--json]` | Holds relayed bytes travelling toward the client, toward the Place, or both. |
| `hirsel dev link open [DIR] [--json]` | Releases every held byte in order. |
| `hirsel dev link cut [DIR] [--json]` | Closes every relayed connection and clears both holds. |
| `hirsel dev checkpoint NAME [DIR] [--json]` | Pauses the App at a clean cut, copies all its Stores, then reopens it. A completed copy replaces any earlier checkpoint with that name. |
| `hirsel dev restore NAME [DIR] [--json]` | Reopens the App with the rows saved in checkpoint `NAME`. An unknown name returns `unknown_checkpoint` without pausing the host. |
| `hirsel dev trace [DIR] [--state DIR] [--member KEY] [--json]` | Starts capture on the selected Place and prints its recent wire queries, transactions (`Transact` / `EventTx`), compute calls, and `places.call` operations. |
| `hirsel dev calls [DIR] [--state DIR] [--member KEY] [--json]` | Lists the wire queries, transactions (`Transact` / `EventTx`), compute calls, and `places.call` operations captured by that Place since tracing began, up to its ring capacity. Each row includes the operation, arguments, caller, outcome, duration and Store head when those values were retained. |
| `hirsel dev replay <SEQ\|last> [DIR] [--state DIR] [--member KEY] [--latest] [--json]` | Runs a captured wire query, transaction (`Transact` / `EventTx`), or compute call again at its recorded Store head without mutating the live Store or emitting live events, and compares the result with the original. `--latest` uses the latest head instead. The reply names the mode, requested head, effective head, and—for emitting `EventTx` writers—any would-be event emissions while enforcing registered event limits and feed declarations. A captured `places.call` acts through the Place's live grants, so replay does not run it: it refuses with `granted_entry` and exits 1. |
| `hirsel dev wait [DIR] [--json]` | Waits for the edit selected at invocation. Exits 0 when it activates, 1 on a failed edit and 75 if the outcome cannot be observed. |
| `hirsel status [DIR] --context dev [--ready] [--json]` | Reads the live session's current serving state. |
| `hirsel dev stop [DIR] [--json]` | Stops the session for the selected package. |
| `hirsel eval (EXPR \| FILE.hirsel \| -) [--dev] [--in-package DIR] [--store SOURCE [--at SELECTOR]] [--member KEY] [--what-if] [--step-limit N] [--byte-limit BYTES] [--row-limit N] [--read-limit BYTES] [--trace] [--json]` | Checks and runs a Hirsel expression or a module’s zero-argument `main()` on the pure evaluator. `--step-limit` counts [language steps](budgets.md#mem-30-step-bounds), including one for entry. Rendering has a separate 1 MiB limit across display and JSON together and a nesting limit of 128. Maps print in iteration order as `{key: value}` and as JSON arrays of key-value pairs. With `--dev` or `--store dev[:DIR]`, binds a read-only snapshot of the latest Store as `db` for an expression or passes it to `main(db: desk.Db)` for a module. Exits 0 on value, 1 on diagnostics, 2 on failure, 3 on cap. |

`--store dev:DIR` accepts a Store directory, a dev workspace or a session directory.
`--dev` and `--store dev` use `--in-package DIR` or the current directory.
For a live session, `--member KEY` selects the Place as for `dev calls`. A Store
directory already selects one Store and refuses `--member`.
The desk reads the public collections at one pinned head. `--row-limit` and
`--read-limit` bound the whole snapshot, including keys and stored values.
If either limit is exceeded the expression never runs. The JSON receipt reports
rows, stored bytes and desk exchanges. Only `--at latest` is supported.
The CLI rejects `--what-if`, `--trace` and `--libraries` for this read-only path.

`desk.get(db, "items", "7")` looks up key `7` in the same spelling used by
`store rows --key` and returns `Option[String]` containing the value as JSON text.
`desk.rows(db, "items")` returns a list in key order. Each row has `key_json`
and `value_json` strings. A missing key returns `None`. An unknown collection
fails the evaluation.

```sh
hirsel eval 'list.len(desk.rows(db, "items"))' --store dev:db
hirsel eval 'desk.get(db, "items", "7")' --dev --json
```

Dev prints a summary when the Runner finishes a wake, call or trigger and when
it reports a failure. A wake shows the time spent opening the store, preparing
registration and reaching serving. With `--json`, these summaries are `event` records with
`payload.event: "telemetry"` on the dev stream. Dev reads the Place's ring without a collector.

`dev trace`, `dev calls` and `dev replay` use the session in the current directory
or the given App directory. `--state DIR` selects the session started with that
directory, overriding the directory operand. With one Place the choice is automatic.
With several, pass `--member KEY`. An omitted or unknown key in a multi-Place
session lists all available keys. An unknown key also fails in a single-Place session.
Use the App member key printed by dev or the [key of a Place started at run time](launch.md#the-dev-loop).

Start tracing each Place before making calls. Wire queries, transactions
(`Transact` / `EventTx`), compute calls, and `places.call` operations share the
selected Place's capture. Sequence numbers and `last` belong to that Place's
capture. For example, run the first command, make a query or transaction on
`hub`, then run the other two commands.

```sh
hirsel dev trace --state run-a --member hub
hirsel dev calls --state run-a --member hub
hirsel dev replay last --state run-a --member hub
```

With `--json`, trace emits one event per recorded call. Calls and replay return
one result envelope each. The live Runner keeps its ring and replay snapshots
in memory. After it stops, `dev calls` without a member can still read an existing
`.hirsel-dev/calls.ring` in the given directory. That file does not identify a
member or contain the running Place's replay snapshots.

`--link` is off by default. When present it binds a second loopback listener on an OS-assigned port, which dev reports like its other addresses ([dev addresses](launch.md#the-dev-loop)), and runs a protocol-blind byte relay between that listener and the Place's ordinary listener. The relay copies bytes only; it never parses, rewrites, injects or drops an individual frame. `--link` is accepted only on `hirsel dev`. Clients under test connect to the link address; tools that must stay healthy keep using the ordinary public address. A session started without `--link` refuses the `link` verbs as unavailable. With `--json`, each verb returns only after the relay has applied the requested state. Because the relay never parses the wire, client outcomes such as `InDoubt`, `Gap` and `Reset` remain Runner-produced states rather than test doubles.

`hirsel dev token` reads the owner-only `.dev-issuer.jwk` in `DIR`, which
defaults to the current directory. The key must belong to the effective user and have
no group or other permissions. Use `chmod 600 .dev-issuer.jwk`. To rotate the key,
generate a fresh key with `hirsel new DIR --place` in a scratch directory. Replace
the project's `.dev-issuer.jwk` and the `x` public key in `auth.hirsel`'s `LOCAL_KEYS`
together. Run the Place with the new verifier, which rejects tokens signed by the
previous key. The command works without a running dev session. Paste
the token into the starter's sign-in form. The token expires after 600 seconds
by default. Use `--lifetime` to set a whole number from 1 to 3600 seconds.
`--subject` selects a nonempty UTF-8 subject of at most 64 bytes. It defaults
to `local`. The starter's `auth.hirsel` still allows edits only from `local`
unless the application policy explicitly admits another subject.

A registration that declares a view no session could serve fails the edit before it serves (RUNNER-SPEC §1.1 "Unservable bounds"). Describe reports `UnservableView(D, Room { requested: 20, available: A })`, where `D` is the view's definition identity, and `hirsel serve` prints `Place registration: view D cannot be served: its reply_max leaves A B for a 20 B Complete in the largest frame`.

A view whose declared `bytes` allowance A exceeds the publisher's staging bound S (derived from [`place.publisher_bytes`](../operator-settings.md#place-publisher-bytes) after slot binding and the outcome reserve, optionally capped by [`place.publisher_staging_bytes`](../operator-settings.md#place-publisher-staging-bytes)) fails the start when the Place opens (RUNNER-SPEC §1.1 "Unfunded views"). `hirsel serve` prints `Place publisher grant: view D declares a A B allowance but place.publisher_bytes leaves its queries S B of staging; raise place.publisher_bytes by at least (A - S) B or lower the view's bytes`.

### A throwaway session for a test

Give each test its own directory. `hirsel dev ./app --state DIR --listen 127.0.0.1:0 --json -- ARGS...`
uses `DIR/.hirsel-session` as its Fleet state directory. It creates the directory
if needed. A second directory can run the same App at the same time. Reusing the
first directory after stopping resumes its Stores and Catalog. Keep the same
listen address on restart. A port of `0` selects a free port on the first
start and reuses the recorded port on subsequent starts. Without `--state`,
the state directory is `.hirsel-dev/apps/ID` under the App workspace, where
`ID` is the first 16 bytes of the SHA-256 digest of the App key in hex.

The state directory holds the Catalog in `catalog/`, the Fleet's Stores and
objects, and each Place's `members/ID/addresses.json` while the session runs.
Member IDs use the same digest rule with the Place key. `dev-release` keeps
the previous ports. `dev-edit` names the running process and the last edit.
`dev-stop` requests a stop of that process. In a test directory, `dev-source`
records the source workspace for `wait` and the directory of the single selected local
issuer for `token`, if there is one. The key stays with its source.

Wait for the `address` record and the Place's `Serving` event before connecting.
Dev asks the host for the selected run's health after installation. A failed
run or one that does not become ready within a minute reports `Failed`.

Pass the same `DIR` to `hirsel status DIR --context dev --ready --json`,
`hirsel dev wait DIR --json`, `hirsel dev token DIR` and `hirsel dev stop DIR --json`.
A token needs one selected local issuer. Keep the token out of test logs.
Use `hirsel dev checkpoint NAME DIR --json` to save a known data set, then
`hirsel dev restore NAME DIR --json` to return to it. The running supervisor
stops its host, takes the App lock, and copies only `groups/`. It leaves the
Catalog, sealed values, objects and addresses in place. The checkpoint under
`checkpoints/` is named by the SHA-256 digest of `NAME`. Restore moves the
live Stores aside and installs a complete copy. If interrupted between
renames, dev recovers the previous Stores before it starts a host.
Both operations wait for the host to serve again. Superseded copies remain
in `.dev-copy-*` directories.
After stop succeeds the runner can remove its test directory.

`--fresh` starts with empty Stores and an empty Catalog, including sealed
values. It applies to the selected state directory, with or without `--state`.
Under the App directory lock, dev checks the workspace, App and directory
identities of the state and Catalog against the markers written at creation.
It refuses a live session or an unverified directory. It moves the entire
previous state to a unique sibling `.hirsel-previous-*/state` before creating
the new one. It leaves all earlier generations and other files in place.

The [`place.n_place`](../launch-settings.md#place-n-place) setting binds at session start. The session uses this allowance for describe, install and
serve. The local Catalog assigns the Place a streamed Store on `local_bucket`, with
`objects-cache=0`. A Directory Store from an earlier toolchain is refused. A Place that
can run both locally and under a Catalog uses `runner.group_store_target` to open
the Store selected by its launch. The build
options remain fixed for each session. The session uses the defaults of the
[`host.dev` settings](../launch-settings.md#host-dev-rescan).

## More commands

See the [command reference](cli-tools.md) for the following topics.

- <a id="workloads"></a>[Workloads](cli-tools.md#workloads)
- <a id="debug-commands"></a>[Debug commands](cli-tools.md#debug-commands)
- <a id="tape-commands"></a>[Tape commands](cli-tools.md#tape-commands)
- <a id="debug-commands-1"></a><a id="tape-debugging-commands"></a>[Tape debugging commands](cli-tools.md#tape-debugging-commands)
- <a id="sim-and-verify"></a>Simulation (`hirsel sim` runs discovered `@sim` functions under a deterministic virtual world with 16 seeds, `pct3`, bounded skew, and `--sim-fail-on-starvation` by default; see [Testing and simulation](../testing-and-simulation.md)) and checked-IR verification (`hirsel verify`; see [Checked IR verification](../checked-ir-verification.md))
- <a id="store-commands"></a>[Store commands](cli-tools.md#store-commands)
- <a id="coverage"></a>[Coverage](cli-tools.md#coverage)
- <a id="test-rounds-and-explanation"></a>[Test rounds and explanation](cli-tools.md#test-rounds-and-explanation)
  - <a id="test-selection-and-scheduling"></a>[Test selection and scheduling](cli-tools.md#test-selection-and-scheduling)
  - <a id="test-engines"></a>[Test engines](cli-tools.md#test-engines)
  - <a id="test-failures"></a>[Test failures](cli-tools.md#test-failures)
  - <a id="admission-sweeps"></a>[Admission sweeps](cli-tools.md#admission-sweeps)
  - <a id="io-sweeps"></a>[I/O sweeps](cli-tools.md#io-sweeps)
  - <a id="test-outputs"></a>[Test outputs](cli-tools.md#test-outputs)
  - <a id="law-report-file"></a>[Law report file](cli-tools.md#law-report-file)
  - <a id="test-debugging"></a>[Test debugging](cli-tools.md#test-debugging)
- <a id="registry-publication-and-routing"></a>[Registry publication and routing](cli-tools.md#registry-publication-and-routing)
  - <a id="commands"></a>[Commands](cli-tools.md#commands)
  - <a id="signers"></a>[Signers](cli-tools.md#signers)
  - <a id="enrollment"></a>[Enrollment](cli-tools.md#enrollment)
  - <a id="agent-contract"></a>[Agent contract](cli-tools.md#agent-contract)
- <a id="exporting-library-assets"></a>[Exporting library assets](cli-tools.md#exporting-library-assets)
- <a id="vendoring-a-workspace"></a>[Vendoring a workspace](cli-tools.md#vendoring-a-workspace)
- <a id="finding-libraries"></a>[Finding libraries](cli-tools.md#finding-libraries)
- <a id="adding-a-dependency"></a>[Adding a dependency](cli-tools.md#adding-a-dependency)
- <a id="updating-dependencies"></a>[Updating dependencies](cli-tools.md#updating-dependencies)
  - <a id="reviewing-an-editable-release"></a>[Reviewing an editable release](cli-tools.md#reviewing-an-editable-release)
- <a id="auditing-dependencies"></a>[Auditing dependencies](cli-tools.md#auditing-dependencies)
- <a id="proving-rules"></a>[Proving rules](cli-tools.md#proving-rules)
- <a id="cpu-profiles"></a>[CPU profiles](cli-tools.md#cpu-profiles)
  - <a id="host-sealed-secrets"></a>[Host-sealed secrets](cli-tools.md#host-sealed-secrets)
  - <a id="offline-documentation"></a>[Offline documentation](cli-tools.md#offline-documentation)
