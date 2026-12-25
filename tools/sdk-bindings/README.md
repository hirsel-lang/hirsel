# Place SDK cutover

The standalone SDK decodes a bounded Place Describe reply in `sdk_describe`
and uses Runner's manifest renderer.
The typed generators consume that manifest. A package is staged beside
its destination and published by directory rename. Repeating an identical
publication reuses the destination. A modified or unmanaged tree is refused.

The Rust kernel and its optional Tap module live in `customer.hirsel`.
Generated Place packages share a content-addressed sibling directory.
Generation needs neither Cargo nor a checkout of the client crate.
The Swift kernel uses the same layout. Its wire declarations come from
the step schema embedded with the browser and Node assets in `web.hirsel`.

## Consumer checks

Follow the [standalone SDK and distribution checks](../sdk-dist/README.md).
Run `hirsel test --all tools/sdk-bindings --grant Tasks` for the Rust and Swift
publication laws. In the generated `hirsel-client-<hash>` directory, `cargo test`
or `swift test` exercises credit returns on standalone and piggybacked grants.
The Rust tests also cover peer Close frames during failed writes and flushes.
The Node corpus replays the generated JavaScript client against Runner.

`hirsel sdk ts` for a Compute module refuses to write a scalar loader, the
index and codec together, of 32,768 bytes or more.
