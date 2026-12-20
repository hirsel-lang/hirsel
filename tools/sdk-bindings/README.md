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
The Rust corpus compares each published source against the customer bytes,
checks relative dependencies and runs the plain and Tap consumers. The Node
corpus replays the generated JavaScript client against Runner.

The `scalar_compute_loader_fits_release_ceiling` law in `tools/sdk-compute`
checks that the combined scalar index and codec stay below 32,768 bytes.
