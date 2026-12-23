# Codec mismatches

`codec.resolve(c, writer)` and `codec.schema_mismatches(writer, reader)` report each
part of a writer's schema that does not resolve against a reader's (SEM-10) as a
`Mismatch`, in the writer's order. `at` is the byte offset into the writer's schema.
`kind` is `FieldNotDeclared` (the writer has a field the reader neither has nor
removed), `FieldNotStored` (the reader has a field the writer lacks, with no default),
`VariantNotDeclared` (the writer has more variants than the reader), `VariantMoved`
(the variants at one index differ in name), `AmbiguousRename` (the writer's field
`stored` is an earlier name, `was`, of the reader's field `declared`, and the writer
also has `declared` or another earlier name of it), `NamingChanged` (one of the two names
the variant's fields and the other does not), `TypeChanged` (the types at the path differ) or `Malformed` (the bytes are no schema). `stored` and `declared` are the
writer's and the reader's type, or variant name, at the path; a side that has none is
empty.

`path` names the part from the root type. A record field adds `.name`:
`Account.owner.zip`. A List element adds `[]`, a Map `{key}` or `{value}`, an Option
`?`, a Result `.Ok` or `.Error`, a tuple component its index (`.2`) and a variant's
field the variant name and the field's index (`.Paid.0`), or its name where the variant
names its fields (`.Paid.amount`). A missing or moved variant
is named without an index (`Tag.Marked`).

[Value codec contract](codec.md)
