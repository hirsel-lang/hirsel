# Pre-1.0 status

Hirsel is pre-1.0, so disk layouts, wire protocols, and CLI schemas can break cleanly across prereleases with no compatibility shims; Store checks its format word before locking or writing, failing closed on any mismatch instead of corrupting data. Back up every Place and verify restore before upgrading across prereleases. The public package registry at [pkg.hirsel.ai](https://pkg.hirsel.ai) is run by one operator with a witness quorum of 0 and can be wiped between prereleases.

## Current readiness

| Area | Status | Owning guide |
| --- | --- | --- |
| Language, compiler, and CLI | Linux x86-64 and ARM64; macOS on `v0.4.2-pre` | [Install](https://hirsel.ai/docs/install/) · [Primer](PRIMER.md) |
| Places: Store, Runner, and SDKs | Linux qualified; macOS in qualification | [Place Store](https://hirsel.ai/docs/place-store/) · [Places](PLACES.md) |
| Testing, simulation, and formal verification | Working; new runtime surfaces lag on tape recording | [Testing and simulation](https://hirsel.ai/docs/testing-and-simulation/) · [Verification](https://hirsel.ai/docs/verification/) |
| Fleet | Self-hosted on one or more hosts | [Fleet and scaling](https://hirsel.ai/docs/fleet-and-scaling/) |
| Public registry | Single operator, witness quorum 0 | [Packages](https://hirsel.ai/docs/packages/) |
| Native compute library for C and Swift | Experimental, no target qualified | [Native compute library](spec/sdk.md#native-compute-library) |
| Windows WSL2 and iOS embed | Preview / early; native Windows not planned | [Install](https://hirsel.ai/docs/install/) · [Embed](spec/embed.md) |

## Toward 1.0

- Freeze the Store disk format, Runner wire protocol, and CLI JSON envelope with tested upgrade paths.
- Complete macOS Apple Silicon qualification for Places alongside Linux x86-64 and ARM64.
- Qualify multi-host Fleet placement for 1.0 and add independent witnesses to the public package registry.
- Extend the Wasm32 compute modules that the compiler now emits itself from stateless scalar exports to the full compute export contract.
