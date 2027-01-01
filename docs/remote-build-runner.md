# Remote build runner

A remote build runner compiles release build requests for one native target and
publishes the signed results to a Depot. The caller keeps checking, planning,
linking and installing. The runner never runs requested code and never returns
compiled bytes directly. The caller reads them from the Depot through its usual
trust checks.

A runner host serves one role: a test runner executes target tests, and a build
runner answers build attempts only. Install them on different hosts. Every
authorized client of a builder shares one trust domain, so use a private Depot
dedicated to that domain. Anyone allowed to read its main namespace can read
the compiled code and debug information. A token distinguishes attempts within
the domain and provides no isolation between readers of the same Depot.

## Shader jobs on a Compute pool

Run a [shader plan](spec/gpu.md) with the same build principal and pool
selection as a native batch.

```sh
hirsel build shaders --gpu triple.gpu.json --release --remote -o triple.spv --json
```

An intact local GPU cache hit skips transport. On a miss the driver sends the
captured plan and files, driver identity and exact installed shader program
digest. The worker profile in `tools/hirsel-gpu/worker` links the same pure
job compiler used by `hirsel-gpu --job`. It uses the build worker’s existing
grants. Compiling a shader requires no GPU device.

Use one generation with a GPU-aware remote client, Build worker, Compute
worker and build publisher. The publisher signs the result in
`gpu-build-cache/v1` under the hash of the entire request. A compiler
diagnostic is distinguishable from an artifact. The driver checks the
request hash and exact output length before writing anything.

The pool binds the x86-64 Linux shader image. A different host image, even
from the same source revision, has a different pin. A foreign pin or an
older pool that accepts only native partitions fails the remote request.
To build locally in that case, omit `--remote`.

## Install

