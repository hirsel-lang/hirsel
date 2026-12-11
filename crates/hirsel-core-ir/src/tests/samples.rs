pub(super) const SAMPLES: &[(&str, &str)] = &[
    ("arith", include_str!("../../samples/arith.core")),
    (
        "compare-convert",
        include_str!("../../samples/compare-convert.core"),
    ),
    ("control", include_str!("../../samples/control.core")),
    ("slots", include_str!("../../samples/slots.core")),
    ("calls", include_str!("../../samples/calls.core")),
    ("failure", include_str!("../../samples/failure.core")),
    ("cleanup", include_str!("../../samples/cleanup.core")),
    ("admission", include_str!("../../samples/admission.core")),
    ("box-chain", include_str!("../../samples/box-chain.core")),
    (
        "closure-chain",
        include_str!("../../samples/closure-chain.core"),
    ),
    (
        "finalizer-chain",
        include_str!("../../samples/finalizer-chain.core"),
    ),
    ("seq-chain", include_str!("../../samples/seq-chain.core")),
    (
        "seq-box-chain",
        include_str!("../../samples/seq-box-chain.core"),
    ),
    (
        "resource-chain",
        include_str!("../../samples/resource-chain.core"),
    ),
    (
        "receiver-chain",
        include_str!("../../samples/receiver-chain.core"),
    ),
    ("counted", include_str!("../../samples/counted.core")),
    (
        "counted-frames",
        include_str!("../../samples/counted-frames.core"),
    ),
    ("custody", include_str!("../../samples/custody.core")),
    ("variants", include_str!("../../samples/variants.core")),
    ("sequences", include_str!("../../samples/sequences.core")),
    ("strings", include_str!("../../samples/strings.core")),
    ("providers", include_str!("../../samples/providers.core")),
    (
        "clone-locator",
        include_str!("../../samples/clone-locator.core"),
    ),
    (
        "region-text",
        include_str!("../../samples/region-text.core"),
    ),
    (
        "writer-last",
        include_str!("../../samples/writer-last.core"),
    ),
    (
        "writer-index",
        include_str!("../../samples/writer-index.core"),
    ),
    (
        "stable-keys",
        include_str!("../../samples/stable-keys.core"),
    ),
    (
        "scalar-rows",
        include_str!("../../samples/scalar-rows.core"),
    ),
    ("finalizer", include_str!("../../samples/finalizer.core")),
    ("isolate", include_str!("../../samples/isolate.core")),
    ("log", include_str!("../../samples/log.core")),
    ("steps", include_str!("../../samples/steps.core")),
    ("int-widths", include_str!("../../samples/int-widths.core")),
    (
        "packet-pointers",
        include_str!("../../samples/packet-pointers.core"),
    ),
    ("zeroed", include_str!("../../samples/zeroed.core")),
];
