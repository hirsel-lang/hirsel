# Sources

[htools at 78df9dd3cb5a00d5d79f29f4d7dde977092fb2be](https://github.com/hirsel-lang/htools/tree/78df9dd3cb5a00d5d79f29f4d7dde977092fb2be)
provides [toml_ops](packages/toml_ops/toml_ops.hirsel), its laws, and the
[htoml CLI](tools/htoml/main.hirsel) under the [MIT license](LICENSE).
Both `toml_ops.hirsel` (`03fd52b65afd11da2b53cd30d194af334f0679ddef530cd76d14a5ab4241af80`)
and `tools/htoml/main.hirsel` (`f1968d37e000b34beb6704d42c65c008d07cebb3cd19d385363da78bbd020505`)
are unchanged from commit `78df9dd3cb5a00d5d79f29f4d7dde977092fb2be`.
The workload adds CLI package tests in `tools/htoml/laws.hirsel` and the warm
batch driver in `bench/main.hirsel`.

The [lock](../hirsel.lock) pins [hirsel.ai/toml@1](https://github.com/hirsel-lang/formats/tree/b4138fc0cf2c674a8b91a1791d9234d8eda2376b/packages/toml)
(`sha256:e3fc6d443993e892ebae34fa644e7b5beddacf4c1bfb92063daeb07095b707f6`) in
the offline [vendor store](../vendor/).

The [Makefile](../Makefile) downloads [tamasfe/taplo 0.9.3](https://github.com/tamasfe/taplo/tree/ab68333d17afab9319d0516b311a71bde828f900)
and builds the stock `taplo` CLI plus a separate [warm peer adapter](../peer.rs)
with `-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1`.
