# Notices

Archive is under the repository's MIT license. See `README.md` for the tools
used to generate local fixtures.

`docs/prior-art.md` records adaptation of Go standard library archive reader
behavior. `suite/go` vendors Go's `src/archive/tar/testdata` and
`src/archive/zip/testdata` at golang/go
`ebe2feefc400f813aefdc8a036e66d2619da6649`, with Go's license in
`suite/go/LICENSE`. `go_suite.hirsel` ports expectations from Go's tests, and
`go_vectors.hirsel` holds in-test vectors from Go's `reader_test.go`. The PAX tables in
`go_conformance.hirsel` come from `reader_test.go` and `strconv_test.go`.
Go is BSD-3-Clause licensed:

```text
Copyright 2009 The Go Authors.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google LLC nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Unix archives and path handling

The GNU and BSD layout cases follow the behavior documented in
[Matthew D. Steele's rust-ar](https://github.com/mdsteele/rust-ar/tree/755fc74)
(MIT). The extraction tests draw on the
[Snyk Zip Slip disclosure](https://github.com/snyk/zip-slip-vulnerability/tree/b7d57e4)
and [tar-rs unpack tests](https://github.com/alexcrichton/tar-rs/tree/345f692)
(MIT or Apache-2.0). The test archives were generated independently with
GNU ar, LLVM ar and dpkg-deb.

## XZ

The container follows [The .xz File Format 1.2.1](https://github.com/tukaani-project/xz/blob/59fe283/doc/xz-file-format.txt).
The Hirsel LZMA2 decoder adapts the range coder, match model and chunk
state transitions in [XZ Embedded](https://github.com/tukaani-project/xz-embedded/tree/52f2742/linux/lib/xz)
by Lasse Collin and Igor Pavlov (0BSD). The named fixtures in
`xz_vectors.hirsel` are from [XZ Utils tests/files](https://github.com/tukaani-project/xz/tree/59fe283/tests/files)
(0BSD). The remaining XZ fixtures were generated locally with XZ Utils
or dpkg-deb. No external decoder or tool is needed to run the laws.
