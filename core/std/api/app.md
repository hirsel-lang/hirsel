# Application composition

[API overview](../API.md). [Declarations](../app.hirsel). [Facts](../app-facts.hirsel). [Selection](../app-check.hirsel).

`program(key, package)` names a program, including a Place. Use
`program_entry(key, package, function)` to select a public entry. Creating a
reference has no effect. Return a `List[app.Decl]` from `compose()`.
`entry` registers a program a person starts, `host` registers a service
in its own process and `local` registers a development service.
`group` flattens nested declarations without assigning new names.
`grants` narrows a member’s declared grants and `root_limit` sets its
positive root allowance.

`assets` binds a read-only Dir parameter. Use `connect(consumer, name, EndpointTarget(endpoint))` with
a private `endpoint` declared through `expose`, or
`connect(consumer, name, SiteTarget(site))` with a matching
[HTTP publication](http.md). An entry receives the address in the named
environment variable. A hosted or local service receives an argument in
declaration order. An address grants no authority and remains available
even when a peer is down. A configuration cannot receive a connection.

A configuration describes how to start a Place at run time. Give it a key
distinct from every App member key. Any program with the right can start a
Place, including a hosted program, a Place or an App command.
`create(holder, configuration, limit)` grants that right to the named program.
Bind its `places.Places` parameter to the configuration key.
`manage` grants the listed operations and `publish` permits a bounded number of
code versions. Each right is independent. Holders share the configuration's
namespace and must agree on each limit.

`configuration(key)` names a configuration that has no package. It needs a publisher, and
its `grants` declaration is the whole ceiling of the code published into it.

A configuration requires `memory`. For deployment, select one room with
`rooms`, either `[app.Process]` or `[app.Packed]`. `asset_bytes` sets the
staged asset ceiling.

Publish a wildcard [HTTP site](http.md) for the configuration to reserve an
HTTPS origin per Place. The site allows HTTP alone by default. Use
`http.serving(site, app.WireOnly)` or `http.serving(site, app.HttpAndWire)`
to allow Wire. A holder with `Control` calls `places.expose` to open a
publication within those protocols. The publication can wake a sleeping
Place only if the configuration also declares `wake`.

Without a publisher the code is pinned and a release needs its recipe. With one,
a manifest with explicit grants is enough, or `grants` on a configuration without
a package. The host checks the requested grants against that ceiling. Use
`publication(configuration, source)` to take the first published version from a
captured Place with an exposed Runner interface. Declare the source with `local`. It cannot be hosted. A publication binds the source tree,
requested grants, immutable assets and its checked offers. A source with a
registered Runner operation may omit `app_permissions` or return an empty list.
Both forms expose zero operations through consent.

`project` takes the App key from `hirsel.hdata` separately from the list,
checks all declarations and returns decisions referring to
the flattened declarations. Composition and projection are pure. They
never start a program, read a secret, or bind a listener.
