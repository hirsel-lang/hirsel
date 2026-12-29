# OpenSSH keys and detached signatures

Run `bash hirsel-perf/run --rows ssh-openssh-sig-verify` from a portable bundle.
Six rows time public key text and blobs with their SHA-256 fingerprints,
SSHSIG armor and wire parsing, and complete signature verification. The peer
is the Rust crate [ssh-key 0.7.1](https://github.com/RustCrypto/SSH/tree/34e2b5557e5765a028669b74a6c9701edbdf4241/ssh-key).

| Row | One unit | Hirsel | ssh-key |
|---|---|---|---|
| `key-line` | `authorized_keys` line | `ssh.parse_line`, `ssh.fingerprint` | `PublicKey::from_openssh`, `fingerprint` |
| `key-blob` | 51-byte blob | `ssh.parse_blob`, `ssh.fingerprint` | `PublicKey::from_bytes`, `fingerprint` |
| `sig-parse` | armored signature | `ssh.sig.parse` | `SshSig::from_pem` |
| `verify-short` | signature over 64 to 255 bytes | `ssh.sig.verify` | `PublicKey::verify` |
| `verify-long-sha256`, `verify-long-sha512` | message byte, 65,536 to a signature | `ssh.sig.verify` | `PublicKey::verify` |

The verify rows start from parsed signatures. `PublicKey::verify` takes the
expected key, while `ssh.sig.verify` returns the key it used, so our driver
compares that key inside the window. Loading, hashing the answer and process
startup are outside every window.

## Sources

[The package](package/ssh.hpkg) is `hirsel.ai/ssh` 1.0.5 from
[hirsel-lang/ssh at cc0f7b7a625](https://github.com/hirsel-lang/ssh/tree/cc0f7b7a6250278112920d9207fa034adf303c8c).
Its [licence](package/LICENSE) and that of the
[vectors it uses](package/LICENSE-RUSTCRYPTO-SSH) are beside it.

[Cargo.lock](peer/Cargo.lock) names 59 crates. Two of them, fiat-crypto and
libc, serve other targets and are never read here. [peer/crates](peer/crates)
is a Cargo registry with 50 of the other 57 as unmodified archives, each with
its licence.
The remaining seven ship private test keys in their archives. A private key is
never committed here, so [fetched.sha256](peer/fetched.sha256) lists their
hashes and the [Makefile](Makefile) downloads them from
`https://static.crates.io/crates/NAME/NAME-VERSION.crate`. The first build
therefore needs the network. Later builds use the checked copies in
`~/.cache/hirsel-bench-peers/ssh-openssh-sig-verify`, and Cargo always runs
with `--offline --locked`.

ssh-key uses ed25519-dalek 3.0.0 without precomputed base point tables, which
is what its features select. The Makefile builds curve25519-dalek 5.1.1 twice:
`peer-simd` sets `curve25519_dalek_backend="simd"` (AVX2) and `peer-serial`
sets `"serial"` (64-bit integer arithmetic). Verification has an engine for each. Hirsel's
Ed25519 is 64-bit integer arithmetic, so `ssh-key-serial` compares like with
like and `ssh-key-avx2` shows the distance to the faster method. Both sides
select SHA-NI for SHA-256 and AVX2 for SHA-512 at run time.

From the Hirsel checkout, on an x86-64-v3 Linux host with SHA-NI, with
`HIRSEL` set to the compiler and `out` to an empty directory:

```bash
w=$PWD/tools/perf/portable/workloads/ssh-openssh-sig-verify
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
make -C "$out" -f "$w/Makefile" CPU=8 measure
```

## Corpus and equality

SplitMix64 from `0x53534853` seeds the peer's generator. All private keys are
derived from it at run time and stay in memory. It writes 8,192 key lines and
blobs, 4,096 armored signatures under six namespaces, and 256 damaged inputs.
Half of the signatures use SHA-256 and half SHA-512. Of the messages, 2,048
have 64 to 255 bytes, 1,024 have 65,536, and 1,024 have 256 to 65,535 and are
checked but not timed. [corpus.sha256](corpus.sha256) pins the five files.

`make check` has both peer builds and Hirsel write every key blob and
fingerprint, every parsed signature with its signed envelope and verdict, and
the verdict and reason for each damaged input. It compares them byte for byte
and against [answers.sha256](answers.sha256). OpenSSH 9.6p1 separately printed
the same 8,192 fingerprints, accepted all 4,096 signatures, and accepted none
of the 248 damaged inputs that it can read. The other eight are bare key blobs.

There are 32 damaged inputs of each kind: header, footer, base64, cut wire
data, wrong namespace, a changed signature bit, a changed message bit, and
version 2 or later. The reasons correspond as follows.

| Hirsel | ssh-key |
|---|---|
| `Version` | `Error::Version` |
| `Namespace` | `Error::Namespace` |
| `Key`, or another key than expected | `Error::PublicKey` |
| `BadSignature` | `Error::Signature`, `Error::Crypto` |
| `Malformed` | every other error |

## Where the rules differ

These inputs are left out of the comparison. Neither side was changed.

* **Weak points.** Hirsel refuses a small-order key or signature point.
  ssh-key calls Dalek's ordinary `verify`, which accepts some of them. Our
  [laws](hirsel/laws.hirsel) hold the twelve cases of
  [ed25519-speccheck](https://github.com/novifinancial/ed25519-speccheck) to
  its published "Dalek strict" column, where only case 3 passes. The ordinary
  column also accepts cases 0, 1, 2 and 11.
* **Version and reserved field.** ssh-key accepts version 0 and a non-empty
  reserved field. Hirsel refuses both. PROTOCOL.sshsig tells a verifier to
  ignore the reserved field.
* **Text form.** ssh-key accepts text before the header and lone carriage
  returns as line ends, and refuses tabs between the fields of a key line.
  Hirsel does the reverse in each case.

Some work happens on one side only. ssh-key hashes the message before it
compares the namespace, and Hirsel compares first. This changes only the cost
of a refusal, which no row times. ssh-key keeps the comment of a key line.
Hirsel checks the key for weak points when parsing and again when encoding it
for the fingerprint. ssh-key has no such check.

## Readings

These are **smoke** readings and support no claim about time. The
[raw counts](measurements.tsv) come from an i9-13900 P-core on 2026-12-29
(Linux 7.0.0-22, perf 7.0.14, governor `powersave`) while the machine had a
load of 23 and the core's sibling was in use. The engines alternated over six
passes. The table has the medians of passes 1 to 5, in user mode. All events
ran for the whole window on `cpu_core`, with `cpu_atom` not counted. The
compiler was `fadb87c0feffe52954a2aa9b50cd19112ab5e902`, a build of a branch
that contains `c987ede2e92`, `34ce586d276` and `5c24fc10537` but is not itself
on main. The peer was built with rustc 1.99.1.

| Row | Instructions: Hirsel | AVX2 | Serial | Cycles: Hirsel | AVX2 | Serial |
|---|---:|---:|---:|---:|---:|---:|
| `key-line` | 4,394 | 8,086 | | 2,132 | 4,045 | |
| `key-blob` | 2,732 | 1,897 | | 942 | 681 | |
| `sig-parse` | 8,248 | 23,724 | | 3,672 | 8,303 | |
| `verify-short` | 642,162 | 385,738 | 567,334 | 254,918 | 181,958 | 244,777 |
| `verify-long-sha256` | 12.19 | 7.82 | 10.59 | 6.09 | 4.83 | 5.94 |
| `verify-long-sha512` | 28.92 | 31.72 | 34.49 | 10.58 | 10.99 | 12.31 |

The long rows still contain one signature per 65,536 bytes. Taking off the
`verify-short` cost leaves the approximate cost of a message byte:

| Hash | Instructions: Hirsel | AVX2 | Serial | Cycles: Hirsel | AVX2 | Serial |
|---|---:|---:|---:|---:|---:|---:|
| SHA-256 | 2.39 | 1.93 | 1.93 | 2.20 | 2.06 | 2.21 |
| SHA-512 | 19.12 | 25.84 | 25.83 | 6.69 | 8.21 | 8.57 |

## Causes

* **Verification** spends about 57% of its cycles in `fe_mul_into` and
  `fe_sqr_into` of [core/verify_ed](../../../../../core/core/verify_ed.hirsel).
  Dalek's AVX2 build does four field multiplications at once. Against the
  serial build the arithmetic is the same kind, and what remains is code
  shape: 127 of the 220 instructions of `fe_mul_into` are `mov`, because each
  `mulx` copies its operands instead of reading them from memory. The open vein
  [x64-v3-mul-add-row](../../../mine/veins/x64-v3-mul-add-row/) isolates
  that. `thirty_eight`, about 8%, is also called rather than merged into
  each field operation.
* **Key blobs** spend about 17% in small `std.cursor` functions that are
  called rather than merged (`take_frame`, `frame_span`, `take_len`,
  `remaining`). List allocation and the second weak-point check follow.
* **Fixed in the package:** `fingerprint` grew its blob from empty, and the
  armor parser checked every base64 digit before the decoder checked it again.
  Before `cc0f7b7a625` these rows took 4,949, 3,287 and 10,564 instructions.
