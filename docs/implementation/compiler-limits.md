# Compiler resource limits (internal)

Implementer notes for resource refusals ([PROG-6](../spec/programs.md)).

A resource refusal is the implementation declining a program that passes one of its own
limits. It is not a meaning of the program, so it stays apart from rule refusals. Its
message starts with `resource`, or says `nesting too deep` for the parser's limits.

| Source | Limit | Reported at |
| --- | --- | --- |
| parser | `MAX_DEPTH` (256) open productions, in `compiler/hirsel-source/syntax.hirsel` | the token where the next production would start |
| parser | `MAX_LINKS` (256) fields, calls, indexes and `?` in one chain, in the same file | the link that passes it |
| type aliases | `MOST_ALIAS_DEPTH` (32) links in one chain, where each alias is one link to what it names, in `compiler/hirsel-compiler/check_generic.hirsel` | the alias with 33 links to the end of its chain |
| type expansion | `TYPE_NODES` (65,536) nodes and `TYPE_DEPTH` (256) levels for one type, in `compiler/hirsel-compiler/check_length.hirsel` | the declaration or expression whose type passes it |
| type layout | `LAYOUT_BYTES` (3,932,160) native bytes, FAIL-17's ceiling for one frame, in the same file | the declaration whose layout passes it |
| recursive instantiation | `RECURSIVE_CHANGES` (12) changes of one template's type arguments along one chain of requests, in `compiler/hirsel-compiler/check_generic.hirsel` | the call or type that asks for the instance |
| entry instances | `build.native.instance_limit` (65,536 by default) instances reached from one entry, in `admit_entry_instances` of `compiler/hirsel-compiler/driver.hirsel` | the message names the function past the limit |

Only the entry instance limit is a setting. It applies to `build`, `run` and `test`, after
the check. Every other limit is a compiler constant. Stored checks are keyed by the
compiler's identity, so none is served across a change to a constant.

Reusing or permuting a template's existing type arguments spends none of its 12 changes, and
other chains of requests have their own.

`check`, `build`, `run` and `test` exit **2** with the code `compiler_resource_refused` when
only these limits stopped the program. With `--json` each diagnostic has kind `resource`. A
program that also breaks a rule exits 1.

Constant initializers have budgets of their own, which
[MEM-34](../spec/budgets.md) states and which refuse as a rule. An initializer that
exhausts the evaluator's host limits (`CT_MAX_*` in `check_number.hirsel`) is refused with
its location and `host exhausted memory for this initializer`.

## Parser nesting

One counter covers every recursive production: brackets, operators, blocks, patterns and
control forms. Several productions can be open for one pair of source delimiters; a
parenthesized expression takes two. The limit is a ceiling of this implementation, not a
restriction on Hirsel programs, and the formatter does not print an incomplete tree. When
changing the limit or the parser's frames, check that a source at the limit still parses on
the smallest stack the parser runs on.

`a.b(c)[d]?` is one chain, and each `.b`, `(c)`, `[d]`, `?` and `?=>` is a link. Later stages
recurse through a chain's links, so the parser counts the links on the longest path into an
expression, with those of the chains in its base and arguments. Nested chains share one limit
of 256, on top of the nesting levels. The shortest chain that overflows the compiler's 8 MiB
stack has about 2,125 links, in `build`. When changing `MAX_LINKS` or a stage's frames, check
that a chain at the limit, inside expressions at the nesting limit, still passes `check`,
`build` and the guest worker.

A chain of binary operators has no limit: the stages walk a long one in a loop.
