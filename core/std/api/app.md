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
even when a peer is down. A created Place cannot receive a connection.

A program reference that names a Place created at run time is a
configuration. It cannot also be an App member.
`create(holder, configuration, limit)` gives the holder the capability
to create Places from it. The holder needs a
`places.Places` parameter named by the configuration's key. `manage` adds the
named operations on the created Places and `publish` adds a bounded number of
code versions. None of the three implies another. All holders of a configuration
share its namespace and must state one limit.

`configuration(key)` names a configuration that has no package. It needs a publisher, and
its `grants` declaration is the whole ceiling of the code published into it.

A configuration requires `memory`. `rooms` lists the rooms a birth may select and
both are allowed without it. `asset_bytes` sets the staged asset ceiling. Publish a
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
Both forms expose zero operations through consent.

`project` takes the App key from `hirsel.hdata` separately from the list,
checks all declarations and returns decisions referring to
the flattened declarations. Composition and projection are pure. They
never start a program, read a secret, or bind a listener.
