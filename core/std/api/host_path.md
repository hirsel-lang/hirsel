# Host path

[API overview](../API.md). [Operations and contracts](../host_path.hirsel).

`std.host_path` is a set of pure, lexical functions over POSIX host path text: the paths that a
command-line argument, a manifest, an editor or a build tool names. Such a path may be absolute,
may hold `.` and `..`, and may repeat or end in slashes. The module grants no authority and
does no I/O, so it never consults the file system. A symbolic link can make a lexical answer
differ from what the host would resolve.

[`std.path`](path.md) is the other path module. It checks and builds the strict relative names
that a `Dir` accepts, where `.`, `..`, empty components and absolute paths are all invalid.
Use `std.path` for a name inside a `Dir` (an archive key, an upload name). Use
`std.host_path` for text that names a host location, before a launcher or provider turns it
into a capability.

```
pub type Error: key = MixedRoots | AboveBase | EscapesRoot
```

`MixedRoots`: `relative` was given one absolute and one relative path. `AboveBase`: the
`from` of `relative` still begins with `..` after the common part, so the name of the directory
the answer would have to climb back into is not in the text. `EscapesRoot`: `confine` was
given a candidate that leaves its root.

## Operations

| Operation | Result |
|---|---|
| `is_absolute(p)` | `p` begins with `/` |
| `next_component(p, at)` | the next component and the offset to continue from |
| `normalize(mut out, p)` | appends the shortest lexically equal path (Go `Clean`) |
| `join(mut out, base, rel)` | appends `normalize(base/rel)`, or `normalize(rel)` when `rel` is absolute |
| `parent(p)` | the text before the last component |
| `basename(p)` | the last component |
| `stem(p)`, `extension(p)` | the basename split at its last dot, by Rust's rules |
| `strip_prefix(p, base)` | the rest of `p` after `base`'s components |
| `relative(mut out, from, to)` | appends the path from `from` to `to` (Go `Rel`) |
| `confine(mut out, root, candidate)` | appends `join(root, candidate)` when it stays under `root` |

**Components.** A component is the text between slashes. Empty components (from `//` or a
trailing `/`) and `.` components are skipped; `..` is a component like any other until
`normalize` resolves it. The root of an absolute path is not a component: `is_absolute`
reports it. `next_component` walks them without allocating:

```hirsel
fn depth(p: String) -> u64 {
    let mut n = 0u64
    let mut at = 0u64
    while let Some((_, next)) = std.host_path.next_component(p, at) {
        n += 1
        at = next
    }
    n
}
```

**Normalization.** `normalize` follows Go's `filepath.Clean` exactly: repeated slashes
collapse, `.` components go, each `..` removes the component before it, a `..` directly after
the root goes (`/..` is `/`), and a relative path keeps its leading `..`s. The result is `.`
rather than empty, and only `/` ends in a slash. `join(base, rel)` is the normalization of
`base/rel`, except that an absolute `rel` replaces `base`, as Rust's `PathBuf::push` and
Python's `os.path.join` do. That makes `join(cwd, argument)` resolve a command-line argument.
Neither function can fail. Both reserve their whole result before the first write, so a
refused growth leaves `out` unchanged.

**Names.** `parent`, `basename`, `stem` and `extension` return views into their argument
and do not normalize it. `parent` is `None` for a path of one relative component, for `/` and
for the empty path, and is `/` for a component directly under the root. A trailing slash
does not add an empty component, so `parent("a/b/")` is `a`. `basename` is `None` when the
path has no component. A final `..` is its own basename. The dot rules are Rust's, as in
[`std.path`](path.md): `extension` has no dot, `.bashrc` has no extension, `a.` has an empty
one, and `..` has none.

**Prefixes and relative paths.** `strip_prefix` compares whole components, so `/srv/app2`
does not start with `/srv/app`. It is `Some` with an empty view when the paths have the same
components. It is `None` when one path is absolute and the other is not. It does not
normalize, so normalize both paths first when they may hold `..`. `relative` normalizes
both and gives the shortest `../…/rest` path. It returns `.` when the paths are equal.

