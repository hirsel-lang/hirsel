# Contributing to Hirsel

Hirsel accepts contributions as GitHub Issues only. It does not accept pull requests, and the repository has them turned off. Please don't send patches by other routes either.

Issues are welcome for:

- bug reports with a reproduction
- design and feature feedback
- documentation problems
- questions about the language, CLI, wire or Store behavior

Before 1.0, releases can change the language, CLI, wire and Store formats. For a bug report, include the exact CLI version, host platform and the smallest reproduction you can share. Raise a language or protocol idea as an issue. Maintainers decide whether to implement it. See [Building and running](docs/building.md). To report a vulnerability privately, see [Reporting a vulnerability](SECURITY.md).

## Maintainer conventions

Use the [CLI message style](docs/STYLE.md) when writing help or diagnostics.

Prefer clear names and structure. Add a comment only when it explains a constraint, safety invariant or surprising choice the code cannot show. Omit narration, banners, dead code and change history. Keep internal task labels and research references out of source and commits. Preserve legal notices, machine directives, test expectations and public API contracts.
