# Pre-1.0 status

Hirsel is pre-1.0, so disk layouts, wire protocols, and CLI schemas can break cleanly across prereleases with no compatibility shims. Store checks its format word before locking or writing, failing closed on any mismatch instead of corrupting data. Back up every Place and verify restore before upgrading across prereleases. The public package registry at [pkg.hirsel.ai](https://pkg.hirsel.ai) is run by one operator with a witness quorum of 0 and can be wiped between prereleases.

## Current readiness

| Area | Status | Owning guide |
| --- | --- | --- |
| Self-hosted compiler, runtime, and CLI | Self-hosted in Hirsel with a single native build mode; Linux x86-64 and ARM64 (`v0.7.1-pre`), macOS Apple Silicon (`v0.4.2-pre` published; Darwin runtime and `direct-darwin` linker on `main`) | [Install](https://hirsel.ai/docs/install/) · [Primer](PRIMER.md) |
| Single-host Apps and Places (Store, Runner, SDKs) | `app.hirsel` (`compose()`) single-host App primitives; Linux qualified, macOS in qualification | [Place Store](place-store.md) · [Places](PLACES.md) |
| Testing, simulation, and formal verification | `@test`, `@sim`, `@rule`, `@prove`, `hirsel sim`, `hirsel prove`, Lean 4 CoreIR proofs, TLA+ models, and tape recording (`none`/`sealed`/`plaintext` for `Secret[T]`); new runtime surfaces lag on tape recording | [Testing and simulation](testing-and-simulation.md) · [Recording](recording.md) |
| GPU shaders | `SPIR-V`, `MSL`, and `WGSL` emission via `hirsel build --gpu` and `hirsel dev --gpu` | [GPU shaders](spec/gpu.md) |
| Multi-host topologies and Fleet | Userspace concern: Hirsel owns core language, compiler, runtime, and single-host App primitives; optional `fleet@1` control primitives support userspace multi-host topologies, sharding, and orchestration | [Fleet and scaling](fleet-and-scaling.md) |
| Public registry | Single operator, witness quorum 0 | [Packages](packages.md) |
| Native compute library for C and Swift | Experimental, no target qualified | [Native compute library](spec/sdk.md#native-compute-library) |
| Native Windows (`x86_64-pc-windows-msvc`), WSL2, and iOS embed | Native Windows PE32+ cross-compile and `windows-latest` smoke tests shipped; WSL2 and iOS embed preview / early | [Install](https://hirsel.ai/docs/install/) · [Embed](spec/embed.md) |

## Toward 1.0

- Freeze the Store disk format, Runner wire protocol, and CLI JSON envelope with tested upgrade paths.
- Complete macOS Apple Silicon qualification for Places alongside Linux x86-64 and ARM64.
- Add independent witnesses to the public package registry.
- Extend native compute libraries from stateless scalar exports to the full compute export contract and Swift bindings.
