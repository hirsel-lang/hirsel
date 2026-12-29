# Native build services

The [native-build App](../../compiler/app.hirsel) uses the Depot Program in
the [compiler workspace](../../compiler/hirsel.hdata). Run these commands
from the checkout root and choose a new output path for each archive.

The pinned bootstrap seed cannot read the workspace field `apps`. Until a newer
seed is pinned in `tools/compiler_cycle/seed.py`, add this line to your local copy
of `compiler/hirsel.hdata` before you run the App commands, and do not commit it:

```
apps: [("app.hirsel", "native-build")],
```

```sh
hirsel check compiler/hirsel-depot-server
hirsel inspect compiler/app.hirsel --json
hirsel deploy compiler/app.hirsel --plan --offline --json
hirsel pack compiler/app.hirsel --offline -o native-build.hpkg
hirsel inspect native-build.hpkg --json
```

| Hosted Program | Package | TCP listener |
| --- | --- | --- |
| depot | hirsel-depot-server | 0.0.0.0:17443 |

In the inspection result, check the App key `native-build`, the `depot`
root under `release.roots`, its `HostedProgram` declaration in `provenance`,
and the listener under `connect.exports`.
The [Depot manifest](../../compiler/hirsel-depot-server/hirsel.hdata)
declares the Program's grants. Run `hirsel check compiler` to check the App
and all workspace members together.
Offline planning leaves the recipe binding to the operator. Archive review grants no permission to start a process.

The socket listens on all IPv4 interfaces. The `0.0.0.0/0` listen rule
allows only its service port. Restrict ingress to authorized private peers
before startup. For a single-interface deployment set the App address,
a matching /32 Net rule and `LISTEN_IP` together. Give clients a
routable address and pin the TLS name independently.

## Storage before startup

Mount a dedicated persistent data volume at the Depot working directory's
`state` before starting the process. Require the mount, check its device
identity and refuse startup if it resolves to the root filesystem. With
systemd use `RequiresMountsFor=` and `AssertPathIsMountPoint=` on the absolute
state path. Make the mounted directory writable only by the Depot account.
Keep the unmounted directory root-owned and unwritable by that account.
Use a filesystem quota, monitor free bytes and inodes and stop admission
before the volume fills. Preserve the exclusive lock, catalogs and referenced
packs together.

Set `WORK_BYTES` to `134217728` (128 MiB). This bounds a
single transfer and the Depot's individual object reads. The allowed range
is 1 through 268435456 bytes. It neither reserves disk nor limits accumulated
packs. Keep the root filesystem budget below 20 GiB by placing Depot state,
launcher state and kit staging on data volumes.
Bound logs separately. The worker's per-attempt tmpfs uses memory.

## Operator inputs

Use a matched Linux x86-64 kit. Supply the compiler identity printed by
`hirsel --version` as `COMPILER_HEX`. The separate executable pins used by
the job launcher are SHA-256 digests of the installed files.
Use lowercase hex throughout.

* Depot takes `LISTEN_IP TLS_NAME SIGNER_HEX WORK_BYTES`. Bind `Args`,
  `Stderr`, `Clock`, `Tasks`, a Net listen rule for TCP 17443, `ReadOnlyDir=config`,
  `Dir=state`, `Secret:tls=file:tls.key tls_serve` and
  `Secret:token=file:token mac`. Install the PEM chain in `config/chain.pem`
  and the matching PKCS#8 DER private key in `tls.key`. The signer is the
  admitted builder's Ed25519 public key.
* The [Compute coordinator](../../compiler/hirsel-compute-coordinator/README.md) and each
  [Compute worker](../../compiler/hirsel-compute-worker/README.md) take
  `LISTEN_ADDRESS TLS_NAME`. Their READMEs list the config files and grants.
* The Compute worker asks the root [job broker](../../runtime/hirsel-job-broker/README.md)
  to start a [job launcher](../../runtime/hirsel-job-launcher/README.md) per attempt. Configure its delegation, accounts, mounts and worker pins
  before admitting jobs. Bind each publisher's read-only config outside
  launcher state under a separate service identity.
  Provide `role`, `compiler`, `depot.addr`, `depot.name` and `roots.pem`.
  Scope the Depot token to `tls_send(DEPOT_NAME)`, pin the trust bundle in
  the Net TLS rule and allow only the Depot socket. The test publisher
  validates the request-bound result without writing a build record.
* The remote client talks to one Compute coordinator and the Depot. It needs
  `policy`, `compiler`, `kit`, `generation`, `caller`, `principal`, `profile`,
  `isolation`, `roots.pem`, numeric `.addr` files including ports and DNS `.name` files
  for `compute` and `depot`, plus `build.key` and `test.key` containing the
  builder and tester public keys. Grant separate `builder`, `tester` and
  `cache` tokens, each restricted to its peer with `tls_send`. Match Connect
  and TLS rules to the addresses, names, ports and SHA-256 of the roots file.
  Keep all private material outside the workspace and the worker kit.
* The client obtains a fresh attempt ID and declares each action once.
  An optional `resources.json` in its configuration sets the guest envelope.
  It resumes `Queued` with authenticated `Status`, sends source only after
  checkout and makes at most one recovery lookup when custody is lost.
  A placement on a generation other than the approved one exits as
  unavailable before any source byte is sent.
  An undecided custody exits as unavailable and is never retried.
* Mount the rollout directory read-only at `rollout` inside the client's
  configuration directory. Mount the directory itself, so that the client sees
  each atomic replacement of `active.json`. Never copy the file, bind it alone
  or use a symlink. The configuration grant already covers it.
  `policy` and `generation` are the approved SHA-256 values for that selection.
  `build`, `test` and `release` read the selection before any request. They
  exit 2 when it is missing, malformed or under another policy, and 75
  when it is fenced or names another generation. They read the selection and
  the approved files again just before declaring the attempt, and exit 75 if
  anything changed. The declaration carries the selection's epoch. The attempt stays on
  its own generation and epoch, and the worker refuses to start it, exit 75, once either
  is fenced or replaced. Run the command again to declare under the new selection.
  `lookup` reads only the Depot and ignores the selection.
* `observe [DEPOT_OBJECT_SHA256]` reports what the client's own credentials see
  under the serving selection. It runs no build. Standard input is empty, or a
  `test` request whose placement supplies the worker's pin. Each bearer also
  declares the other role, which must be refused, and the client asks the Depot
  once without a token and once for an absent object. Standard output is one
  frame: the object's length and the record's length as little-endian 64-bit
  words, the object, then the record.
  `remote.observation.collect` checks the frame and publishes `depot.object`,
  then `session.json`. A fact the client did not observe is `null`. That is
  always so for `sampled_ms`, `running`, `waiting` and `holder`, which no
  service tells a client. `workers` holds only the worker that ran the test.
  `transport` is `simulated` when either peer has a loopback address.

Before enabling traffic, submit a fresh grant-free build, link and run its
signed result, then repeat with the coordinator stopped to check the Depot
read. Run a selected test and check its executed count. Verify a different
token gets HTTP 401 with no new attempt or Depot object.
