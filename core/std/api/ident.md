# Identifier keywords

[API overview](../API.md). [Operations and contracts](../ident.hirsel).

`KEYWORDS` is the compiler lexer's reserved keyword table in byte order,
separated by single spaces. `is_keyword(name)` checks for an exact match
without allocating. Contextual words such as `bound` and the special
placeholder `_` are outside the table.
