# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).
The native archives, reference tests and ported code use the following upstream code.

| Package | Upstream | License and notices |
| --- | --- | --- |
| `av1_decode` | VideoLAN dav1d 1.5.5 | [License and notices](av1_decode/LICENSE.md) |
| `av1_encode` | AOMedia SVT-AV1 4.3.0 | [License and notices](av1_encode/LICENSE.md) |
| `video_yuv` | libyuv at `525a3a3c726caf41c1e407c040b698cbb45e188c` | [License](video_yuv/LICENSE), [patents](video_yuv/PATENTS), [authors](video_yuv/AUTHORS) |
| `h264` | Cisco OpenH264 2.7.0 | [License](h264/LICENSE) |
| `image_core` JPEG test oracle | libjpeg-turbo 3.2.1 | [License](image_core/jpeg_vectors/LICENSE.libjpeg-turbo.md), [Independent JPEG Group notice](image_core/jpeg_vectors/README.ijg) |
| `image_heif` helper build | struktur AG libheif 1.23.7 and libde265 1.1.3 | [Shared library sources and licensing](image_heif/helper/README.md) |
| `image_webp` | Google libwebp 1.6.0 | [License](image_webp/COPYING.libwebp), [patents](image_webp/PATENTS.libwebp) |
| `qr`, ported to Hirsel | Project Nayuki QR Code generator at `9a217d4` | [License](qr/LICENSE.qrcodegen), and below |

The `image_core` JPEG oracle reads libjpeg-turbo's `testimages/testorig.jpg`
and `testimages/testorig.ppm` (Independent JPEG Group, see [the notice](image_core/jpeg_vectors/README.ijg)).

The `image_core` conformance laws embed test vectors from PngSuite 2017jul19 (Willem van
Schaik, freeware; 162 valid and 14 corrupt files), the QOI official test images (`edgecase.qoi`,
`qoi_logo.qoi`, `testcard.qoi`, `testcard_rgba.qoi`; Dominic Szablewski, MIT), Go `image/gif`
conformance cases (The Go Authors, BSD-3-Clause), the image-rs/image-gif `tests` samples at
`a5f89ddc` (MIT OR Apache-2.0), and `bbb_4k.avif` and `bbb_alpha_inverted.avif` from
AOMediaCodec/av1-avif `testFiles/Microsoft` at `bf4c18d1` (Big Buck Bunny, Blender Foundation
2008 and Janus Bager Kristensen 2013, CC BY 3.0) and `fruits_2layer_thumbsize.avif` from its
`testFiles/Xiph` ("Fruits oranges, jardin japonais 2" by Léna, Wikimedia Commons, CC BY 3.0).

The codec vector scripts download these corpora at a pinned revision. This repository does not
hold them:

| Tests | Corpus | License |
| --- | --- | --- |
| `av1_encode/vectors` | VideoLAN dav1d-test-data at `61afa1ceb6029be1a8ea3f6b9c9a9672700f13bb`, with its Argon and oss-fuzz inputs | None stated in the repository |
| `h264/vectors` | `res/` streams and `test/api/decoder_test.cpp` hashes in the OpenH264 2.7.0 tarball | [BSD-2-Clause](h264/LICENSE) |
| `image_webp/vectors` | libwebp-test-data at `06ddd96e276c2c638a72d39d3c0f340afd61978c` | None stated in the repository |

Each member's `build.sh` records the upstream source pin and rebuild commands.

## QR Code generator library

`qr` is a port of this library, and its laws hold digests of the library's output.

```text
QR Code generator library (C++)

Copyright (c) Project Nayuki. (MIT License)
https://www.nayuki.io/page/qr-code-generator-library

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:
- The above copyright notice and this permission notice shall be included in
  all copies or substantial portions of the Software.
- The Software is provided "as is", without warranty of any kind, express or
  implied, including but not limited to the warranties of merchantability,
  fitness for a particular purpose and noninfringement. In no event shall the
  authors or copyright holders be liable for any claim, damages or other
  liability, whether in an action of contract, tort or otherwise, arising from,
  out of or in connection with the Software or the use or other dealings in the
  Software.
```
