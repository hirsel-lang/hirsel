# Native build services

Review the two private TCP endpoints from the checkout root with
`hirsel inspect deploy/native-build/app.hirsel --json`. Check the package
identities under `release.packages` and both `connect.exports` rows.

| Program | Package in the compiler workspace | Review address |
| --- | --- | --- |
| depot | hirsel-depot-server | 127.0.0.1:17443 |
| executor | hirsel-executor | 127.0.0.1:17444 |

The workspace links select the same sources as the kit. Build from the
canonical `compiler/` paths. Both entries are native programs. The App
describes their topology. Fleet must provision their grants, arguments and
processes separately. The hosted Place planner cannot activate these entries.
Use one executor per host and assign it either the build or the test role.
Keep both ports private. For a non-loopback install, review the actual listen
IP in the App, the Net grant, the service arguments and the client address
together. Pin the TLS name independently of that numeric address.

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

Set `WORK_BYTES` to `134217728` (128 MiB) for both services. This bounds a
single transfer and the Depot's individual object reads. The allowed range
is 1 through 268435456 bytes. It neither reserves disk nor limits accumulated
packs. Keep the root filesystem budget below 20 GiB by placing Depot state,
persistent executor attempt directories and kit staging on data volumes.
Bound logs separately. The worker's per-attempt tmpfs uses memory.

## Operator inputs

Use a matched Linux x86-64 kit. Supply the compiler identity printed by
`hirsel --version` as `COMPILER_HEX`. The separate executable pins used by
the supervisor and Exec profiles are SHA-256 digests of the installed files.
Use lowercase hex throughout.

* Depot takes `LISTEN_IP TLS_NAME SIGNER_HEX WORK_BYTES`. Bind `Args`,
  `Stderr`, `Clock`, a Net listen rule for TCP 17443, `ReadOnlyDir=config`,
  `Dir=state`, `Secret:tls=file:tls.key tls_serve` and
  `Secret:token=file:token mac`. Install the PEM chain in `config/chain.pem`
  and the matching PKCS#8 DER private key in `tls.key`. The signer is the
  admitted builder's Ed25519 public key.
* Executor takes the same four arguments followed by
  `ROLE COMPILER_HEX x86_64-unknown-linux-gnu`. Use the role's signer and
  separate credentials. Change the listen rule to TCP 17444 and replace the
  state grant with `Exec=FILE supervisor`. Pass `--hirsel-exec=FILE supervisor`
  as one argument before the service arguments. Bind the profile's `state`
  key to the absolute supervisor working directory. Pin the executable with
  one empty argument form and no environment entries.
* Follow the [supervisor installation contract](../../runtime/hirsel-executor-supervisor/README.md)
  for delegation, accounts, mounts, worker pins and publication. Bind the
  publisher's read-only config by absolute path outside supervisor state.
  Provide `role`, `compiler`, `depot.addr`, `depot.name` and `roots.pem`.
  Scope the Depot token to `tls_send(DEPOT_NAME)`, pin the trust bundle in
  the Net TLS rule and allow only the Depot socket. The test publisher
  validates the request-bound result without writing a build record.
* The remote client needs `compiler`, `roots.pem`, numeric `.addr` files
  including ports and DNS `.name` files for `depot`, `build` and `test`,
  plus `build.key` and `test.key` containing the corresponding public keys.
  Grant separate `builder`, `tester` and `cache` tokens, each restricted to its
  peer with `tls_send`. Match Connect and TLS rules to the addresses, names,
  ports and SHA-256 of the roots file. Keep all private material outside the
  workspace and the worker kit.

Before enabling traffic, submit a fresh grant-free build, link and run its
signed result, then repeat with the builder stopped to check the Depot read.
Run a selected test and check its executed count. Verify a different token
gets HTTP 401 with no new attempt or Depot object.
