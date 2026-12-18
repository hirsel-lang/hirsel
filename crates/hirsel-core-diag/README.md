# Current-spec diagnostics

`rules()` returns the ID-sorted static catalogue. `rule(id)` returns an exact match
or `None`. Each serializable `Rule` has `id`, `title`, `spec_file`, `anchor` and
`statement`. The statement is the first prose paragraph of the rule, with Markdown
retained and source line wrapping removed. It is an excerpt, not separately authored
repair advice. `spec_file#anchor` identifies the complete rule.

The checked Hirsel generator (`compiler/hirsel-core-diag/generator.hirsel`) reads
`docs/spec/*.md` and `core/front/cases/**/*.hirsel` and emits the framed UTF-8
catalogue (`core-diag-catalogue.dat`, tagged with the SHA-256 of its inputs).
`tools/self-hosting/diag_catalogue.py` builds and caches the generator and
catalogue through the shared Hirsel native build cache and stages the verified
bytes into ignored checkout state for `toolchains//:core-diag-catalogue`. No
catalogue copy is tracked. This crate validates the embedded payload on load and
its tests walk production Rust modules (including macro literals, excluding test
modules) in syntax, resolve and front to ensure each literal rule ID exists.
Unknown or formatted rule IDs are not explanations.

The design adapts rustc's embedded Markdown explanations: immutable compiled data,
but IDs/titles/anchors also derive from the spec rather than a hand-maintained registry.
Goose's structured diagnostic/related-location design remains separate from rendering;
Hirsel adds the rule's declared/required pair and scalar columns to its byte sites.
No old guidance or related-rule table is read.
