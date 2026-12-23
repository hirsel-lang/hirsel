# Core contract laws

`hirsel.hdata` describes the package `local/coretests`. Every `@test` in its sources is a law
of a public `core` operation. It is a sibling of the
[std law packages](../../std/tests/README.md), which documents how to run all three.

These laws need no fixture. One law runs alone from the checkout root:

    hirsel test core/core/tests --all --rerun --exact local/coretests@1/map_laws/equal_row_views_agree

The full run needs the grants listed there. List each new law file in the manifest.
The [law board](../../tools/law_board/README.md) checks that the compiler discovers
and runs every `@test`.
