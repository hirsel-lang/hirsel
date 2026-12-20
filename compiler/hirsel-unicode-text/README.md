# hirsel.ai/unicode_text

The Unicode 18.0.0 extended grapheme segmentation and terminal cell-width
estimate from [`hirsel.ai/unicode`](../README.md), as a package with no
dependencies, not even `std`. `hirsel.ai/unicode` compiles these same files,
so there is one implementation and one table. Edit them here and regenerate
`grapheme_tables.hirsel` with `tools/generate.py`.

The width policy and API are documented under "Terminal cell width" in the
parent README. The laws live in the parent's `laws/` and run through
`hirsel.ai/unicode`.

The code is MIT licensed (`../LICENSE`). The generated table derives from the
Unicode Character Database 18.0.0 under the Unicode License v3
(`../NOTICES.md`). Carry both files with any copy of this directory.
