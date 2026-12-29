# image-resize

Separable RGBA8 image resampling with `hirsel.ai/image_core` (`image.resize_plan`
and `image.resize_into`) against `fast_image_resize` 6.2.0 (`e1e579831465b98a2e0e0b3835556a3bd1c2f97a`),
both compiled for `x86-64-v3` (AVX2) and single-threaded (`rayon` disabled).

## Light spaces and rows

The workload separates **encoded-space 8-bit resampling** from **linear-light
16-bit resampling** so the two are never mixed:

- **10 `Encoded` rows (`encoded-*`)**: Hirsel `Light = Encoded` (8-bit RGBA8
  vertical-first strip + 4-row horizontal AVX2 convolution, `Q14` weights)
  against `fast_image_resize::PixelType::U8x4` (`CpuExtensions::Avx2`, asserted
  at runtime). `Encoded` matches browser and standard 8-bit image resamplers;
  operating directly on gamma-encoded values darkens fine high-contrast detail
  in photographs relative to linear light.
  - `encoded-uhd-720p-{lanczos3,catmullrom,bilinear,box}-new`: 3840x2160 to 1280x720, opaque, new plan each iteration
  - `encoded-hd-360p-lanczos3-{reused,new}`: 1920x1080 to 640x360, opaque, reused and new plan
  - `encoded-1024x768-256-lanczos3-reused`: 1024x768 to 256x256, opaque, reused plan
  - `encoded-1024x768-1500x1000-catmullrom-reused`: 1024x768 to 1500x1000 enlarging, opaque, reused plan
  - `encoded-513x389-256-bilinear-reused`: 513x389 to 256x256 odd-width tail, opaque, reused plan
  - `encoded-uhd-720p-lanczos3-alpha-reused`: 3840x2160 to 1280x720 with mixed alpha and transparent cutouts, reused plan
- **2 `Linear` rows (`linear-*`)**: Hirsel `Light = Linear` (16-bit linear light
  via sRGB LUTs) against `fast_image_resize` `create_srgb_mapper()` (`U8x4` to
  `U16x4`, `Resizer::resize` on `U16x4`, and back to `U8x4`), both opaque with
  reused plans and preallocated staging buffers. Note that `fast_image_resize`'s
  16-bit `U16x4` path is its slower path compared with its 8-bit `U8x4` path.
  - `linear-uhd-720p-lanczos3-reused`: 3840x2160 to 1280x720, opaque, reused plan
  - `linear-hd-360p-lanczos3-reused`: 1920x1080 to 640x360, opaque, reused plan

## Equal work on alpha and buffers

- **Destination buffers** (and for the peer's `Linear` rows, its `U16x4` staging
  images) are preallocated before the timed window on both sides.
- **Opaque rows**: `fast_image_resize` runs with `ResizeOptions::use_alpha(false)`
  (skipping premultiply/divide). `hirsel.ai/image_core` inspects alpha inside the
  timed window, for `Encoded` while it sums the rows, and skips premultiply/divide
  when every source pixel is opaque.
- **Alpha row (`encoded-uhd-720p-lanczos3-alpha-reused`)**: `fast_image_resize`
  runs with `ResizeOptions::use_alpha(true)` (`MulDiv` premultiply, convolve,
  and unpremultiply inside `Resizer::resize`), and `hirsel.ai/image_core`
  detects non-opaque pixels, premultiplies, convolves, and unpremultiplies
  inside `image.resize_into`. Both sides perform full premultiply, convolution,
  and unpremultiply inside the timed window.
- **Plan construction**: `reused` rows construct `ResizePlan` / `Resizer` once
  outside the timed window (with one warm pass); `new` rows construct a fresh
  `ResizePlan` / `Resizer` on every iteration inside the timed window.

## Corpus and oracle

Deterministic RGBA8 images are generated from SplitMix64 seed `0x5245535a`
covering photographic gradients, sharp UI/text edges, 1x1/2x2/3x3
checkerboards, high-entropy blocks, and (for alpha images) transparent green
decoy cutouts (`a = 0`, RGB `(0, 255, 0)`) alongside smooth and random
semi-transparent alpha. Setup verifies both drivers produce the committed
`corpus.sha256` input digests, checks malformed/boundary refusals, compares
both engines against an independent double-precision separable convolution
reference across all filters and light spaces (requiring `<= 1` channel delta
on opaque images and `<= 1` premultiplied channel delta with zero alpha bleed
on translucent images), and compares Hirsel against `fast_image_resize`
pixel-by-pixel on every timed row configuration.
