# Core and standard library laws

Three packages hold the laws. Each law is an `@test` that runs in its own process.

| package | manifest | laws |
|---|---|---|
| `local/stdtests` | `core/std/tests/hirsel.hdata` | public `std` operations |
| `local/coretests` | `core/core/tests/hirsel.hdata` | public `core` operations |
| `local/std_internals` | `core/hirsel.hdata` | private `std` functions |

Run them from the checkout root with a CLI staged from this checkout, since the CLI embeds
its core and standard library:

    hirsel test core/std/tests --all --grant Tasks --grant Clock --grant Random --grant Env --grant Net --grant Fs --grant 'Secret:token=file:granted_secret tls_send(alpha.test) kdf'
    hirsel test core/core/tests --all --grant Tasks --grant Clock --grant Random --grant Env --grant Net --grant 'Secret:token=file:granted_secret tls_send(alpha.test) kdf' --grant 'Cred:issuer=synthetic-v1'
    hirsel test core --all --grant Tasks --grant Clock --grant Random --grant Env

`--filter map_laws/` selects the laws of one module, and `--exact` selects one law.
`--grant Fs` covers the read-only directories the `core/std/tests` manifest declares. `Net` covers its
loopback, Unix socket, refused-address and test TLS rules. For example:

    hirsel test core/std/tests --all --rerun --grant Net --grant Tasks --grant Clock --exact local/stdtests@1/uri_laws/rfc_normal

## Writing a law

- Derive the expected value from the specification, a published vector or an independent
  implementation, and name that source above the law.
- A law file is an outside package. It names std modules in full (`std.json.parse`) and
  reaches no private definition.
- A law of a private function goes in a file that the `core/hirsel.hdata` manifest lists
  under the same module name as the source it tests. A module may span several files, so
  the law sees the module's private names.
- Add the law to `cases.txt` beside its manifest, one `MODULE/NAME` per line. The
  [law board](../../tools/law_board/README.md) names each difference between that file, the
  `@test` functions in the sources and the laws `hirsel test` lists, so a law cannot vanish or
  sit in an unlisted file unnoticed.
- `support.hirsel` isolates a body and names its cause (`cause`, `ended`), captures output
  with an optional write fault (`captured`, `faulted`) and runs a body on a simulated network
  (`simulated`).
- A law of a schedule takes `seed_grant: Env` and passes `support.seed(seed_grant, usual)` to
  its world. The nightly campaign supplies other seeds through that variable.
- A law that needs more than the default memory has a `runs` entry in the manifest.
- `granted_secret` is a published test value that the laws use as a granted credential.

## Vector suites

These suites read their pinned inputs at run time through read-only directory grants. Use
`--rerun` so that edits to the fixtures reach the tests.

    hirsel test core/vector-tests/std_cases --frozen --all --rerun --grant Fs --fixture root=core/std/tests/vectors -j 2
    hirsel test core/vector-tests/core_cases --frozen --all --rerun --grant Fs --fixture root=core/vector-tests/core_cases/vectors -j 2
    hirsel test config/schema --frozen --all --rerun --grant Fs -j 2

The schema package compiles the source declarations that the fixture documents use.
