# Installed `hirsel lsp` over stdio

An editor-side client drives a kit's `hirsel lsp` through framed stdio. It covers:

- UTF-16 and UTF-8 negotiation;
- a non-BMP line and CRLF;
- fragmented frames;
- revisions in order, plus a coalesced burst;
- cancellation;
- shutdown.

It checks the OWN-7 refusal against the CLI's columns and checks each revision's
document symbol ranges.

Hirsel CI skips this package because it has no installed kit to name. Write
`lsp-kit.hcfg` in this directory, which git ignores. Point it at the candidate
kit's `hirsel` by SHA-256 and give it an empty `work` directory:

```
exec_v1.Policy(profiles: [("hirsel", Profile(
    image: "/abs/kit/hirsel",
    sha256: "<sha256 of that file>",
    argv0: "hirsel",
    args: [[Lit("lsp")]],
    env: [("HOME", Fixed("/abs/home"))],
    dirs: [("work", "/abs/empty/dir")],
))])
```

Then, from this directory, run:

```bash
"$KIT/hirsel" test . --all --frozen --grant 'Exec=lsp-kit.hcfg hirsel'
```
