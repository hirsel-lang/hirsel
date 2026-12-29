# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).

| Fixture | Upstream | Pin | Notice |
| --- | --- | --- | --- |
| `packages/cbor/fixtures/rfc8949/appendix_a.json` | [`cbor/test-vectors`](https://github.com/cbor/test-vectors) | `aba89b653e484bc8573c22f3ff35641d79dfd8c1` | Machine-readable RFC CBOR examples collected by the CBOR project. The pinned upstream commit carries no separate license file; see `packages/cbor/fixtures/rfc8949/UPSTREAM-README.md`. |

The CBOR well-formedness laws restate rows of `decode_test.go` from
[fxamacker/cbor](https://github.com/fxamacker/cbor) at
`6cb148d7b87687034ea9381ef6af3d67effd299b`. Copyright (c) 2019-present Faye
Amacker, MIT license; see `packages/cbor/fixtures/LICENSE-fxamacker-cbor`.

The generated cbor2 differential rows in `packages/cbor/fixtures/cbor2_rows.hirsel`
are generated data, not copied cbor2 source. The oracle harness used cbor2 5.6.5
under `/tmp` as required by the build brief; cbor2 itself is not vendored.

| Fixture | Upstream | Pin | Notice |
| --- | --- | --- | --- |
| `packages/csv/fixtures/csvs/`, `packages/csv/fixtures/json/` and the generated `packages/csv/fixtures/spectrum_rows.hirsel` | [`maxogden/csv-spectrum`](https://github.com/maxogden/csv-spectrum) 2.0.0 | `d30e80f8b99d2eecb3778f1d7b9ed1cb425502ec` | BSD-2-Clause, see `packages/csv/fixtures/LICENSE-csv-spectrum`. |

`packages/json_value/fixtures/json_test_suite/test_parsing/` is copied from
[nst/JSONTestSuite](https://github.com/nst/JSONTestSuite) at
`1ef36fa01286573e846ac449e8683f8833c5b26a`. Copyright (c) 2016 Nicolas Seriot, MIT license;
see `packages/json_value/fixtures/json_test_suite/LICENSE`.

The `go_reader` and `go_writer` laws restate rows of Go's `encoding/csv` reader and
writer tests with this package's answers. The `python_reader` and `python_writer`
rows record CPython 3.12 `csv` output; CPython is not vendored. The `cpython_sniffer_cases` law adapts delimiter-detection
cases from CPython's
[`Lib/test/test_csv.py`](https://github.com/python/cpython/blob/667fcdc06b82bf6e776abe9ff3788a3216b389c4/Lib/test/test_csv.py)
at commit `667fcdc06b82bf6e776abe9ff3788a3216b389c4`
(SHA-256 `4c09a4946f0d16771c4afc5e05c548b6c58cfa52c9e177bf907edbce0bed4406`),
distributed under the Python Software Foundation License Version 2
(Copyright (c) 2001 Python Software Foundation; All Rights Reserved;
`https://docs.python.org/3/license.html`).

The code in `examples/csv.hirsel` includes portions copyright (c) 2026
Konstantin Makarchev, distributed under the [MIT license](LICENSE).

The TOML and YAML conformance fixtures carry their upstream licenses.
See the [TOML vectors](packages/toml/VECTORS.md) and [YAML vectors](packages/yaml/VECTORS.md).
The [embedded time zone data](packages/tz/README.md#updating-the-database)
comes from the public-domain IANA release.

The plist laws adapt binary, XML, keyed archive, circular array and invalid
offset fixtures from [rust-plist](https://github.com/ebarnard/rust-plist)
at `41e494e7a2e7a24eb42cc655e94eba034e1cc863`. Copyright (c) 2015 Edward
Barnard. See the [MIT license](packages/plist/LICENSE-vectors).

The dotenv laws adapt parsing and expansion test vectors from
[motdotla/dotenv](https://github.com/motdotla/dotenv) at
`4c5450405612e4368e0d46d44da01942cf22a707` (BSD-2-Clause, Copyright (c) 2015
Scott Motte) and [allan2/dotenvy](https://github.com/allan2/dotenvy) at
`cf125ddeb263c234ad83a46e5d4115b53888f24f` (MIT, Copyright (c) 2014 Santiago
Lapresta and contributors). See [packages/dotenv/LICENSE-vectors](packages/dotenv/LICENSE-vectors).

The raw block laws in `packages/snappy/laws/blocks.hirsel` adapt decoder cases from
[golang/snappy](https://github.com/golang/snappy/blob/43d5d4cd4e0e3390b0b645d5c3ef1187642403d8/snappy_test.go).
Copyright (c) 2011 The Snappy-Go Authors. All rights reserved.
See [the BSD license](packages/snappy/LICENSE-snappy-go).

The RFC 7932 static dictionary (`packages/brotli/dict.hirsel`), transform tables,
and context lookup tables in `packages/brotli/tables.hirsel`, and the two-pass
coder and match scoring in `packages/brotli/enc_fragment.hirsel` and
`packages/brotli/enc_match.hirsel`, are derived from
[google/brotli](https://github.com/google/brotli) at
`db24a98aed38a16de78cc05ca15cdd8dc2a0d92d` (v1.2.1).
Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors, distributed under the
MIT license (`https://opensource.org/licenses/MIT`).

## Vendored search dependencies

The vendored `hirsel.ai/regex` and `hirsel.ai/unicode` packages include
Unicode Character Database 18.0.0 tables and use the following licenses.

## Unicode License v3

UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

## MIT (Rust regex)

Copyright (c) 2014 The Rust Project Developers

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
