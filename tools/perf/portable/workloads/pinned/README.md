# Pinned libraries

Run `bash hirsel-perf/run --rows pinned` from an unpacked bundle. The eight
compression rows exercise two frozen implementations and the bundle's standard
library on the same input. Compare a frozen implementation across compilers, or
compare all three implementations within one bundle. The remaining rows cover
vector search, HTTP/2, QUIC, protobuf and JPEG.

## Updating library pins

The package archive belongs to this workload's [lock](hirsel.lock). The runner
imports it into a separate store and builds each program with `--frozen`.
When a dependency changes, regenerate the archive from the updated lock and the
repository's verified packages. Run from the repository root with `HIRSEL` set
to the compiler.

```sh
(
  set -eu
  p=tools/perf/portable/workloads/pinned
  tmp=$(mktemp -d ./.pinned.XXXXXXXX)
  "$HIRSEL" vendor "$p" --package-store core/vendor --archive "$tmp/libraries.hpkgs"
  zstd -q -19 --single-thread -c "$tmp/libraries.hpkgs" > "$tmp/libraries.hpkgs.zst"
  mv "$tmp/libraries.hpkgs.zst" "$p/fixtures/"
  rm "$tmp/libraries.hpkgs"
  rmdir "$tmp"
)
```

## JPEG answers

The two pixel digests in [workload.json](workload.json) come from independent
decodes with libjpeg-turbo 2.1.5 through Pillow 10.2.0. Open each original JPEG
in `fixtures/`, convert it to RGBA and take the SHA-256 of the resulting bytes
in row order. Both rasters are 640 by 480 pixels with four bytes per pixel.
The benchmark decodes each input four times and checks the final raster.
