# Installed `hirsel lsp` over stdio

An editor-side client drives a kit's `hirsel lsp` through framed stdio. It covers:

- the release `hirsel --version` prints, as the server's version;
- UTF-16 and UTF-8 negotiation;
- a non-BMP line and CRLF;
- fragmented frames;
- revisions in order, plus a coalesced burst;
- cancellation;
- shutdown.

The focused Linux CI step uses `tools/ci/installed` to lock a scratch package
outside the checkout and check the CLI's OWN-7 byte span. This suite checks
the same columns and each revision's symbol ranges. It replays the old
diagnostic against the corrected version and rejects a stale quick fix.

To run just the editor suite, write the ignored `lsp-kit.hdata` here. Pin the
candidate kit's `hirsel` by SHA-256. Use the scratch package directory as
`work` (an empty directory also works for the open buffers alone).

```hdata
exec_v1.Policy(profiles: [("hirsel", Profile(
    image: "/abs/kit/hirsel",
    argv0: "hirsel",
    args: [[Lit("lsp")], [Lit("--version")]],
    env: [("HOME", Fixed("/abs/home"))],
    dirs: [("work", "/abs/editor")],
))])
```

Then, from this directory, run:

```bash
"$KIT/hirsel" test . --all --frozen --grant 'Exec=lsp-kit.hdata hirsel' --no-cache
```

## Memory over a long session

`longlived` drives `hirsel lsp`, `hirsel check --watch` or `hirsel test --watch` through rounds of
edit, refusal, repair and revert, over a small program it writes or one you give it. The kinds of
edit take turns: a body, a signature, a type, a parse error, a refusal in another file, a file
added and removed, and a burst. A quarter, half and all of the way through, it compares what the
process says about a refused program with what a fresh process says.

Build it here on x86-64 Linux, then run it in an empty directory:

```bash
"$KIT/hirsel" build . --grant Exec=host -o /abs/editor
cd /abs/empty
/abs/editor lsp "$KIT/hirsel" 210 7
```

The arguments are the mode (`lsp`, `check` or `test`), the kit, the rounds, and the rounds between
two samples. Seven keeps every sample after the same kind of edit. To use a program of your own,
copy it to `program` in that directory and add its manifest, two sources, the first one's module
name, and an expression in it that the edits may change.

`server.jsonl` gets one line per sample in the form `tools/perf/runners/longlived.hirsel` judges,
plus `disk_bytes`, the size of the process's own cache. For `lsp`, `launcher.jsonl` holds the
same for the `hirsel` process that started the server. The charge is read from the process's
memory, so the driver has to be the one that starts it.

A last argument `leak` leaves 262,144 bytes behind each round, in the server for `lsp` and in the
cache for a watch. A check that calls that run flat is broken.
