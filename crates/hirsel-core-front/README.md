# Core front end

The new language's single check-and-lower traversal. `Program::declare` resolves every
item, then publishes one summary per type declaration (OWN-2: kind, declared bounds,
holds set, layout recipe) in dependency order and checks every signature once. It reads
no body. Inline containment cycles are refused once, at the continuing field of the
member with the least identity; alias chains that reach themselves are refused the same
way (LANG-9). Declared bounds are read, never re-derived (OWN-4).

Constructs this crate does not build yet are recorded as `Gap`s, never accepted silently
and never reported as refusals of the program.

Cases live in `core/front/cases` with hand-derived `// expect:` lines and are checked
against the one core package, `core/core`. See `core/front/README.md`.


The front-end input uses one compilation symbol table and one arena per source file.
`ModuleInput.id` is the index's Copy `ModuleId`. Resolved definitions are `DefinitionId`s;
`Program` maps them directly to declarations/functions, while neutral paths remain the
emission and public query identities. Use and synthesis tables cover only an item's node
range, so many definitions in one file do not allocate file-sized tables per definition.
Generic and parameter names are symbols; the index renders their spelling when needed.

