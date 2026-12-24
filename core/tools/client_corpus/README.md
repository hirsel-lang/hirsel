# client_corpus

Regenerates `core/programs/runner/tests/client-corpus.json` from Runner sessions checked against
Store. Each recording must replay through the client kernel in `core/sdk_client`. The tool also
replays it into the generated TypeScript client or the source-only Swift port.

The tool stages `core/programs/runner` and its path dependencies into a workspace under `--work`
(default `target/client-corpus`). Published dependencies resolve offline from `--package-store`
(default `core/vendor`). The probe is a staged `@test` that replays the shared Room playout
traces and prints the corpus, so the named CLI runs it and the tool launches only the
policy's images. The `hirsel` profile must be the compiler whose `core` the staged Runner was written
against.

`hirsel run` reaches every external program only through `std.exec`, as a profile in a policy
written for each job. A served run takes only relative `--dir` grants, so run it from the
checkout root. Every path argument except `--root`, `--package-store` and `--runtime` is relative
to the checkout.

```bash
HIRSEL_BIN=...                          # the compiler that stages and runs the probe
SDK_DIST=...                            # hirsel-sdk-dist, for --node
work=target/client-corpus; mkdir -p "$work"
profile() { local i; i=$(realpath "$2"); printf '("%s", Profile(image: "%s", argv0: "%s", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s"))%s], dirs: [("repo", "%s")])),' \
  "$1" "$i" "$1" "$PATH" "$HOME" "${3:-}" "$PWD"; }
printf 'exec_v1.Policy(profiles: [%s%s%s])\n' "$(profile hirsel "$HIRSEL_BIN")" \
  "$(profile sdk-dist "$SDK_DIST")" "$(profile node "$(command -v node)")" > "$work/exec.hdata"
run() { "$HIRSEL_BIN" run core/tools/client_corpus --offline --grant Stdout --grant Stderr \
  --grant Tasks --grant Clock --grant "Exec=$work/exec.hdata $1" --dir . -- --root "$PWD" "${@:2}"; }

run hirsel --room-playout                                     # replay the playout traces only
run hirsel                                                    # replay it, then rewrite client-corpus.json
run hirsel --check                                            # replay a new recording; write nothing
run hirsel,sdk-dist,node --check --node --control all         # and replay it in Node
```

A recording is the same on each run of one build, but another build can put a call-credit grant
on a different batch or reset the stalled reader at a different version. `--check` therefore
judges the new recording by its replay and leaves the checked-in file alone.

`--node` builds `sdk ts-protocol` and `sdk client` with `sdk-dist`, requires the client's shipped
protocol files to match byte for byte, and replays the corpus with
`core/programs/runner/tests/client.mjs`. Each `--control NAME` (or `all`) faults the generated
JavaScript and the replay must reject it. Under `--check`, the generated `clientContractDigest`
must equal the SHA-256 of `hirsel.client.contract.v1` followed by the SHA-256 of
`CLIENT-SPEC.md`, `frame-schema.bin`, the step schema and the checked-in corpus. Without `--check`, a
mismatch is reported.

## Swift (macOS)

Exec checks each image when the policy is read, so the Swift check has two phases. `--swift build`
uses the `hirsel` and `swift` profiles. `swift` must pass `HIRSEL_TAP` through, so add
`("HIRSEL_TAP", Caller)` to its env. The phase builds the Swift corpus Place and generates
`RemotePlace`, `SecondPlace` and the TypeScript protocol. It requires the Swift package graph to
resolve inside the consumer with one shared kernel and no binary targets. It then builds the
plain and Tap consumers and checks that each Tap symbol is in the Tap products and none is in
the plain products. It writes the three built images to `$work/swift/images.txt`.

`--swift replay` takes a second policy that names those images as the `place`, `corpus` and
`corpus-tap` profiles. Exec refuses an image its owner can write, so make them read-only first. It replays the checked-in corpus from each consumer against a fresh
Place.

```bash
run hirsel,swift --swift build
profiles=$(while read -r name image; do chmod a-w "$image"; profile "$name" "$image"; done < "$work/swift/images.txt")
printf 'exec_v1.Policy(profiles: [%s])\n' "$profiles" > "$work/swift.hdata"
"$HIRSEL_BIN" run core/tools/client_corpus --offline --grant Stdout --grant Stderr \
  --grant Tasks --grant Clock --grant "Exec=$work/swift.hdata place,corpus,corpus-tap" --dir . -- --root "$PWD" --swift replay
```

The laws run with `hirsel test core/tools/client_corpus --all`.
