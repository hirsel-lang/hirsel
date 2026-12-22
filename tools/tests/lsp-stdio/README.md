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