The build runner reuses the test runner's installer, HTTPS supervisor, tokens,
runner profile and attempt custody. See "Runner installation" in
[the launch spec](spec/launch.md#runner-installation). Provision the shared files
first. Place `tls.pem`, `tls.key` and `tokens` in `/etc/hirsel-runner`. Add the
builder identity from the table below.

| File in `/etc/hirsel-runner` | Mode | Contents |
|---|---|---|
| `builder.hdata` | 0600 | A `user_v1.Config` whose `cache` names the builder Depot |
| `builder_key` | 0600 | A PKCS#8 Ed25519 private key used only for builds |
| `builder-depot-token` | 0600 | Optional bearer token for an authenticated Depot |

All three must be regular files owned by root. The installer refuses any other
owner or a mode that grants group or other access. List the public key of
`builder_key` in `cache.trusted`. Do not list it in `trusted_testers` or
`trusted_checkers`. Do not reuse a tester's `signing_key`. A Depot write
signed by this key claims that this runner's compiler produced the result, so
give each build host its own key.

```text
user_v1.Config(
  routes: [],
  cache: Some(Remote(
    url: "https://depot.example",
    namespace: None,
    trusted: ["<64 hex digits of the builder public key>"],
    trusted_checkers: [],
    trusted_testers: [],
    verdict_epochs: [],
    signing_key: None,
    read_auth: Some(Bearer(File("builder-depot-token"))),
    write_auth: Some(Bearer(File("builder-depot-token"))),
    settings: Some(RemoteSettings(
      record_bytes: Some(1048576),
      blob_bytes: Some(8388608),
      work_bytes: Some(67108864),
    )),
  )),
)
```

Leave `signing_key` unset, because the supervisor binds it to the credential
`builder_key`. If the Depot needs authentication, the only allowed auth is
`Bearer(File("builder-depot-token"))`. The supervisor refuses to start on any
other binding or with a key missing from `cache.trusted`. It also refuses to
start if it cannot open the Depot.

Then install as root with the target-native toolchain:

```sh
sudo hirsel up --role runner --runner-profile /etc/hirsel-runner/runner-profile.hdata
```

The installer chooses the role from the files present. With `builder.hdata` it
installs `hirsel-build-attempt.service` and removes any
`hirsel-test-attempt.service`. A host with both `builder.hdata` and
`verdict.hdata` is refused. Changing role uses the same drain fence and recovery
as a profile change, and requires an empty attempt slot.

The installer also provisions the `hirsel-build` account. It runs the build
worker in group `hirsel-test`, so the supervisor can read its scratch.

## What runs where

| Process | Account | Holds | Network |
|---|---|---|---|
| `hirsel-runner.service` supervisor | `hirsel-runner` | TLS key, tokens, `builder_key`, Depot token | Yes |
| `hirsel-build-attempt.service` worker | `hirsel-build` | The request on stdin, its scratch | None |

systemd passes the builder files to the supervisor only, as credentials. The
worker cannot reach `/etc/hirsel-runner`, `/var/lib/hirsel-runner`,
`/var/cache/hirsel-runner` or `/run/credentials`. It has private networking,
no capabilities, `NoNewPrivileges` and `RestrictSUIDSGID`. It runs under the
profile's memory, CPU, task, file and time limits on the `nosuid,nodev`
scratch tmpfs. It reads the admitted request from
`/run/hirsel-runner/build-input`, which is read-only. It writes either `result`
or `diagnostic` to its scratch and exits.

## One attempt

The runner admits one attempt at a time, across all principals. The client
first sends an authenticated `GET` to the attempt URL with `/admission`
appended and the three identity headers below. A matching runner returns
204 without reserving the nonce. Only then does the client send program data.

1. `PUT /v1/build-attempts/<32 lowercase hex nonce>` with the client's bearer
   token. The content type is `application/vnd.hirsel.build.v1` and the body
   holds 1 byte to 32 MiB.
2. Before reserving anything or reading the body, the supervisor checks three
   headers. `Hirsel-Compiler` must be this runner's compiler identity.
   `Hirsel-Target` must be its native triple. `Hirsel-Builder` must be the
   public key of `builder_key`. A mismatch returns 412, with `compiler`,
   `target` or `builder` as the body, and uses no nonce.
3. The supervisor records the principal and nonce in its admission journal
   before it starts anything. It starts custody at that moment. It receives the
   body, then validates it with the compiler's request validator. A refused
   request returns 422 with a diagnostic. An accepted one returns 202 with
   `Hirsel-Custody-Remaining-Ms`. The supervisor keeps its own descriptor for
   the admitted bytes.
4. The worker decodes up to 256 MiB of compressed program data after expansion.
   It checks CoreIR, selects the matching installed standard library, computes
   the program facts and derives release keys. Only requested misses are
   lowered. A key absent from the derived plan fails the attempt. The result
   may be at most 32 MiB.
5. When the worker exits, the supervisor stops the attempt unit. It confirms
   the attempt cgroup is empty before it reads anything the worker wrote.
   After reading the result, it checks custody again. If the deadline has
   arrived, it discards the result without starting publication. Otherwise it
   publishes on a fresh Depot session, using the request bytes from its
   retained descriptor and the worker's result. The supervisor checks the request
   digest, ordered keys and lengths against the retained request. It trusts
   the installed compiler to derive keys and produce the matching objects.
6. `GET` on the same URL returns 202 while upload, compilation or publication is
   live. It returns 200 with an empty body only after the Depot write has
   finished. It returns 422 with a diagnostic when the worker failed, the result
   was missing or too large, or publication failed.
7. `DELETE` cancels and frees the slot. Send it after reading a final status.

A 200 or 422 stays readable until DELETE or the custody deadline. After that,
or after the supervisor restarts, the nonce answers 503 and can never be
reused. A client that loses a reply should check the Depot, which is
authoritative, and use a new nonce for any new attempt.

Cancelling a running worker reaps its cgroup and publishes nothing.
Cancellation or custody expiry during publication allows the Depot write to finish. A
committed publication remains valid. The slot stays busy (429) until that
write ends.

| Status | Meaning |
|---|---|
| 204 | Admission probe matched (no nonce reserved), or `DELETE` cancelled and freed the slot |
| 202 | Accepted, or still running or publishing |
| 200 | Published in the Depot |
| 400 | Malformed request, identity header, or incomplete body |
| 401 | Unknown token |
| 404 | Wrong route, nonce shape, or a nonce never admitted |
| 409 | Nonce already used by this principal |
| 412 | Compiler, target or builder key do not match this runner |
| 413 | Body over 32 MiB |
| 415 | Wrong content type |
| 422 | Request refused, build failed, or publication failed |
| 429 | The slot is busy, or an installation is in progress |
| 503 | Expired, cancelled, restarted, or unavailable |

## Limits

The [runner profile](spec/launch.md#runner-installation) limits the worker. The
custody deadline covers upload, validation, and compilation, and is rechecked
before starting publication. Once publication starts, it has no deadline of its
own, and the slot stays busy until the Depot write returns. The supervisor is
limited to 512 MiB of memory.
