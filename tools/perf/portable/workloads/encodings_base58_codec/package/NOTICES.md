# Notices

The codecs are original Hirsel implementations. The following publications
supply format definitions, example strings and conformance data.

## Internet standards

[Simon Josefsson, RFC 4648](https://www.rfc-editor.org/rfc/rfc4648),
sections 3.5, 6, 7 and 10. The Base32 laws use both sets of examples and
separate mutations of the unused bits.

Copyright (C) The Internet Society (2006).

This document is subject to the rights, licenses and restrictions
contained in BCP 78, and except as set forth therein, the authors
retain all their rights.

This document and the information contained herein are provided on an
"AS IS" basis and THE CONTRIBUTOR, THE ORGANIZATION HE/SHE REPRESENTS
OR IS SPONSORED BY (IF ANY), THE INTERNET SOCIETY AND THE INTERNET
ENGINEERING TASK FORCE DISCLAIM ALL WARRANTIES, EXPRESS OR IMPLIED,
INCLUDING BUT NOT LIMITED TO ANY WARRANTY THAT THE USE OF THE
INFORMATION HEREIN WILL NOT INFRINGE ANY RIGHTS OR ANY IMPLIED
WARRANTIES OF MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE.

[Adam M. Costello, RFC 3492](https://www.rfc-editor.org/rfc/rfc3492),
sections 5 through 7. The laws transcribe the scalar sequences for examples
A through S in section 7.1. The Greek and supplementary-plane cases are
additional examples.

Copyright (C) The Internet Society (2003).  All Rights Reserved.

This document and translations of it may be copied and furnished to
others, and derivative works that comment on or otherwise explain it
or assist in its implementation may be prepared, copied, published
and distributed, in whole or in part, without restriction of any
kind, provided that the above copyright notice and this paragraph are
included on all such copies and derivative works.  However, this
document itself may not be modified in any way, such as by removing
the copyright notice or references to the Internet Society or other
Internet organizations, except as needed for the purpose of
developing Internet standards in which case the procedures for
copyrights defined in the Internet Standards process must be
followed, or as required to translate it into languages other than
English.

The limited permissions granted above are perpetual and will not be
revoked by the Internet Society or its successors or assigns.

This document and the information contained herein is provided on an
"AS IS" basis and THE INTERNET SOCIETY AND THE INTERNET ENGINEERING
TASK FORCE DISCLAIMS ALL WARRANTIES, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO ANY WARRANTY THAT THE USE OF THE INFORMATION
HEREIN WILL NOT INFRINGE ANY RIGHTS OR ANY IMPLIED WARRANTIES OF
MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE.

## Other alphabets

- [Douglas Crockford, Base 32](https://www.crockford.com/base32.html)
  defines the Crockford alphabet, aliases and grouping.
- [ZeroMQ RFC 32](https://rfc.zeromq.org/spec/32/) defines the Z85
  alphabet and the eight-byte HelloWorld test case. The specification
  is copyright (c) 2013 iMatix Corporation, GPL-3.0-or-later.
- Adobe Systems, PostScript Language Reference, third edition, section 3.13.3,
  describes the ASCII85 filters. The laws use independently computed tuples.

## QR Code

The `qr` and `qr_decode` modules follow ISO/IEC 18004. The laws use the worked
examples of its annexes and matrices produced by running
[Zint](https://www.zint.org.uk/) 2.16.0 through zxing-cpp 3.1.1. No code comes from
either program. QR Code is a registered trademark of DENSO WAVE INCORPORATED.

## Bitcoin Improvement Proposals

The general and witness address examples come from
[BIP 173](https://github.com/bitcoin/bips/blob/0920e60638546bbb982dd5f2b7ad21a9f4617ea6/bip-0173.mediawiki)
by Pieter Wuille and Greg Maxwell (2017) and
[BIP 350](https://github.com/bitcoin/bips/blob/0920e60638546bbb982dd5f2b7ad21a9f4617ea6/bip-0350.mediawiki)
by Pieter Wuille (2020). Both specifications use the BSD 2-Clause license.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## Bitcoin Core

Base58 and Base58Check fixtures adapt [Bitcoin Core's test data](https://github.com/bitcoin/bitcoin/tree/33ef812fcaa650c3baa28ac8717ed7a5ec3923d1/src/test/data)
(base58_encode_decode.json, key_io_valid.json and key_io_invalid.json) and
[base58_tests.cpp](https://github.com/bitcoin/bitcoin/blob/33ef812fcaa650c3baa28ac8717ed7a5ec3923d1/src/test/base58_tests.cpp).
The address cases use the version byte and the address hash extracted from
the expected script.

The MIT License (MIT)

Copyright (c) 2009-2026 The Bitcoin Core developers
Copyright (c) 2009-2026 Bitcoin Developers

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.

## Unicode Character Database and Encoding Standard

The `text` module follows the Unicode Standard (UTF-8 Table 3-7, Section 3.9
maximal subpart error reporting, UTF-16/UTF-32 scalar validation) and the
Unicode Consortium's published Windows-1252 mapping table
[`CP1252.TXT`](https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/WINDOWS/CP1252.TXT)
(SHA-256 `f607ae328b4dff5e9bfef725f5fff0ae23f38797f8a5b95998a0d2735c0e8fad`)
together with the WHATWG Encoding Standard
[`index-windows-1252.txt`](https://encoding.spec.whatwg.org/index-windows-1252.txt)
for reference verification. Unicode data files are used under the Unicode
License v3 (`https://www.unicode.org/license.txt`).

## CPython

Incremental decoding, BOM handling, surrogate, truncation, and UTF-8
immediate-error laws in `text_laws.hirsel` adapt test cases from CPython's
[`Lib/test/test_codecs.py`](https://github.com/python/cpython/blob/667fcdc06b82bf6e776abe9ff3788a3216b389c4/Lib/test/test_codecs.py)
at commit `667fcdc06b82bf6e776abe9ff3788a3216b389c4`
(SHA-256 `ebb7bd292e39bc663bad73a0434aaaeb34748a7b2493bee0fe8badcc9bdaa28a`),
distributed under the Python Software Foundation License Version 2.

Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
Licensed under the PSF License Agreement for Python (`https://docs.python.org/3/license.html`).
