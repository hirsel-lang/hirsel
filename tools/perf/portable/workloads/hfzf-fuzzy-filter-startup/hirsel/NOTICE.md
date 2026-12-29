# Source and licensing

The [htools](https://github.com/hirsel-lang/htools/tree/78df9dd3cb5a00d5d79f29f4d7dde977092fb2be)
snapshot supplies `packages/fuzzy` and `tools/hfzf` under the [MIT license](LICENSE).
The fuzzy package and the CLI program source are unchanged. The workload formats
the CLI manifest and adds `tools/hfzf/laws.hirsel`. The workspace and `bench`
adapter belong to this benchmark.

The frozen store contains [strsim 1.0.0](https://github.com/hirsel-lang/strsim/tree/647b0dc7574408aff2bcd28192df59912690bc8f)
under its [MIT license](strsim-LICENSE). The workspace lock pins the published
package root and Git revision.

The Makefile downloads [skim 5.9.0](https://github.com/skim-rs/skim/tree/fe2bfbed9f85712e31d4fd5fedb6f15a81bb1a57)
under its upstream MIT license and builds the CLI and the local Rust adapter
against the same locked dependency graph.
