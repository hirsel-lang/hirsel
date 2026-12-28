# Application composition

[API overview](../API.md). [Declarations](../app.hirsel). [Facts](../app-facts.hirsel). [Selection](../app-check.hirsel).

A program or Place reference pairs an explicit member key with a package
directory, and `program_entry` or `place_entry` selects a specific public entry
function within that package. Creating a reference has no effect. Return a `List[app.Decl]`
from `compose()` to register entries, hosted Places, local providers and
release jobs. `host_program` hosts a standalone program on the App's group: it
keeps its package's program grants and `program_*` facts and owns no Place
creation capabilities, publications, Place assets or private Env. `group` flattens nested declarations without assigning new names.
`grants` and `program_grants` narrow a Place's or program's grant ceiling
without widening its declared grants, and `root_limit` and
`program_root_limit` set a positive per-member root allowance.

`assets` binds a read-only Dir parameter and `bundle` names an existing
Exec profile. A site input uses `optional` or `require` and needs a matching
[HTTP publication](http.md). For a private service, use `endpoint` or
`program_endpoint`, declare the export with `expose` and name the consumer
input with `argument`, `program_argument`, `program_input` or `private_env`. An address supplies
no authority. Only explicit readiness predicates block startup.

A Place that is only created at run time is a configuration: a Place reference
that no declaration registers as a member. `create(holder, configuration, limit)`
gives a hosted Place the capability to create Places from it. The holder needs a
`places.Places` parameter named by the configuration's key. `manage` adds the
named operations on the created Places and `publish` adds a bounded number of
code versions. None of the three implies another. All holders of a configuration
share its namespace and must state one limit.

`configuration(key)` names a configuration that has no package. It needs a publisher, and
its `grants` declaration is the whole ceiling of the code published into it.

A configuration requires `memory`. `rooms` lists the rooms a birth may select and
both are allowed without it. `network` and `asset_bytes` add resources. Publish a
wildcard [HTTP site](http.md) owned by the configuration to give each birth its own
browser origin, in either room. `surface` then lets exact HTTPS origins reach one
Wire surface or one immutable asset directory. An origin is `Fixed("https://studio.example")`,
or `Slot(origin("web"))` for the host name that the operator binds to `web`. A declaration alone never opens
an ingress.

Without a publisher the code is pinned and a release needs its recipe. With one,
a manifest with explicit grants is enough, or `grants` on a configuration without
a package. A grant ceiling alone cannot authorize a created Place. Use
`publication(configuration, source)` to take the first published version from a
captured Place with an exposed Runner interface. Declare the source with `local`. It cannot be hosted. A publication binds the source tree,
requested grants, immutable assets and its checked offers. A source with a
registered Runner operation may omit `app_permissions` or return an empty list.
Both forms expose zero operations through consent. Use `sdk_from` to generate an
SDK from a separate source package.

`project` takes the App key from `hirsel.hdata` separately from the list,
checks all declarations and returns decisions referring to
the flattened declarations. Composition and projection are pure. They
never start a program, read a secret, or bind a listener.