**Confinement.** `confine(mut out, root, candidate)` appends `join(root, candidate)` only when
that normalized path has every component of the normalized `root` and does not continue with
`..`. A relative candidate is taken from `root`. An absolute candidate must itself lie under
`root`. `out` is unchanged on `EscapesRoot`. The check is lexical, so it proves that the path
does not leave `root` through `..` or an absolute name. It does not prove that the host
reaches a file under `root`, because a symbolic link below `root` can point anywhere. Use it to
refuse a traversal before resolving a path, and let a `Dir` (`openat2` with `RESOLVE_BENEATH`)
be the authority on the real tree.

```hirsel
fn served(root: String, request: String) -> Result[String, std.host_path.Error] {
    let mut out = string.new()
    std.host_path.confine(mut out, root, request)?
    Ok(take out)
}
```

## Decisions

- **Go's `Clean` and `Rel`.** These are ADOPTED as the normalization and relative-path rules,
  and every row of their tables is a contract test (`/tmp/ref-go`, go 203c30e,
  `src/path/filepath/path.go`, `path_test.go`). Rust's `Path` has no lexical normalization,
  and `components()` keeps `..` unresolved, so it has no equivalent.
- **Rust's `parent`, `file_name`, `extension` and `file_stem`.** These are ADOPTED for names,
  except that Rust's `parent("foo")` is `Some("")` and here it is `None`. Go's `Dir` and `Base`
  are NOT TAKEN: `Dir("x/")` is `x` and `Base("")` is `.`, and both give `.` an extension.
- **`join` takes Rust's absolute rule.** Go's `Join("a", "/b")` is `a/b`. Rust's is `/b`.
  This module resolves paths, so an absolute `rel` replaces `base` (REPLACED). A caller
  that needs the result to stay under `base` uses `confine`, which refuses both an
  absolute escape and a `..` escape. `std.path.join` refuses both instead.
- **Output buffers.** `normalize`, `join`, `relative` and `confine` append to a caller's
  `String`, following [API.md](../API.md#output-buffers). The name operations return views.
  There is no `components` list: `next_component` is the walk, as `string.next_split` is for
  `std.path`.
- **POSIX only.** There are no Windows separators, drive letters or UNC prefixes.

## Left out

Symbolic-link resolution (`realpath`), the current directory (a caller passes it to `join`),
`~` expansion, Windows paths, `with_extension` (use `stem` and two `string.push`es), glob
patterns (use [`std.path.matches`](path.md#patterns)) and conversions to OS strings. Paths
are Hirsel `String`s, so a host name that is not UTF-8 is out of scope.

## Verification laws

[Contract tests](../tests/host_path.hirsel).

- **Go `Clean` table.** Every row of `cleantests` and `nonwincleantests`, and each output
  normalized again. Oracle: Go's table. Bug caught: a `..` that removes a leading `..`, a
  kept trailing slash, `//x` treated as a different root.
- **Append rule.** `normalize` and `join` after existing text in `out` neither reread nor
  remove it, including on a `..` that reaches the start. Oracle: API.md.
- **Go `Join` table.** The two-argument rows, with Rust's absolute rule and `.` for empty
  input replacing Go's rows where they differ. A second law checks that `join` of a relative
  `rel` equals `normalize(base + "/" + rel)` over an 11 × 11 grid. Bug caught: a doubled seam
  slash, or a `..` in `rel` resolved against the wrong floor.
- **Go `Rel` table.** Every row, including its five errors. `out` stays unchanged on error.
  Bug caught: a byte-prefix comparison (`ab/cd` and `ab/cde`), or an invented answer above a
  leading `..`.
- **Names.** Go's `dirtests`, `basetests` and `exttests`, and Rust's doc examples, with the
  listed deviations. Bug caught: `.bashrc` given an extension, or `..` given an empty one.
- **Component prefix.** Rust's `strip_prefix` examples and `/foo/bar2` under `/foo/bar`.
- **Confinement.** Hand-derived rows covering a byte-prefix sibling root, a `..` escape, an
  absolute escape, `/` as root, and an unchanged `out` on refusal.
