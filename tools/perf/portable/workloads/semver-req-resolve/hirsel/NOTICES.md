# References

`hirsel.ai/semver` uses the repository MIT license. Its grammar, precedence
semantics, comparator evaluation rules, and test laws were informed by the
Semantic Versioning 2.0.0 specification and the following reference
implementations and test suites:

* [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html)
  defines the strict `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]` syntax and §11
  precedence ordering. The [test strings](https://regex101.com/r/vkijKf/1/)
  linked from its FAQ are the vectors of `faq_test_strings`.
* [dtolnay/semver](https://github.com/dtolnay/semver/tree/9e60e4c214ce1d6df47e0db031eb5bf9453789d4)
  informed strict SemVer 2.0.0 parsing, Cargo `Op`/`Comparator`/`VersionReq`
  evaluation semantics, wildcard normalization, build-metadata ordering, and
  positive/negative test vectors (`tests/test_version.rs`,
  `tests/test_version_req.rs`, `tests/test_identifier.rs`).
* [npm/node-semver](https://github.com/npm/node-semver/tree/10745038c12c6f98e0079b3f28365f28bf74f8e2)
  informed `||` OR union requirement sets, pre-release increment semantics,
  `max_satisfying`, `sort`, and comparison/range fixtures
  (`test/fixtures/valid-versions.js`, `test/fixtures/invalid-versions.js`,
  `test/fixtures/comparisons.js`, `test/fixtures/range-include.js`,
  `test/fixtures/range-exclude.js`, `test/ranges/max-satisfying.js`,
  `test/functions/sort.js`, `test/fixtures/increments.js`,
  `test/ranges/min-satisfying.js`).

## dtolnay/semver (MIT License)

```text
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## npm/node-semver (ISC License)

```text
The ISC License

Copyright (c) Isaac Z. Schlueter and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
