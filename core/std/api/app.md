# Application composition

[API overview](../API.md). [Declarations](../app.hirsel). [Selection](../app-check.hirsel).

A program or Place reference pairs an explicit member key with a package
directory, and `program_entry` or `place_entry` selects a specific public entry
function within that package. Creating a reference has no effect. Pass
declarations to `new` to register entries, hosted Places, local providers and
release jobs. `host_program` hosts a standalone program on the App's group: it
keeps its package's program grants and `program_*` facts and owns no Place
classes, publications, Place assets or private Env. `group` flattens nested declarations without assigning new names.
`grants` and `program_grants` narrow a Place's or program's grant ceiling
without widening its declared grants, and `root_limit`, `program_root_limit`,
and `template_root_limit` set a positive per-member or per-template root
allowance.

`assets` binds a read-only Dir parameter and `bundle` names an existing
Exec profile. A site input uses `optional` or `require` and needs a matching
[HTTP publication](http.md). For a private service, use `endpoint` or
`program_endpoint`, declare the export with `expose` and name the consumer
input with `argument`, `program_argument`, `program_input` or `private_env`. An address supplies
no authority. Only explicit readiness predicates block startup.

A class is private by default. `wire_class` adds a `WireOnly` ceiling to
the selected template and class policy. The manager must own the matching
wildcard HTTP site for the class origin. Each allowed browser Origin is an
exact canonical HTTPS Origin. The operator can keep the class private or
approve a subset of those Origins and disable wake. Approval cannot change
the surface, path or issuer. A child-managed surface also requires a trusted
manager and pinned code. A declaration alone never opens an ingress.

Use `browser_class` with `BrowserAssets` for an immutable directory. Its
surface names a read-only root in the template ceiling. For example,
`surface: "site"` requires `ReadOnlyDir("site")`. Another directory grant
under that root, such as `Dir("site/cache")`, prevents approval. The path
is a canonical site prefix ending in `/`, and admission requires `ByHub`.
The two surface kinds cannot substitute for one another. A private site
requires explicit exposure, a dedicated hostname and trusted HTTPS before
browser access is available.

A class names its manager, template, code policy, limits, room and fork
policy. Any pinned use requires a template recipe. A template used only
through `published` may provide a manifest with explicit grants and no
executable. A ceiling alone cannot authorize a child. Use
`publication(manager, param, child)` to bind a Published class to a captured
Place with an exposed Runner interface. Declare the child with `local` as
a source input. It cannot be a hosted root. The manager needs a matching
`places.Places` parameter. A publication binds the
child source tree, requested grants, immutable assets and its checked offers.
A child with a registered Runner operation may omit `app_permissions` or
return an empty list. Both forms expose zero operations through consent.
A pinned template cannot also supply this binding. Use `template_sdk_from`
to name the separate source package.

`project` checks the complete value and returns decisions referring to
the flattened declarations. Composition and projection are pure. They
never start a program, read a secret, or bind a listener.
