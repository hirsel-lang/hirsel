# Installed `hirsel lsp` over stdio

An editor-side client drives a kit's `hirsel lsp` through framed stdio. It covers:

- the release `hirsel --version` prints, as the server's version;
- UTF-16 and UTF-8 negotiation;
- a non-BMP line and CRLF;
- fragmented frames;
- revisions in order, plus a coalesced burst;
- cancellation;
- shutdown;
- the errors of a file that is not open, through an unsaved repair, a close, a repair on disk and a
  deletion.

The OWN-7 test reads the [agent guide's repair examples](../../../docs/WITH-AGENTS.md#preview-a-repair).
It compares the dry run's byte edit with the editor's versioned quick fix
in both encodings. Each declaration is ASCII, so adding the byte length of
the preceding lines converts the editor columns to file offsets. The test
checks the corrected source, requests fixes again with fresh and stale
diagnostics, and checks that the CLI skips the editor's LANG-17 placeholder.
It leaves the original UTF-8 input on disk for the installed CLI span check.

To run just the editor suite, stage the inputs from this directory.

```bash
mkdir -p target/editor target/closed
cp ../../ci/installed/editor.hdata target/editor/hirsel.hdata
cp ../../../docs/WITH-AGENTS.md target/editor/
touch target/editor/main.hirsel
"$KIT/hirsel" lock target/editor --offline
```

Write the ignored `lsp-kit.hdata` here with absolute paths to the kit and scratch directories.

```hdata
exec_v1.Policy(profiles: [("hirsel", Profile(
    image: "/abs/kit/hirsel",
    argv0: "hirsel",
    args: [[Lit("lsp")], [Lit("--version")], [Lit("check"), Lit("."), Lit("--json"), Lit("--offline")], [Lit("fix"), Lit("--dry-run"), Lit("--json")]],
    env: [("HOME", Fixed("/abs/home"))],
    dirs: [("work", "/abs/lsp-stdio/target/editor"), ("closed", "/abs/lsp-stdio/target/closed")],
))])
```

Then, from this directory, run:

```bash
"$KIT/hirsel" test . --all --frozen --grant 'Exec=lsp-kit.hdata hirsel' --grant Fs --no-cache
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

Before the first edit, the kit's own `hirsel check` must accept the program, and every member when
it is a workspace. If it does not, the run stops with the errors and records nothing: edits of a
refused program cost something else. The first line of `server.jsonl` says that the check passed,
the SHA-256 of the program's files, how many definitions it has and how many came from the cache.
`tools/perf/suites/longlived.hirsel` declares the first two for the small program and refuses a run
of any other, so change them there when you change what `subject.write_small` writes.

A last argument `broken` is the other case, under its own name: it puts an error in the second
source, requires the first check to refuse it, and expects a refusal after every edit.

After that, `server.jsonl` gets one line per sample in the form `tools/perf/runners/longlived.hirsel` judges,
plus `disk_bytes`, the size of the process's own cache without the packs in `packs/g1`. `check`
gets a store of 1 MiB. It also fails when its rounds store more in those packs than a copy of
the program each, or when `hirsel cache gc` cannot bring the store within its capacity at the end.
For `lsp`, `launcher.jsonl` holds the
same for the `hirsel` process that started the server. The charge is read from the process's
memory, so the driver has to be the one that starts it.

The server can also report its own memory. Start `hirsel-lsp` itself with `HIRSEL_MEMORY_REPORT=FILE`,
since `hirsel lsp` does not pass the variable on, and read the file with `hirsel prof memory FILE`.
There is one point, `cycle`, each time the server has published a check and has no message waiting.
Its count is the number of checks published. The points also tell how much freed memory the server
still holds, which the driver cannot see.

A last argument `leak` leaves 262,144 bytes behind each round, in the server for `lsp` and in the
cache for a watch. A check that calls that run flat is broken.
