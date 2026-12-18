# Numeric kernel family

The three layouts run the same checked u64 stencil, deterministic indexed gather
and checked reduction. Fixed uses 64 inline elements. AoS stores value/index pairs;
SoA stores those fields in separate lists. All use the same scratch stencil.
`generate.py` writes the fixed seed42 test and run configurations and independent
integer checksum oracles. `malformed.json` has n1 and must exit nonzero.

Use the shared correctness entry with module `layout/numeric/pack` and the exact
`Layout::Numeric::{Fixed,AoS,SoA}` name. `--helper-laws` checks the zero-budget
Capacity, a growth refusal after two admitted values, the retained prefix, checked
overflow, and agreement between layouts. These controls run on both native engines.

The safe crate-free matched twin and its support module are frozen at
https://github.com/hirsel-lang/hirsel.git. From a full clone, extract both
offline and pass `--rust-control "$control"` to `measure.py` even on resume.
The driver checks both SHA-256 pins, builds from those bytes, and requires
the same pins on reused rows.

```sh
rev=1163d25ed7fd1151459fc48aa21dac0392a6eb7f
control=$(mktemp -d)
mkdir -p "$control/layout/numeric" "$control/rust-matched"
for file in layout/numeric/numeric.rs rust-matched/support.rs; do
    git show "$rev:core/langarena/$file" > "$control/$file"
done
```

Compile `numeric.rs` with the fixed flags
in core/MEASURE.md and edition2024. Its default variant checks arithmetic; a separate
`--cfg wrapping` variant wraps the stencil/reduction additions. Report those two
Rust variants separately. Matching finite outputs do not make their overflow
policies interchangeable. No store-energy or interpreter-step mode exists in the
new language. Those retired modes are outside this family.

Logical storage at n elements is 24n bytes for AoS and SoA, in three independently
rounded allocations for SoA and two for AoS. All buffers stay live through gather
and reduction and are released at kernel return. The inline64 variant allocates
nothing. Runtime charged/retained/slack instrumentation is pending; logical source
sizes are not measurements of physical RSS or runtime allocation peaks.

Prior art: Goose docs/design/soa.md gives the AoS/SoA comparison; Rust slices and
fixed arrays give the safe indexed loops. Adapted to checked Hirsel arithmetic,
portable capacity admission and an explicit failure-prefix law. No ISA-specific
optimization, alias assumption or floating contraction is used.
