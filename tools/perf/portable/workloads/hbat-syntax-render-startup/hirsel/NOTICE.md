# Sources

[htools at 14064d78132d327f61bf002ec36dae50c2792147](https://github.com/hirsel-lang/htools/tree/14064d78132d327f61bf002ec36dae50c2792147)
provides the [highlighter](packages/highlight/highlight.hirsel), its laws and
the [hbat CLI](tools/hbat/main.hirsel) under the [MIT license](LICENSE).
The highlighter source is unchanged. Its SHA-256 is
`507230db94af745937f5577c0c6fbed44904b781db81497d000febe116ed1e48`.
The CLI uses a width-four number field and a single space before the source,
and returns 1 for failed whole-file reads. The workload formats manifests,
uses a read-only directory, raises the build memory limit, adds CLI laws
and supplies the [warm driver](bench/main.hirsel).

The [lock](../hirsel.lock) pins [term 1.1.0](https://github.com/hirsel-lang/term/tree/6c4e1ccbec8422673628aa3f84d33f34191cd9b4).
The [store](../vendor/) includes that package under its [MIT license](term-LICENSE).
The [Makefile](../Makefile) downloads [bat v0.27.0](https://github.com/sharkdp/bat/tree/a1a7917e6bdceb8ba0563254b339935df914c9db)
and builds the stock CLI and a separate [adapter](../peer.rs) against its locked dependencies.
