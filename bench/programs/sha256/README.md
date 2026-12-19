# SHA-256 law-table oracle

`verify.py` checks the 1,608-word table in `core/std/tests/sha256.hirsel` against
the frozen RustCrypto partner.

Supply the external x86-64 Linux kit from
[hirsel-lang/hirsel](https://github.com/hirsel-lang/hirsel/tree/30cce62bb0e4b1e33f38babe9e163beb743b645b).
Keep the five original files in [the pin list](verify.py) at their repository-relative
paths and the independently built `rust-sha256` executable at the kit root.
The check verifies every SHA-256, runs the partner's 201 vectors and all
20,301 two-part streaming splits, and compares all 1,608 words with the
committed Hirsel table before installing the verified executable.

```sh
python3 bench/programs/sha256/verify.py --rust-control "$kit" --out "$out"
```

To reconstruct the kit from a prepared offline archive of that revision, use
its original `core/tools/sha256_reference.py` function `closure` on its generated
`third-party/BUCK`. Supply the corresponding 14 release static rlibs in one
directory `$libs`, with no other rlibs. The first is RustCrypto sha2 0.11.1
(`sha2-0.11-features-8f8910f49b13`). From the archive root use the original
Rust 1.99.0 flags and a relative source path for reproducible panic locations.

```sh
tools/buck2/toolchains/rust-files/bin/rustc --edition=2024 -Copt-level=3 -Clink-arg=-no-pie \
  core/tools/sha256_oracle.rs --extern "sha2=$libs/libsha2-7a1b7f7f.rlib" \
  -L "dependency=$libs" -o "$kit/rust-sha256"
```

The static Rust rlibs require the non-PIE link.

Run the SHA-256 laws with the existing contract walker, `--filter sha256
--backend all`, and the compiler, runtime, evaluator and pinned Clang paths.
These laws enter the evaluator law suite and both native sweep suites through
ordinary test discovery.
