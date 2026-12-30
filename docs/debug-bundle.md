# Debug bundle

A debug bundle is one file that holds what a debugger needs to read a build of one entry:
the lowered CoreIR of every function the entry reaches, a debug map from its instructions
to source places, and the source text.

`hirsel debug bundle [package-dir] --out FILE [--entry DEFINITION] [--target TRIPLE]`
checks the package's entry and writes its bundle to `FILE`, which must be inside the
working directory. `--entry` names another definition of the package by its full path,
such as `local/app@1/main/main`. The target is the host's unless `--target` names one. The
command links nothing. On success it prints one line, the code revision as 64 hex digits, a
space and `FILE`, and exits 0. A refused package is reported as `hirsel check` reports it,
no file is written and the command exits 2. A package with no program entry needs `--entry`.

The write is atomic, and the same package, entry, target and compiler give the same bytes.
A bundle of a Runner Place holds the CoreIR of the runner and the Store too and can take
hundreds of megabytes.

No build writes a bundle, and no build step or runtime reads one. The debug map is no input
of a code address or a code revision ([PROG-9](spec/programs.md)).

## File layout

Integers are little-endian.

| Bytes | Field |
| --- | --- |
| 8 | The ASCII text `HIRSELDB`. |
| 4 | The format word, 1. It names this header and section table. |
| 4 | The number of sections, `n`. |
| `n` rows | The section table. A row is one byte of name length, the name in ASCII, and the section's length in bytes as a 64-bit integer. |
| rest | The sections' bytes in table order, with nothing between them or after the last. |

A section is found by its name. A reader skips a section whose name it does not know, so a
later compiler can add sections under the same format word. A reader refuses a file with
another format word, a name that appears twice, a section that runs past the end of the
file, or bytes after the last section.

| Section | Holds |
| --- | --- |
| `compiler` | The 32-byte identity of the compiler that wrote the bundle. |
| `revision` | The 32-byte code revision of the entry, the one a launch of its executable reports. |
| `target` | The target triple the CoreIR was lowered for, in UTF-8. |
| `entry` | The full path of the entry, in UTF-8. |
| `coreir` | The lowered functions, the entry first. |
| `debug-map` | The source places of each function's instructions. |
| `source` | The source files those places name, each whole. |

`compiler`, `revision`, `target` and `entry` are raw bytes, so any reader can match a bundle
to an executable without reading the rest. The other sections are in the writing compiler's
own encoding. Read them only from a bundle that names a compiler identity you know.

The bundle holds nothing about a running program: no checkpoint, no image and no recorded
state.

The profiler's `--debug` also accepts a bundle that has a `native-dwarf` section, which
holds an image's detached debug file. `hirsel debug bundle` does not link, so it writes no
such section.

On Linux, [the profiler](../tools/prof/README.md) accepts the file from
`hirsel debug bundle` as `--source-root FILE`. It matches `compiler` to the CLI's
identity before reading `source`. It skips CoreIR and the debug map. A row must have
the exact logical path and SHA-256 recorded by the profiled image. That check applies
to workspace files, packed libraries and std alike.

The profiler accepts at most 4,096 sections. For source lookup it limits the file to
512 MiB and the source section to 64 MiB with at most 65,536 files. Each path is
relative, unique and at most 4,096 bytes. Each file holds at most 16 MiB of UTF-8.
Malformed rows and incorrect content digests fail the capture.

## The CoreIR

A `coreir` row is a function's number, its name and its body. Calls in a body name the
functions they call by number. A body is the compiler's lowering of the function, before any
rewrite a native engine makes for its own use.

A position in the bundle is a function number and an index into that body's instruction
table.

## The debug map

The debug map has one entry per `coreir` row, in the same order: the function's number and
its place rows. A place row is an instruction index, a file, a line and a column. It holds
for that instruction and those after it, up to the next row. Files count from one in the
order of the `source` section, and lines and columns count from one. File zero marks
instructions with no source place. A function the compiler generated has no rows.

When a call was replaced by the callee's body, its instructions name the place in the callee.

## The source

A `source` row is a file's path, the SHA-256 digest of its bytes, and the bytes. The digest
is the one an executable's source notes hold for that file.
