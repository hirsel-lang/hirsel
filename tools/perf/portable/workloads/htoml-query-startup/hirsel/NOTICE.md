# Sources

[htools at 78df9dd3cb5a00d5d79f29f4d7dde977092fb2be](https://github.com/hirsel-lang/htools/tree/78df9dd3cb5a00d5d79f29f4d7dde977092fb2be)
provides [toml_ops](packages/toml_ops/toml_ops.hirsel), its laws, and the
[htoml CLI](tools/htoml/main.hirsel) under the [MIT license](LICENSE).
`toml_ops.hirsel` is unchanged (`03fd52b65afd11da2b53cd30d194af334f0679ddef530cd76d14a5ab4241af80`).
The CLI drops three obsolete `waits` markers from `tools/htoml/main.hirsel`
(`dd2667dd70b53d4c08613d9d5eb7baf1705847d5fdb13ee37685ea1f2450d440`).
The workload adds CLI package tests in `tools/htoml/laws.hirsel` and the warm
batch driver in `bench/main.hirsel`.

The [lock](../hirsel.lock) pins [hirsel.ai/toml@1](https://github.com/hirsel-lang/formats/tree/6eb7a7ac4bce872d8a8dc7cb4d141d1346287374/packages/toml)
(`sha256:aab6c4f99fe9058ad41258bc8dd9509ddf3c4e43048591ce690c27905fdeac9d`) in
the offline [vendor store](../vendor/).

The [Makefile](../Makefile) downloads [tamasfe/taplo 0.9.3](https://github.com/tamasfe/taplo/tree/ab68333d17afab9319d0516b311a71bde828f900)
and builds the stock `taplo` CLI plus a separate [warm peer adapter](../peer.rs)
with `-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1`.
