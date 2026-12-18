# Core syntax

Create one `Symbols` table for the compilation package and its dependency sources, then
call `parse(text, mode, &mut symbols)` or `parse_bytes(bytes, mode, &mut symbols)`.
`Source` requires function bodies; `Signatures` permits bodiless declarations. Lexing
interns identifiers once into this table. Grammar terminals have prefilled symbol IDs;
parsing dispatches on integers. Symbols from unrelated tables must not be mixed.

A `SyntaxFile` owns one source string and one arena of tokens, nodes and child edges.
`items` contains ranges into those arrays; `item(n)` and `items()` yield Copy borrowed
`Item` views. Token and node IDs address the file. Node byte spans remain relative to
the containing item, while token byte spans and token/child indices address the file.
`Item::token_span` converts a token's span to an item-relative anchor. `SyntaxFile::text`
reconstructs the original bytes from token spans and source gaps, including invalid and recovered source. Whitespace has no token rows; comments stay indexed. Lexical tags are one byte and fixed terminals share their symbol numbers.
A compiler `ResourceRefusal` is separate from language diagnostics; incomplete syntax
must not be published as a successful parse.

`PARSER_NESTING_LIMIT` is 128 simultaneously active recursive productions, shared by
expressions, compound expressions, types, patterns and blocks. It is an implementation
resource ceiling, not a language limit. `ParserStack { at, limit }` identifies the next
token and the exhausted budget; its Display message includes both. Generic arguments
and callable headers recurse through types; attributes, paths and postfix chains are
iterative. The stack measurements and supported thread stacks are documented under
[core parser nesting](../../docs/building.md#core-parser-nesting).

The scanner, trivia/literal decoding, recovery, precedence climbing and relative source
anchors adapt the old front end. Grammar, nodes and token vocabulary belong to the new
language. Goose, Zig and rustc informed the flat arenas and symbols; the lane's
PRIOR-ART.md records choices and tradeoffs. There are no old semantic dependencies.

With the formatter feature, `format(&ParseOutput)` prints a successful owned parse.
The document renderer preserves literals, comments and required punctuation. It uses
four-space indentation and a target of 100 Unicode scalars per line. Optional final
commas follow the chosen list layout. See [Syntax](../../docs/spec/syntax.md) for the
formatting rules. `format_anchored` also returns matching source and output byte ranges
for verbatim fragments. `format_verified` reparses changed output in the original mode
and compares syntax paths, token spellings and comment ownership.

`hirsel-core-syntax FILE` writes canonical text to stdout. Invalid source
prints located rule diagnostics and exits unsuccessfully without formatted output.
Pass `--foreign`, `--signatures`, or `--data` to select the parser. Source is the default.

`format_paths(inputs, FormatAction::{Check, Write})` takes `(PathBuf, ParseMode)`
inputs. A file input is a source; a directory input contributes every `.hirsel` file
below it, recursively, skipping `.git` directories and directory symlinks. It returns
`FormatReport { files, differing, refused }`
in sorted path order. A `FormatRefusal` contains its path, syntax diagnostics and
optional resource refusal. Check never writes. Write prepares every input first and
writes nothing when any source refuses, an equivalence check fails or a read fails. A write-time I/O failure is
returned as an error and may leave earlier files formatted.

The internal binary accepts `--check FILE...` with any one parse mode. It prints
differing paths and fails on differences or refusals. The public CLI calls the
library directly to write.

`tools/buck2/ci_gates.py --cases` checks changed cases in the covered source roots and package
Foreign modules, plus HCFG files. Full mode also checks unchanged tracked cases.
Refusal, gap and resource fixtures retain their original bytes for coordinate checks.

Without Buck, `tools/format_printer.py check|write [FILE...]` lays out the Direct printer with the
declared producer state from `tools/compiler_cycle/declared.py` and selects the same cases from the
pinned corpus projections. Check prints differing paths. Write prepares every case first and writes
nothing when any case refuses. Both refuse a producer binding whose pin or compiled sources differ.

Build `//:hirsel-core-syntax-bin-hirsel-core-syntax` with Buck2 for the syntax oracle. The formatter
differential lays out the same printer and keeps it with `--output`. Keep the printed pin separately
for the audit. It covers the executable, the ordered source units, the entry and both manifests.

```sh
python3 tools/self-hosting/config_export.py corpus --binding BINDING --binding-sha256 BINDING_SHA --output PROJECTIONS
python3 tools/format_printer.py check --producer-state STATE --producer-sha256 BINDING_PIN \
    --config-projections PROJECTIONS --config-projections-sha256 PROJECTIONS_SHA
python3 tools/self-hosting/format_laws.py ORACLE EDIT.hcfg --output PRINTER \
    --producer-state STATE --producer-sha256 BINDING_PIN \
    --config-projections PROJECTIONS --config-projections-sha256 PROJECTIONS_SHA
python3 tools/fmt_corpus.py REVISION --formatter ORACLE --printer PRINTER --printer-pin PIN --output REPORT.json \
    --config-projections PROJECTIONS --config-projections-sha256 PROJECTIONS_SHA
```

`tools/format_cases.py` selects every formatter case and its parse mode. The differential and
audit read manifest projections only from the pinned corpus projection, never from `.buck2`,
and refuse a missing, changed or stale one before printing. This audit reads regular `.hirsel`
and `.hcfg` blobs from the named commit and the projections of those same manifest bytes. The Direct printer
reads both passes on stdin in the mode selected by the manifest and source root.
The oracle checks the original and both outputs independently. The audit records
per-file parser mode, refusals, contract failures and canonical drift. Every admitted
file must preserve the syntax, comments and documentation and produce exact bytes
on the second pass. Generator and original-byte contracts stay with their owners.

Package preparation adapts Go's gofmt file-list reporting and Rust's cargo fmt check
mode. Unlike gofmt's independent writes, a parse refusal here prevents all writes in
one operation. Unlike cargo fmt's external process coordination, the driver uses one
library call.
