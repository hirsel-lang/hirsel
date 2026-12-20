# client_corpus

Regenerates `core/programs/runner/tests/client-corpus.json` from Runner sessions checked against
Store. It replays the corpus into the generated TypeScript client or the source-only Swift port.
It replaces `core/tools/client_corpus.py`, `client_erasure.py`, `frame_timing.py` and
`tools/sdk-dist/corpus.sh`.

The tool stages `core/programs/runner` and its path dependencies into a workspace under `--work`
(default `target/client-corpus`). Published dependencies resolve offline from `--package-store`
(default `core/vendor`). The probe is a staged `@test` that replays the shared Room playout
traces and prints the corpus, so the pinned CLI runs it and the tool launches only pinned
images. The `hirsel` profile must be the compiler whose `core` the staged Runner was written
against.

`hirsel run` reaches every external program only through `std.exec`, as a profile in a policy
written for each job. A served run takes only relative `--dir` grants, so run it from the
checkout root. Every path argument except `--root`, `--package-store` and `--runtime` is relative
to the checkout.

```bash
HIRSEL_BIN=...                          # the compiler that stages and runs the probe
SDK_DIST=...                            # hirsel-sdk-dist, for --node
work=target/client-corpus; mkdir -p "$work"
pin() { local i; i=$(realpath "$2"); printf '("%s", Profile(image: "%s", sha256: "%s", argv0: "%s", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s"))%s], dirs: [("repo", "%s")])),' \
  "$1" "$i" "$(sha256sum "$i" | cut -d' ' -f1)" "$1" "$PATH" "$HOME" "${3:-}" "$PWD"; }
printf 'exec_v1.Policy(profiles: [%s%s%s])\n' "$(pin hirsel "$HIRSEL_BIN")" \
  "$(pin sdk-dist "$SDK_DIST")" "$(pin node "$(command -v node)")" > "$work/exec.hcfg"
run() { "$HIRSEL_BIN" run core/tools/client_corpus --offline --grant Stdout --grant Stderr \
  --grant "Exec=$work/exec.hcfg $1" --dir . -- --root "$PWD" "${@:2}"; }

run hirsel --room-playout                                     # replay the playout traces only
run hirsel                                                    # rewrite client-corpus.json
run hirsel --check                                            # fail if it is stale
run hirsel,sdk-dist,node --check --node --control all         # and replay it in Node
```

`--node` builds `sdk ts-protocol` and `sdk client` with `sdk-dist`, requires the client's shipped
protocol files to match byte for byte, and replays the corpus with
`core/programs/runner/tests/client.mjs`. Each `--control NAME` (or `all`) faults the generated
JavaScript and the replay must reject it. Under `--check`, the generated `clientContractDigest`
must equal the SHA-256 of `hirsel.client.contract.v1` followed by the SHA-256 of
`CLIENT-SPEC.md`, `frame-schema.bin`, the step schema and the corpus. Without `--check`, a
mismatch is reported.

## Swift (macOS)

Exec pins each image when the policy is read, so the Swift check has two phases. `--swift build`
uses the `hirsel` and `swift` profiles. `swift` must pass `HIRSEL_TAP` through, so add
`("HIRSEL_TAP", Caller)` to its env. The phase builds the Swift corpus Place and generates
`RemotePlace`, `SecondPlace` and the TypeScript protocol. It requires the Swift package graph to
resolve inside the consumer with one shared kernel and no binary targets. It then builds the
plain and Tap consumers and checks that each Tap symbol is in the Tap products and none is in
the plain products. It writes the three built images to `$work/swift/images.txt`.

`--swift replay` takes a second policy that pins those images as the `place`, `corpus` and
`corpus-tap` profiles. It replays the checked-in corpus from each consumer against a fresh
Place.

```bash
run hirsel,swift --swift build
profiles=$(while read -r name image; do pin "$name" "$image"; done < "$work/swift/images.txt")
printf 'exec_v1.Policy(profiles: [%s])\n' "$profiles" > "$work/swift.hcfg"
"$HIRSEL_BIN" run core/tools/client_corpus --offline --grant Stdout --grant Stderr \
  --grant "Exec=$work/swift.hcfg place,corpus,corpus-tap" --dir . -- --root "$PWD" --swift replay
```

The Rust consumer (`--rust`, `--frames`, `--frame-seconds`) is retired. It checked the customer
packages against the root `Cargo.toml`, which the repository no longer has. The command line
refuses those flags.

The laws run with `hirsel test core/tools/client_corpus --all`.
