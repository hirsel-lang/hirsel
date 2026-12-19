# Compiler bootstrap

`tools/compiler-bootstrap` runs `hirsel self-host bootstrap-driver` on the
self-hosting seed that `find_hirsel_seed` selects, `HIRSEL_BIN` first.

```sh
tools/compiler-bootstrap [--fresh] [--cache target/hirsel-cache] [--key-file <path>] \
    [--compiler compiler] [--out <path>]
```

C1 is built in process from the `--compiler` sources with the registered target
shell. C2 is built by C1, and C3 by C2, each in a sealed sandbox. C2 and C3 must
be byte-identical. The fixed point is stored in the build cache under the
compiler sources, the seed and the shell. `--out` writes the driver image.

The receipt on stdout is one JSON object. Its `fixpoint` says what this run
established:

| `fixpoint` | Meaning | Other fields |
| --- | --- | --- |
| `reused` | The cache held the image. No comparison ran. | `digest`, `bytes`, `pack`, `elapsed_ms` |
| `compared` | C1 -> C2 -> C3 ran now and C2 == C3. | `c2_eq_c3: true`, `cache`, `digest`, `c1_digest`, `c2_digest`, `c3_digest`, `bytes`, `pack`, `c1_ms`, `c2_ms`, `c3_ms`, `elapsed_ms` |

Only `compared` is fresh fixed-point evidence. A `reused` receipt has no
`c2_eq_c3` field. A run without `--fresh` reuses on a hit to stay fast.
`--fresh` always compares. If the cache already held the key, the cached image
must equal the fresh C3: `cache` is then `confirmed`, otherwise `stored`. A
mismatch fails the run.

`hirsel self-host stage` also accepts `--fresh`. Its receipt, like those of
`stage-toolchain` and `stage-config-export`, reports `driver_fixpoint` as
`reused` or `compared`.
