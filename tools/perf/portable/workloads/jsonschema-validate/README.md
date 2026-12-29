# JSON Schema 2020-12 validation

Run `bash hirsel-perf/run --rows jsonschema-validate` with the portable bundle.
The workload keeps `hirsel.ai/jsonschema`, `hirsel.ai/regex` and `hirsel.ai/unicode`
in its own `vendor/` store so their version requirements stay independent of the
toolchain distribution. To run the same package test as Linux CI from this directory, use
`hirsel test hirsel --frozen --package-store vendor`.

The peer is the Rust `jsonschema` crate 0.68.0 (MIT) with its locked dependencies.
Both drivers target x86-64-v3 and run on one thread.

[corpus.rs](peer/src/corpus.rs) generates four families from SplitMix64 seed
`0x4a535332`. [corpus.sha256](corpus.sha256) covers the files. Each family has
8 schemas, and each schema has 192 instances that conform and 64 with one flaw.

| Family | Schema |
| --- | --- |
| tree | A recursive syntax tree. Every node is a `oneOf` over 5 to 8 kinds told apart by a `const` member. |
| config | A service configuration with two cross-member rules built from `allOf`, `anyOf`, `not` and `const`, patterns, and open string maps. |
| orders | Batches of orders with nested `$ref` objects, closed members, enums and numeric bounds. |
| readings | 128 to 255 bounded numbers beside a tuple and an `anyOf`. |

| Row | Work in one pass |
| --- | --- |
| tree, config, orders, readings | Check the family's 1,536 conforming instances. |
| reject | Refuse the 2,048 flawed instances of all families, with the first error. |
| compile | Compile all 32 schemas and keep them. |
| drop | Drop the compiled schemas. |

Schemas and instances are parsed before the counter window. The generator fixes
each verdict: conforming instances must pass and flawed ones must fail. Every
timed sample checks the number accepted on both sides, so one wrong verdict in
either engine fails the row. Setup also requires both to refuse the malformed
schemas in [refuse.json](refuse.json). The library's own laws run the official
draft 2020-12 test suite.

## Where the contracts differ

Hirsel charges every check against a work bound and a depth of 64, compares
numbers as exact decimals, refuses an object that names a member twice and runs
patterns in time linear in the text. The error it returns holds a JSON Pointer
and a reason. The peer has no work bound, compares doubles and builds its error
message only when asked.

The corpus uses only the keywords the library implements. It refuses schemas with
others, such as `patternProperties` and `uniqueItems`, which the peer accepts.
