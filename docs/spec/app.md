# App composition

**An App describes how programs fit together.** A package contains code. A program has an entry and requested capabilities. A Place runs beside a Store. An App names the participants and describes their relationships in one pure value.

`app.hirsel` is the single authoring form for multi-program development, packaging, sites, and hosted releases. A simple standalone CLI or Place requires no `app.hirsel`.

The [Place and App design proposal](place-app-boundary.md) describes the intended
boundary between a Place's request handlers and an App's publication declarations.

## APP-1: One value in ordinary Hirsel

An optional root `app.hirsel` defines one zero-argument, non-waiting, capability-free function `pub fn compose() -> List[app.Decl]`. Its return value answers what to run, what to build, what to connect, and what to deploy.

The owning `hirsel.hdata` supplies the App key under the [manifest rules](packages.md#4-workspaces). For example, an unnamed workspace can set `apps: [("app.hirsel", "notes"), ("ops/staging.hirsel", "staging")],`. A package named `local/notes` needs no entry for its root `app.hirsel`. The checker evaluates `compose` once within the evaluation limits. It passes the key to projection separately.

### Reference compositions

A mixed application with a desktop editor, a CLI importer, a private indexer helper, and a hosted sync Place:

```hirsel unbuilt
pub fn compose() -> List[app.Decl] {
    let editor = app.program("editor", "desktop")
    let importer = app.program("import", "tools/importer")
    let sync = app.place("sync", "services/sync")
    let api = http.site("sync.example", sync)

    [
        app.entry(editor),
        app.entry(importer),
        app.default(editor),
        app.host(sync, app.Process),
        http.publish(api),

        app.assets(editor, "themes", "art/themes"),
        app.bundle(editor, "index", "tools/indexer"),
        app.optional(editor, "NOTES_SYNC", api),
        app.require(importer, "NOTES_SYNC", api),
    ]
}
```

A local-only executable with packaged read-only assets uses the same model:

```hirsel unbuilt
pub fn compose() -> List[app.Decl] {
    let render = app.program("render", "cli")
    [
        app.entry(render),
        app.assets(render, "fonts", "assets/fonts"),
    ]
}
```

### Pure composition libraries

The composition libraries (`std.app`, the App-site constructors in `std.http`, `std.stream`, and `std.turn`) are pure. Their constructors borrow arguments and return inert values. No constructor starts a process, acquires a credential, binds a port, or writes a file.

All items in the list returned by `compose` share one opaque declaration type `app.Decl`. Reference constructors return distinct opaque types (`app.ProgramRef`, `app.PlaceRef`, `app.SiteRef`, `app.Endpoint`, `turn.SiteRef`), preserving static checks without heterogeneous lists or mutable builders.

| Library | Constructor | Result and validation |
|---|---|---|
| `std.app` | `app.program(key, package)`, `app.program_entry(key, package, function)`, `app.place(key, package)`, `app.place_entry(key, package, function)`, `app.configuration(key)` | Distinct opaque reference types carrying a stable key and workspace-relative package selector (with an explicit entry function for `program_entry` / `place_entry`). No registration effect; one package may back multiple named instances. `app.configuration` names a [configuration without a package](#configurations-without-a-package). |
| `std.app` | `app.origin(key)`, `app.suffix(key)`, `app.site_region(key)` | Distinct opaque operator-binding slot references (`Origin`, `SuffixSlot`, `Region`) bound at deploy time via `--set deploy.origin.*`, `--set deploy.suffix.*`, or `--set deploy.region.*`. |
| `std.app` | `app.entry(program)`, `app.host(place, room)`, `app.host_program(program)`, `app.local(place)`, `app.local_program(program)` | Register a runnable entry, hosted Place in `app.Process` or `app.Packed`, hosted standalone Program, local-only Place, or local-only background program. A duplicate key fails even for identical code. |
| `std.app` | `app.default(program)` | At most one declaration, naming a registered `entry`. |
| `std.app` | `app.assets(program, slot, directory)`, `app.place_assets(place, slot, directory)`, `app.bundle(program, slot, package)` | Bind a read-only asset directory slot, or ship a private helper program that its owner starts by the name `slot`. One declaration per owner and destination; private paths never enter the member namespace. |
| `std.app` | `app.optional(program, name, site)`, `app.require(program, name, site)` | Bind a published HTTP site to a consumer input name. Duplicate assignments to one destination fail even if one is optional. |
| `std.app` | `app.endpoint(place, name, protocol)`, `app.program_endpoint(program, name, protocol)`, `app.fixed(endpoint, address)`, `app.expose(endpoint)` | Name, optionally pin a fixed address on, and export a typed service endpoint (`Protocol`: `Http \| Stream \| Datagram \| Runner \| Turn`). Private endpoints require no publication. |
| `std.app` | `app.argument(place, name, endpoint)`, `app.program_argument(program, name, endpoint)`, `app.program_input(program, name, endpoint, required)`, `app.private_env(place, name, endpoint, required)` | Deliver an exported endpoint to a Place argument, program argument/input, or private Env binding. |
| `std.app` | `app.sdk(place, language, output)`, `app.sdk_from(place, source, language, output)`, `app.sdk_protocol(output)`, `app.workdir(place, directory)` | Declare workspace-relative SDK output directories (optionally from an explicit source package) and an explicit member working directory. Overlapping SDK outputs fail. |
| `std.app` | `app.create(holder, configuration, limit)`, `app.manage(holder, configuration, rights)`, `app.publish(holder, configuration, limit)`, `app.publication(configuration, source)` | Give a program of the App, named by its `ProgramRef`, the capability to create Places from one configuration, to operate on them and to publish their code. `publication` takes the first published version from a captured Local Place. |
| `std.app` | `app.rooms(place, allowed)`, `app.network(place, allowances)`, `app.surface(place, name, serving, path, origins, wake)`, `app.asset_bytes(place, bytes)` | Configure created Places: the rooms a birth may select, extra network resources, the one surface browsers may reach (`origins`: a list of `SurfaceOrigin`, `Fixed("https://…") \| Slot(app.origin(key))`) and the staged asset ceiling. |
| `std.app` | `app.placement(place, location)`, `app.region_placement(place, region)`, `app.memory(place, bytes)`, `app.grants(place, allow)`, `app.program_grants(program, allow)`, `app.root_limit(place, bytes)`, `app.program_root_limit(program, bytes)`, `app.retention(place, seconds)`, `app.policy(place, name, enabled)` | Declare hosted placement (fixed or operator-bound `Region`), memory limits, narrowed grant ceilings, per-member root limits, retention and policy flags. |
| `std.app` | `app.group(decls)`, `app.located(decl, site)`, `app.project(key, decls, sel)`, `app.project_site(key, decls, sel, values)` | Group nested declarations, attach compiler diagnostic locations, or project checked declarations (with optional bound site slots). Nested groups flatten at construction with no name, scope, order, or identity effect. |
| `std.http` | `http.site(host, owner)`, `http.origin_site(origin, owner)`, `http.suffix_site(suffix, owner)`, `http.site_path(host, path, owner)`, `http.origin_site_path(origin, path, owner)`, `http.suffix_site_path(suffix, path, owner)`, `http.publish(site)`, `http.private_path(host, path, owner)`, `http.origin_private_path(origin, path, owner)` | Construct a fixed or operator-bound HTTP site reference, publish its route claim, or mark a path prefix private. The Front answers 404 under that prefix on the site, and on `/place/<key>` requests for the owner through any site. |
| `std.stream` | `stream.publish(host, owner)` | Reserve the entire normalized SNI hostname for a hosted stream listener. It cannot overlap an HTTP or TURN publication. |
| `std.turn` | `turn.site(host, owner, ttl)`, `turn.origin_site(origin, owner, ttl)`, `turn.publish(site)` | Construct and publish a fixed or operator-bound TURN SNI site reference with a positive credential TTL in seconds (`1..=4294967295`). |

Names resolve globally across the flattened declaration list before relationships are validated, so declaration order has no scheduling effect. Order is preserved only where it carries meaning, such as argument order. Callers supply durable keys directly; deriving a key from a module path, local variable name, call order, helper nesting, or source span is forbidden. Source locations and helper call sites travel alongside normalized facts for diagnostics only and never enter persistent keys.

### Created Places

Any hosted program of the App, a Place or not, can hold a capability to create Places, and so can [a command](#places-of-a-command). `app.create` names the holder, the configuration and the most Places that can exist from it. The holder is an `app.program` reference. A Place is named by the reference with its own key and package. The configuration is an ordinary `app.place` reference that is not itself an App member. The holder receives the capability through the parameter it declares as `Places(parameter: "kids", class: "site")`, where the class is the configuration's key. A hosted program can also grant a bare `Places`, which binds each parameter to the configuration with its name. A created Place that creates Places of its own must name the class: the host refuses its code while a `Places` parameter is unbound, and names that parameter.

```hirsel unbuilt
pub fn compose() -> List[app.Decl] {
    let hub = app.place("hub", "hub")
    let creator = app.program("hub", "hub")
    let site = app.place("site", "site")
    [
        app.host(hub, app.Process),
        app.create(creator, site, 8),
        app.manage(creator, site, [
            app.List, app.Remove, app.Upgrade, app.Grant, app.End,
            app.Status, app.Control, app.Link, app.Refer,
        ]),
        app.publish(creator, site, 4),
        app.rooms(site, [app.Process]),
        app.memory(site, 268435456),
        app.asset_bytes(site, 1048576),
        http.publish(http.site("*.apps.example", site)),
    ]
}
```

Each authority is separate. `app.create` permits ensuring alone, and a repeated ensure returns its own result. Listing, inspecting and every other operation need `app.manage`, which gives only the named rights. They must be nonempty and distinct. `app.publish` permits at most that many published versions. Without a publisher the configuration's code is pinned and a release needs its attested recipe.

A created Place gets its files with its published version. Set the byte limit with `app.asset_bytes` and allow a grant such as `ReadOnlyDir("reference")` for the program's `reference: Dir` parameter. A holder with `app.publish` starts the upload with `places.begin_assets` and puts the result of `places.finish_assets` in `Tree.assets`. For an App archive, declare `app.place_assets` on the Local source Place and use `app.publication(configuration, source)`. Declaring `app.place_assets` directly on the configuration is an error.

- Holders of one configuration share one namespace and must state the same limit.
- A created Place requires a positive `app.memory` ceiling. In a packed class, that is one cgroup ceiling for all of the class's Places on an installed host. In a dedicated class, it is the ceiling of each instance. Its key is a lowercase identifier of at most 64 bytes, starting with a letter.
- `app.memory` applies on an installed host, which refuses the workload when it cannot set the applicable limit. `hirsel dev` runs every Place without it and says so at its start.
- `app.rooms` lists the rooms a birth may select. Without it a birth may select either.
- A wildcard site gives each birth its own browser origin in either room. The name is canonical lowercase with at least two suffix labels and space for the birth label. A configuration takes one wildcard.
- `app.surface` lets the listed HTTPS origins reach one surface. It needs the wildcard site. An origin is `app.Fixed("https://studio.example")`, or `app.Slot(app.origin("web"))` for the HTTPS origin of the host name that the operator binds to `web`. A plan that leaves the slot unbound is refused and names it. `app.Assets` serves one immutable directory at a prefix ending in `/`, and `app.Wire` serves direct Wire. The creating Place admits each connection with its Place entry of the same name.
- `app.asset_bytes` permits staged data files and does not require a site. The release inventory binds each destination to the length and digest of the bytes read during checking.
- `app.network` reserves kernel bytes, busy polling and hardware timestamps. Positive `busy_poll_us` or enabled hardware timestamps require `app.rooms(place, [app.Process])`. The configuration's reviewed grants still determine network destinations.

A configuration can itself hold `app.create` over another configuration. A chain must start at a hosted program.

#### Configurations without a package

`app.configuration(key)` names a configuration whose code arrives only through `app.publish`. It has no package and no manifest. Its `app.grants` declaration is the complete ceiling for every published version.

```hirsel unbuilt
let site = app.configuration("site")
[
    app.host(hub, app.Process),
    app.create(app.program("hub", "hub"), site, 8),
    app.publish(app.program("hub", "hub"), site, 4),
    app.memory(site, 268435456),
    app.grants(site, ["Clock", "Random"]),
]
```

- A publisher and one `app.grants` declaration are required. An explicit empty list allows nothing.
- Each grant must name a program grant. An unknown name is refused at its declaration.
- The configuration has no SDK, and `app.place` cannot name the same key with a package.
- The plan records the declared list as the requested and permitted grants, and as the creation ceiling without the store `Dir` that each birth binds. The configuration is resolved without package evidence. `Exec` and `Foreign` still await operator approval, with the composition file as their origin.

**Hosted release limits.** The checker accepts every form above. `hirsel deploy` refuses the forms the host cannot enforce, before it submits a revision. `hirsel deploy --plan --offline` refuses them too, with exit 1 and the declaration's source location:

| Declaration | Refusal |
|---|---|
| `app.rooms` absent or naming both rooms | `host cannot let a birth select its room` |
| `app.surface` serving `app.Assets` on a configuration without `app.publish` | `host cannot serve browser assets from a created Place without app.publish` |
| Two `app.surface` declarations on one configuration | `host serves one surface of a created Place` |
| `app.host(place, app.Packed)` | `host requires the Process room for a hosted Place` |

A child class can grant the same authority to bundled code, a member named by `app.publication` or code the hub publishes while running. The package or `app.grants` sets the ceiling. The host checks the built program against the bindings the operator approved, including each `Env` name, each `Exec` profile under its policy and each `Foreign` interface. A publication carries its manifest and pinned foreign files. The publisher can omit rights or ask for fewer names or profiles. A different policy, extra profile or undeclared interface is refused.

The package manifest and `app.grants` use the same vault grant declarations. For example, a configuration without a package can declare both bindings.

```hirsel unbuilt
app.grants(site, [
    "Secret(parameter: \"pin\", source: Sealed(\"site_pin\"), policy: \"mac kdf\")",
    "Cred(parameter: \"login\", source: \"sealed:site_login\", policy: \"kdf\")",
])
```

The operator approves each parameter, vault name and set of uses with the App. A child can omit a grant or request fewer uses for the same parameter and source. Every child of the class shares the named secret. **Whoever can publish code into the class can run code that reads the secret.** The host resolves the name from its vault at each start and refuses a missing name before starting the child. The App and its publication carry only the binding.

#### Places of a command

An `app.entry` program can hold the same capabilities, so a command line tool can create a Place and leave it to other holders. Declare them with `app.create`, `app.manage` and `app.publish` as for a hosted program, install the App with `hirsel deploy`, and start the command as that member of the installation:

```console
hirsel run --member cli --instance shop --tenant TENANT [--context NAME]
```

- The host answers for the command. `hirsel run` opens the connection with the saved host login before the program starts. If the host refuses, it prints the host's reason and exits 1, and the program does not run.
- The holder is the member of the installed App, not the person, the machine or the process that runs it. Two runs of one command are one holder. A Place outlives the run that created it, and a run on another machine operates on it with the same rights.
- The rights are the ones the installed release declares. An update that takes a right away ends it for a running command too. The saved login only opens the connection and adds no right.
- On a host of a Fleet the controller decides about a new Place, a list and a removal, by the [approved terms](fleet.md#place-identity-and-the-registry), and the command needs the right they name for it. The host itself answers for a Place that is already live there, by the rights the installed release declares: ensuring it again returns `exists`, and calls reach it. Install a release without the right to end that too. A member of the App must be seated on that host. If nobody there can send a request, the call returns `Unavailable` at once.
- An App that is removed and installed again is a new holder, even under the same name. The Places its commands created before belong to the removed registration.
- Without `--instance`, outside an App or on macOS, a program that takes `Places` is refused before it starts. So is one that takes a `places.Seed` or a `places.PlaceRef`, which only a program that the host runs receives. For the same reason the host refuses `places.hosted_exchange` from a command.

#### Places authority at run time

Each configuration belongs to the App's installation. The host registers it once, when the App first installs it: the registration names its Places, their keys, the published versions and the budget, and it stays the same whichever members the App has later. Every member with rights to the configuration works on the same Places and the same budget.

One hosted creator's release carries the declaration for a connected set of configurations, where connections include creation, management and publication. The packer picks the smallest member key, so the order of declarations changes nothing, and a later release can name another member without changing the registration. Only the parameters a caller uses need to be bound in its program. Carrying a declaration gives no rights over the other configurations in a chain.

- A member can start before the one whose release carries the declaration is installed. Until then a request answers `Busy` if the declaration gives the caller that right, and `Denied` if it does not. Repeat a request that answered `Busy`.
- The host checks the active configuration on every request. It identifies the serving member or live birth and checks its own rights, independently of the rights of its creator. A grant to a configuration applies to every live birth of that configuration.
- `app.create` permits ensuring. `List` permits listing and inspection. `Link` opens a link and `Refer` confirms a reference.
- `Control` exposes a service or reopens its route, `Grant` issues an instance, `End` ends it and `Status` reads its status or resolves its endpoint. The member whose release carries the declaration handles admission for a surface that requests it.
- A program's `Places` parameters take effect when its release installs. Until then, and after a refusal, the serving release keeps the ones it was installed with.
- `Remove` retires a birth, `Upgrade` changes its version, and `Fork` permits cuts and forks. Only a publisher may stage files or publish. Creators and upgraders can select a version that another holder published within this configuration.
- All holders address the same birth by key. Each live birth occupies one slot in the configuration, including while its creator is absent. Repeating an ensure for the same birth spends no second slot. Retirement returns the slot. The publication limit likewise bounds the retained versions of the whole configuration.
- An update that drops a holder revokes its operations. Its births survive and remain available to the remaining holders under the same registration. Removing the registration closes its namespace. Existing births continue to run and count there. A replacement registration starts its own namespace and cannot take over the old births.

## APP-2: Discovery and selection

File selection and member selection are independent.

- **Positional path.** A command accepts a directory or an explicit `.hirsel` file resolved once relative to the invocation directory. A manifest-backed directory defaults to its unclaimed root `app.hirsel`, and so does a directory below a manifest that holds an `app.hirsel`. The App's workspace is the one of the nearest `hirsel.hdata` at its directory or above it. `check` reads only the default App of a directory with a manifest. For `inspect`, `build`, `run` and `deploy` it may lie above the working directory; `dev` and `secret` keep private state in the workspace and must start at or above it. `run` starts the entry in the workspace directory, whichever directory the command is given in and however the path is spelled ([`hirsel run`](cli.md)). An explicit missing file, two claims on one file, or a broken default is an error.
- **Package artifacts.** After validating the directory's default App, `build DIR --emit KIND` builds the requested artifact of the package in that directory. An explicit composition file or `--member` selects an App bundle and refuses `--emit`.
- **Ordinary sources and manifest-free packages.** An explicitly mapped source module stays ordinary. A directory whose manifest lists its `app.hirsel` in `sources` or `tests.sources` is a package and not an App: `check`, `inspect`, `build` and `run` treat it as one, and `deploy`, `dev`, `secret init|set|status|rotate --app` and `--member` refuse it and name the manifest and the module. A manifest that cannot be read is refused with its own error. In a manifest-backed project, an unclaimed root `app.hirsel` is excluded from member source identities. The [manifest-free directory convention](packages.md#2-hirselhdata) continues to compile ordinary modules without a manifest. The toolchain never discovers executable hooks in dependencies or ancestor directories. Paths inside `app.hirsel` resolve relative to the owning workspace or standalone package root, and helper modules bind through the ordinary package resolver and lockfile.
- **Explicit source files.** When given an explicit `.hirsel` file, the toolchain distinguishes a composition unit by its checked `compose` entry from an ordinary program. A composition file with a malformed `compose` entry diagnoses that entry without retrying as another project. The selected file path enters cache keys and receipts.

| Command | Selection and effect for `notes` |
|---|---|
| `hirsel dev` | Select `editor`. Start one local `sync` instance unless attached or disconnected. Launch `editor`. Never run `import`. |
| `hirsel dev --member sync` | Serve only `sync` and its required local dependencies. |
| `hirsel run --member editor` | Start `editor` with the bindings that `--attach` supplies; with no `NOTES_SYNC` binding it runs offline. |
| `hirsel run --member import -- data.csv` | Refuse an absent `NOTES_SYNC` binding before invocation; otherwise pass `data.csv` as argument zero. |
| `hirsel build --member editor` | Deliver `editor`, `themes`, `index`, and required client contracts for the selected target; exclude `sync`, its Store, and server credentials. |
| `hirsel build` | Build all declared entries and hosted artifacts without launching them. |
| `hirsel inspect app.hirsel --member editor --json` | Explain the selected key, delivered files, inclusion reasons, bindings, effective rights, missing inputs, and owned versus attached processes without launching any program. |
| `hirsel deploy --plan --offline` | Check the hosted release using locally available evidence and report unresolved inputs explicitly without network access. |
| `hirsel deploy` | Submit `sync` and its declared release inputs; no local entry, helper, or dev tool runs. |
| `hirsel dev examples/demo.hirsel` | Use the explicit app file with the owning workspace resolver. |

**Deterministic selection.**
- `run` selects one `entry`: explicit `--member`, then declared `default`, then the sole `entry`. If multiple entries remain, the command lists them and stops.
- `dev` uses the same rule when entries exist, and also starts each `app.local_program` that exports nothing, since no consumer can select it. With no entries, it serves all declared service members (`Host`, `Local` and `LocalProgram`). Explicit `dev` selection may name several services and at most one foreground entry, resolving their dependencies once.
- `build` without `--member` builds all non-local members (`Entry` and `Host`).
- `deploy` acts on the entire declared hosted set (`Host`). A local-only App has no hosted release. Partial `--member` selection is refused on `deploy` so a partial flag can never drop durable groups.
- `--member` always names an App key on App commands. Package workspace membership remains a set of directories; [`--workspace`](cli.md#workspace-commands) stays separate for bulk package checks, builds, and tests, and `--target` stays reserved for compilation.
- Without `app.hirsel`, ordinary package commands keep their direct meaning: a single unambiguous runnable package or Place synthesizes the equivalent minimal App in memory. An ambiguous workspace requires `app.hirsel` or direct package selection.

## APP-3: One checker, four independent decisions

The compiler captures the selected `app.hirsel`, its resolved imports, toolchain identity, package manifests, lockfile selections, and relevant source roots once, then checks and evaluates `compose` as an isolated toolchain unit on the bounded pure evaluator with a typed result sink. Divergence, runtime failure, capability use, or a wrong return type fails with a source diagnostic.

Global structural validity is checked even when a command selects one member. Host-dependent checks, native toolchains, and operator grant approvals are deferred to the selected work so a Linux backend release never needs a desktop GUI toolchain.

### Selection and CheckedPlan

The pure checker takes the manifest key, the evaluated `List[app.Decl]` and a `Selection` (`command`: `Run | Dev | Build | Deploy | Inspect`, `members`, `attached`, `disconnected`, `offline`) and produces one `CheckedPlan` with four independent projections:

1. **Ship.** Follows package, artifact, asset, and explicit `bundle` dependencies and stops at service interfaces. Shared libraries are included; conflicting destinations, circular executable pins, and unexpected files are refused. The delivered inventory is hashed per owner so editing a bundled helper changes its owner's bundle without altering an unrelated hosted release.
2. **Connect.** Resolves endpoints against exports and consumer requirements (`External`, `Session`, `Absent`, `Contract`). Enforces unique bindings per destination, permitted rights, and protocol compatibility. Private endpoints stay private; possessing an address grants no network or data authority. Ordinary endpoint cycles are legal.
3. **Own.** Separates process custody (`Foreground`, `Provider`, `DeveloperTool`, `Attached`). A `run` owns its foreground process and spawned tasks or `Proc` children. A `dev` session owns providers and tools it starts. An attached service belongs to its existing operator and is never stopped when a client exits.
4. **Release.** Selects hosted roots (`Hosted`), created Place configurations (`Recipe` or `OptionalRecipe`), policy (`Configuration`), and route claims (`Route`). Preserves approved ceilings of created Places, immutable recipe pins, operator approvals, and partial recovery.

**Invariant.** For identical captured inputs, settings, and `Selection`, `hirsel inspect` and every command executor consume the same `CheckedPlan`. No consumer may reinterpret `app.hirsel` or rediscover members independently.

Capture fingerprints are kept separate from artifact digests, desired-state digests, and host decision digests: refactoring a helper in `app.hirsel` may invalidate evaluation while leaving the effective hosted release identical.

### Machine inspection and plan output

Within the [v2 CLI envelope](cli.md#machine-output):
- `hirsel inspect [app.hirsel] [--member KEY] --json` runs read-only without project setup, package fetches, worker launches, secret resolution, or deployment mutation. It reports the App key, selected source and member keys, inclusion reasons per originating declaration, file owners and destinations, bindings and their source or absence, owned versus attached members, hosted roles, requested and effective grants where known, unresolved checks, and diagnostics carrying stable categories, keys, slots, and source locations (showing both declarations on conflict). Secret bytes and private launch channel contents are always redacted.
- `hirsel deploy [app.hirsel] --plan --json` emits the checked hosted release plan (with `--offline` performing no network access and reporting locally unavailable recipe digests as unresolved rather than verified).

Without `--json`, `hirsel inspect` and `hirsel deploy --plan --offline` print the plan as text. Below each member's line stand its package and its declarations, with units on sizes and times. A declaration that another line states in full, such as a bound input, is not repeated. A member outside the selection is marked. Characters that could start a line, move the cursor or hide text are escaped.

Source inspection returns the checked plan in `result`. Local offline deployment planning returns it in `result.app`. An App archive report includes the same projection in `plan` alongside independently checked permission and publication metadata. Archive review evaluates the captured composition for the requested selection. A dev session uses the selected providers, foreground, tools, bindings and exports. The standalone dev command emits a `plan` event before reporting an unavailable live supervisor when the required host services are absent.

`selection_reasons` records decisions with their originating sites.

Each member has separate grant evidence.

- `requested_grants` comes from the package manifest, or from `app.grants` for a configuration without a package. Each `Net` entry shows its rule with its whole reach, as in `Net(Connect(cidr: "10.0.0.0/8", first_port: 443, last_port: 443))`, and `app.program_grants` keeps a rule by naming that same text. A recipe may have no rule outside the member's effective grants. An absent key in `app_ceilings` inherits that request. An explicit empty list allows nothing. Widening or conflicting ceilings are errors.
- `permitted_grants` is the narrowed set. A configuration's ceiling also constrains its created Places. A ceiling by itself grants no authority.
- `grant_resolution` records `["Resolved"]` or `["Pending", reason, origin]`. Only resolved members have an `effective_grants` entry. An empty entry positively records zero rights. Missing evidence and required operator approval remain pending. A recipe or final publication requires resolved rights within both applicable ceilings.

Beside the grants, `root_limits` gives the bytes the App sets for a member and `manifest_root_limits` the `build.root_limit` of its package's manifest. A member in neither has the [default](../launch-settings.md#build-root-limit).

`build_values` lists, for each member, the grants that [build options](cli.md#fixing-hosts-ports-and-directories-in-a-build) fixed, with their final values. `requested_grants` still shows them as the manifest writes them. The values are part of the `desired_state_digest`.

`helpers` lists each [bundled helper](#app-5-files-and-private-executables): the program that starts it (`key`), its `slot` and `package`, the directories it may write (`writes`), and the variables it may receive (`env`, or every one that is not reserved with `any_env`).

The `capture_digest` binds original inputs for stale review detection. The `desired_state_digest` binds canonical release facts, normalized package inputs, configuration and grant ceilings. The `operation_digest` covers the serialized plan up to the final digest field, including source sites, selection, decisions, approval evidence and unresolved work. Review clients preserve the original plan bytes for verification. Offline recipe pins remain unverified until their contents can be checked.

## APP-4: Invocation, capability checks, and input binding

**Terminal, signals, and desktop.** App execution preserves [structured execution](cli.md#structured-execution): normal exit status, process-group signal delivery (foreground `SIGINT` and `SIGQUIT` reach the entry directly; `SIGHUP` and `SIGTERM` directed at the CLI forward to the entry; parent-death cleanup terminates orphans), terminal ownership, and GUI initial-thread placement. Developer logs never corrupt guest stdout or terminal interaction. `dev` watches and rebuilds foreground code without silently rerunning a side-effecting command or closing a window with unsaved edits, while preserving warm Place swaps, last-good releases, stable endpoints, Stores, and edit receipts.

**Permissions.** Entry parameters are checked against `Program.grants` and actual recipe slots ([CAP-1](capabilities.md#cap-1-authority-is-explicit)). Entry types determine required capabilities; `Program.grants` declares requested rights; `app.hirsel` may satisfy or narrow them and never widens authority. `build`, `run` and `dev` compile each program with only the grants the App permits, and the App's narrowed list is part of the program's identity. They refuse a program whose entry takes a grant the App leaves out, and name that grant. Neither an endpoint binding nor a tool declaration grants extra authority. `check` applies the same rules to each program the App makes of a package it checks, and refuses a manifest grant that all of them leave out ([Checking packages](cli.md#checking-packages)). Use `--plan` to see [what a program asks for beyond the workspace](cli.md#approving-what-an-app-asks-for) or `--review` to ask before starting it. Local directory overrides follow the [directory rebinding rules](cli.md#rebinding-a-local-directory). `build` can also [fix a member's hosts, ports and directories](cli.md#fixing-hosts-ports-and-directories-in-a-build). `app.program_grants` names such a rule as the manifest writes it, with the setting's name in it.

An App keeps or leaves out a manifest grant as a whole. A package whose programs read different variables therefore lists one `Env` grant for each group, here with `program: Some(Program(grants: Some([Stdout, Env(["API_URL"]), Env(["PAGER", "COLUMNS"])])))` in its manifest:

```hirsel unbuilt
app.program_grants(fetch, ["Stdout", "Env([\"API_URL\"])"]),
app.program_grants(show, ["Stdout", "Env([\"PAGER\", \"COLUMNS\"])"]),
```

`fetch` can then read only `API_URL`, and `show` only the other two.

**Endpoint delivery.** Each selected, permitted `Env` binding uses a reserved per-invocation binding that overrides or explicitly clears the variable so an absent optional link never inherits an unrelated shell value. Program `Args` remain intact. Because `Env` forces a dedicated process ([launch.md](launch.md)), packed members receive endpoints through service arguments (`app.argument`) or typed `places.Ref` inputs; an unsupported binding is diagnosed before launch. `Net` rules are checked independently at bind and runtime, and a dynamic loopback port never implicitly widens a `Net` grant. Runner clients retain Describe, SDK, and entry fingerprint checks.

| Situation | Required behavior |
|---|---|
| Explicit attachment | Validate export, transport, destination, and rights. Use the attached endpoint without starting or stopping a provider. |
| `dev` with an eligible in-app provider | Allocate one stable local endpoint for all consumers of that export (including optional links unless deliberately disconnected) before starting peers. |
| `run` without an explicit value, or disconnected `dev` | Leave an optional input absent and clear its reserved name. Refuse an unbound required input before invoking the consumer. |
| Explicit value is invalid or conflicts | Refuse even for an optional input; never substitute silently. |
| Valid value but unreachable peer | Deliver the value. The peer may be down when the value is delivered. |

Invocation-specific overrides use typed settings scoped to selected keys and inputs. Unknown keys, overrides of undeclared inputs, authority escalation, and ambiguous stream arrangements fail before spawning.

## APP-5: Files and private executables

`app.bundle(program, slot, package)` ships the program of `package` beside `program`, which starts it with `exec.spawn` under the name `slot`. `hirsel build` builds each helper first, for the same target, and writes its place and SHA-256 into the installation's `exec.hdata` ([bundled helpers](exec.md#bundled-helpers)). Every start of a helper [runs the recorded bytes or nothing](exec.md#bundled-helpers).

**What a helper may do.** The helper's manifest fixes its grants. The [review](cli.md#approving-what-an-app-asks-for) lists them separately under the program and slot. The build compares delegated grants with what the owner keeps after `app.program_grants`. It refuses an unavailable right by slot and grant kind.

- A `ScopedDir` must have the same kind and application. A writable `DirView` or `InstalledDirView` needs a writable view of the same root with at least the requested rights.
- An `Exec` or `InstalledExec` profile must belong to the owner's policy and selection. The helper checks its own policy file at startup. A relative `Exec` path resolves from the helper's working directory. `HostExec` requires the owner's `HostExec`.
- Each `Secret` or `Cred` must match an entry parameter of the owner by name, kind, source and policy. At `exec.spawn` the runtime selects just those entry handles for this slot. A missing or dropped handle refuses the start. Only a direct start can pass the [rights pipe](launch.md#secret-rights-for-bundled-helpers). The helper cannot reopen the source or substitute one of its own.
- For `Cred` the owner can pass a sealed credential document. Live IMDS and STS providers and the synthetic issuer have no document to pass at startup. A start that needs one of these providers fails.
- No helper may declare an `Env` name starting with `HIRSEL_`, `LISTEN_`, `LD_` or `DYLD_`. A launcher chooses the working directory, so a helper behind one must use absolute directory paths.

**Who may start it.** The program takes the `Exec` capability. If its manifest declares no `Exec` grant, it may start each of its helpers and nothing else. If the manifest declares `Exec(policy: ..., profiles: [...])`, the program may start exactly the names listed, and each is a profile of the policy file or a helper's slot. `exec.hdata` then holds the policy's profiles as they are written, with the installation record added. The build reads the policy file and never changes it. It refuses, by name:

- a listed name that is neither a profile nor a slot;
- a slot that has the name of a profile in the policy;
- a slot that is not listed and that no listed launcher profile starts with `Bundled("slot")`;
- a launcher profile that starts a slot the App does not ship;
- a program whose `Exec` the App leaves out.

`hirsel run` and `hirsel dev` build the helpers in the same way and start the program with them from [a directory of the run's own](exec.md#bundled-helpers). `hirsel test` does not read `app.hirsel`, so a tested program gets no helper.

#### Behind a launcher

A helper in its own process is not sandboxed. A policy profile can start it through an outside launcher that confines it, with `Bundled("slot")` in the profile's arguments. The review shows the launcher, its fixed arguments and the slot. Hirsel does not know what access the launcher leaves, so the review says that too. What still holds is the helper's own grants, which are fixed in its image. The launcher must:

- start the file at the path it is given. With `BundledSha256("prefix", "slot")` it also gets the recorded SHA-256 and can check the bytes it starts;
- exit without starting the helper when it cannot set up the confinement;
- pass on no variable, descriptor or option of its caller that its profile does not fix.

**System libraries.** A helper that uses `Foreign` loads libraries of the host. For [`hirsel-confine`](../../runtime/hirsel-confine/README.md), the profile names each one as a fixed argument, such as `Lit("--system=libc.so.6")`. If the profile names any and has no `--read`<!-- doc-ref: external --> argument, the build refuses it when the helper needs one that is missing, and prints the arguments to add. With `--read`<!-- doc-ref: external -->, the helper may find a library in a path it can read, so the build does not check. The review lists the names and the system's loader as host libraries that nothing pins. A new version of one asks nothing.

The build writes an installation that only its owner can change, whatever the umask, because a launcher may refuse a helper that others can write to. No one may write the helpers and assets, which `exec.hdata` records, because a [start](exec.md#exec-2-launch-profiles-and-narrowing) refuses a recorded file that anyone can.

Movable bundles extend [EXEC-2](exec.md#exec-2-launch-profiles-and-narrowing) with install-root-relative images and working directories resolved against a fixed root supplied by the verified installation:
- Reject absolute path substitutions, parent traversal (`..`), symlink escapes, digest drift, target mismatches, duplicate destinations, and missing files.
- Resolve each `app.assets` and `app.place_assets` declaration against an existing read-only directory slot; mutable application data stays in granted or scoped directories and is never packaged as an asset.
- A built program reads asset slot `<s>` at `assets/<s>` beneath its installation root, so a moved bundle started from any working directory reads its assets: the image binds the slot's `Dir` parameter to `InstalledDir("assets/<s>")` in place of the manifest's `ReadOnlyDir`, which names the slot's source beside the package. A slot bound to an `InstalledDir` of another path refuses the build. A hosted Place has no installation and keeps its `ReadOnlyDir`.
- Retain the [optional review](cli.md#approving-what-an-app-asks-for) of the App that starts the helper, native signing, platform restrictions (including refusal on platforms that forbid `Exec`), and [EXEC-6](exec.md#exec-6-releasing-a-proc-kills-its-childs-process-group) cleanup guarantees. Packaging a helper neither sandboxes it nor authorizes its launch.

## APP-6: Local execution and tools

`hirsel dev` generalizes the single-Place local Catalog across selected App members while keeping plain standalone servers supported. Local-only services and background helpers enter explicitly through `app.local` and `app.local_program`.

- **Session planning and isolation.** The selected set is planned together, validating workdirs, SDK outputs, and conflicts before binding stable loopback listeners. Address cycles are legal. Services with no exported endpoint allocate no synthetic listener. Local discovery and state are scoped by workspace, App key, and member key so concurrent checkouts coexist.
- **Place assets.** In `hirsel dev`, `app.place_assets(site, "static", "assets/static")` supplies the checked contents of the workspace's `assets/static` directory to the Place's `static: Dir` parameter with grant `ReadOnlyDir("static")`. The session keeps a read-only snapshot, including an empty slot, separate from the member's workdir and writable Store. Restart the session to pick up asset changes. A Place can include its own [browser SDK](launch.md#the-dev-loop) in that snapshot by declaring `app.sdk(site, "ts", "assets/static/sdk/main")`. Dev refreshes the declared output and its sibling `client` directory when the served interface changes. Deployment stages the files already in the asset directory.
- **Edits and per-output SDK state.** A failed compile or schema migration leaves the last serving instance, Store, and matching client description active while independent members may advance. Each SDK output derives from the active Describe, publishes atomically, tracks its own successful identity, and surfaces failures until reconciled. If an edit from A to B writes one output and fails another, returning to A restores every output to A.
- **Programs that read generated SDKs.** A selected foreground or local Program depends on each selected Place SDK whose output directory overlaps a `Dir` or `ReadOnlyDir` in the Program's manifest. Paths match by directory component, including equality and containment in either direction. Resolve Program grants from the invocation working directory and SDK outputs from the App workspace. For example, declare `app.sdk(api, "ts", "public/sdk")` and a Program named `site` that takes `ReadOnlyDir("public")` and indexes filenames with `assets.from_dir`. Run `hirsel dev app.hirsel --member api --member site` from the workspace root. Only a Place’s own browser SDK may be nested inside its asset directory. A directory grant alone does not select a Place. The Program waits for successful publication of its inputs for the active releases. Existing files cannot satisfy the wait. Publication failure refuses dependent startup. A later successful generation reports `restart_needed` for the running consumer without rerunning it.
- **Sealed bindings.** [Provision the dev Catalog](cli.md#host-sealed-secrets) with `hirsel secret init|set|status|rotate --app PATH` before first boot or while stopped. The canonical workspace and exact App key select one private Catalog independent of member selection. Each holds an exclusive `flock` on the App's private state directory, so provisioning refuses while the App is served. Under that lock, provisioning and boot check its ownership record against that workspace, key and directory identity. A missing or mismatched record on an existing Catalog refuses access. A fresh session discards the seal and values with the Catalog.
- **Dynamic classes.** A selected member's `app.create` declarations lower to the same class lines a release registers, and the session's Catalog runs their created Places. `hirsel dev` refuses a selected configuration without a publisher: its code is a pinned recipe, which only a release carries (`hirsel deploy --recipe`). It also refuses an App whose created Places serve browser files (`app.surface` with `app.Assets`), because their sign-in needs an installed App. Pack such an App and [install the archive](#installing-an-app-archive) with `hirsel deploy ARCHIVE --as NAME` to open them. `hirsel dev --plan` shows the grant ceiling.
- **Child addresses.** A fixed nonzero dev port gives a Hub a persistent, separate loopback listener for its class origins. Restarting with the same App state and fixed port rebinds that listener or fails if it is occupied. Follow the complete `Reach.base` the Hub issues. Each birth has its own hostname and retiring a child invalidates that address.
- **Open classes.** A `Published` sibling keeps its own publication limit and ceiling. The session uses the default [`host.places.image_bytes`](../launch-settings.md#host-places-image-bytes) for the maximum assembled open image and the default [`host.places.publish.memory_bytes`](../launch-settings.md#host-places-publish-memory-bytes) for each publication build and law gate.
- **Class limits.** The Catalog enforces the selected class lines for publications and child creation. These lines are fixed at session start. Use `hirsel dev --review` to [review the requested lines](cli.md#approving-what-an-app-asks-for) before starting. A wider line needs a new answer in a reviewed session.
- **Composition edits.** Edits to `app.hirsel` are rechecked before mutating a live session. Invalid edits keep the last good session, listeners, and Stores intact. When a change requires a foreground restart, `dev` reports that requirement without terminating the foreground process until the user restarts it. Normal foreground exit or session cancellation releases owned resources and preserves guest exit status without stopping attached providers.

## APP-7: Interfaces and sites

HTTP policy, routes, TURN, and stream rules live in their transport libraries. A site owns one normalized host and its complete route set, validated with Front's matching, precedence, visibility, and reservation rules before emitting per-destination claims:

- Multiple disjoint paths on one host (`http.site_path`) are supported. Conflicting ownership, duplicate paths, public descendants of `http.private_path`, and partial selections that would silently widen a fallback are refused.
- **Same-name HTTP and TURN conflict rule.** A Place or App may serve HTTP and TURN on distinct SNI hostnames. Claiming the same normalized hostname for both an HTTP site (`http.publish`) and a TURN site (`turn.publish`) is refused as a conflicting publication.
- Private non-HTTP peers (`app.endpoint` / `app.expose`) and network-free programs require no public site or listener. WebSocket upgrades and reconnect behavior are preserved without promising replay for arbitrary protocols. A host must explicitly support a background program's execution contract before admitting it and never fabricates Place durability for an arbitrary process.

## APP-8: Hosted release and durable identity

A hosted App release uses the App key as the custom revision name. Hosted `Host` keys retain their exact host group names. A `Host` declared by `app.host_program` carries `program: true` in the checked plan: it is a standalone Program with only its package's Program grants, its `app.program_*` arguments, inputs, grant ceilings and endpoints. It can hold creation capabilities, and it owns no site publications, Place assets or private Env. Deploy refuses an App that declares no `Host` of either form. Created Places enter a release only through `app.create`. Each `Places` parameter and `places.Ref` is validated against its declared configuration before launch, including direct package launches.

| Selected release input | Required evidence |
|---|---|
| Standalone source Place (no `app.hirsel`) | Direct source registration and package-name group identity; no recipe table required. |
| Multi-member `Host` root | Exact target-specific attested recipe from build output or `--recipe MEMBER=HASH`. |
| Configuration without a publisher | Attested recipe required. |
| Configuration with a publisher | Runnable recipe may be omitted. Verified package roots, grant ceilings, publication limits and operator review remain enforced. |

**External recipe binding.** `hirsel deploy` accepts repeatable `--recipe MEMBER=HASH` (64 lowercase hexadecimal digits) for App releases while preserving single `--recipe HASH` for an ordinary standalone package. Missing required keys, unknown or duplicate keys, malformed hashes, target or package mismatches, and contradictory source/artifact selections are refused. Recipe identity is checked independently of the captured `app.hirsel` fingerprint; authors never edit source to bind build artifacts. Offline planning (`--plan --offline`) performs no network access and distinguishes an absent required binding from a supplied digest whose object is missing locally, reporting the latter as unresolved.

**Entry functions.** `hirsel build` and `hirsel run` enter each member at the function its reference names, or at `main.main` when it names none, with the grants of the package's manifest that the App permits it. The function is part of the program's identity. `run` refuses `--entry` for an App. `hirsel dev` builds each Place at its selected public entry with the same grant restrictions. Changing only that entry publishes a new revision on the existing listener. A missing or private entry leaves the last serving revision in place.

The commands that plan an App refuse a member that they cannot enter, and each cause has its own
message. Where the member's source does not parse, the message is the first syntax error of
[`hirsel check`](syntax.md) with the file, line and column of that source. A module that the package
does not list, a function that its module does not declare and a private function are reported at the
App file, which names them. `--json` carries the same message and place.

**Local root limits.** `hirsel build` and `hirsel run` bind each member's `app.root_limit` or
`app.program_root_limit`. An explicit [`build.root_limit`](../launch-settings.md#build-root-limit),
from `run`'s command line or else the package's manifest, must equal the App's. They refuse a
different one with `APP-ROOT`. Without an explicit one, `build` takes the App's limit as it is, and
`run` refuses one above the development default. `hirsel dev` refuses a Place's `app.root_limit`
unless the package's manifest sets the same limit. A Place's root must also fit `app.memory`
before compilation. When a new generation replaces a serving one, their combined roots must fit that release allowance. None of these declarations grants compiler or
publication resources.

**Hosted root limits.** A hosted `Host` or created Place takes its root limit from `build.root_limit` in its own package's `hirsel.hdata`, and the App declares no `app.root_limit` or `app.program_root_limit` for it. Declaration and deploy differ here:

- Planning accepts both declarations. `hirsel inspect` and `hirsel deploy --plan` check each limit against the [`build.root_limit`](../launch-settings.md#build-root-limit) range and record it in the plan.
- Hosted deploy lowering reads only the configuration facts keyed to a hosted `Host` and carries no `RootLimit`. A `RootLimit` fact among them refuses the deploy as `<key>: RootLimit is not supported by this host`, so a plan that passes `inspect` can still be refused at deploy.

**Reconciliation and durable records.** Host bounds, role restrictions, parallel limits, route ownership, retention and spread checks remain enforced. The host commits the complete revision and all child identities before admitting any member. The source deploy client submits members in key order and sets the parallel limit to one. Endpoint delivery does not wait for the peer to start. All members of one App are placed and moved together on one host. Stale predecessors or invalid members leave live state untouched. Operator wire records (`DeploymentSave`, `DeploymentStatus`, `DeploymentDecide`) and per-child exchanges remain durable host records. Resume operates against the saved revision and original checked inputs without re-evaluating changed `app.hirsel` code under prior approval.

## APP-9: Single authoring surface

`app.hirsel` is the sole public authoring surface for multi-member development, packaging, and hosted releases.

| Authoring concern | Current surface |
|---|---|
| Local multi-member development, sites, working directories, SDK outputs, and typed endpoints | `app.hirsel` member, site, `workdir`, `sdk`, and typed endpoint declarations (`app.endpoint`, `app.expose`, `app.argument`, `app.program_input`, `app.private_env`). |
| Hosted roots and created Places | `app.host`, `app.create`, `app.manage` and `app.publish` declarations in `app.hirsel`. |
| Hosted placement, memory limits, retention, created Place configuration, staged assets and public sites | App-owned declarations in `app.hirsel` (with minimal standalone defaults for a single Place). |
| Release artifact binding | Direct build output consumption and repeatable `--recipe MEMBER=HASH` on `hirsel deploy`. |
| Requested authority and operator settings | `Program.grants` in `hirsel.hdata` for requested authority; operator settings for sealed secret names, tenancy, trusted publisher approval, and target selection. |

**Identity and saved-record recovery.** Standalone Places keep their package-name group identity. Multi-member Apps use the App key as the revision name and exact member keys as host group names. Existing host group names are catalog-wide: accidental adoption is refused and omission never implies deletion. Durable host reconciliation and saved operator records (`DeploymentSave`, `DeploymentStatus`, `DeploymentDecide`) remain inspectable and recoverable independently of the authoring reader. A replacement takes the revision that the host holds as its predecessor. The `deploy.previous_revision` setting names the one it has to be, and the deploy is refused when the host holds another.

### Portable App archives

`hirsel pack app.hirsel -o notes.hpkg --offline` captures the checked composition, selected package closure and asset trees. The explicit composition path selects an App. A directory still selects library packing. The output must be new. Packing checks the foreign files of each captured member as library packing does, by [FFI-3](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking), and captures the bytes that match their pins. Packing reopens the bytes before installing the file. `hirsel inspect notes.hpkg --json` shows the portable root, declarations, requirements, provenance, sites and inventory without launching a member.

An archive opens only with the Hirsel version that packed it. The archive records the digest of its packer's standard library. If that differs, `inspect` and `deploy` say that another Hirsel version packed the archive and give the start of both digests; pack the App again from its source. If it is the same and the content does not match its record, the refusal is `App closure or declaration mismatch`.

Use `http.origin_site(app.origin("web"), owner)` for a named host and `app.region_placement(owner, app.site_region("home"))` for a named placement. A created Place's wildcard uses `http.suffix_site(app.suffix("children"), configuration)`, and a page at a named host opens that Place's surface with `app.Slot(app.origin("web"))`. Bind with `--set deploy.origin.web=one.example`, `--set deploy.region.home=local` or `--set 'deploy.suffix.children=*.one.example'`. These are operator inputs. Unknown, duplicate and incompatible bindings fail. The checker validates the resulting publications together. Unbound sites remain unresolved.

For an unsigned file, verify the full portable root independently. A pinned Git source also requires a full lowercase commit ID. Neither source establishes a publisher or an update channel.

```sh
hirsel deploy notes.hpkg --as personal --root "sha256:$APP_ROOT_HEX" --plan-out review.json
```

Sign with `pack app.hirsel --version 1.2.0 --app-name pkg.example/ada/notes --agent-key "$FINGERPRINT" -o signed.hpkg`. The owning scoped package can supply the name. The version is SemVer 2.0 of at most 255 bytes, with each prerelease or build part at most 64 bytes. `publish signed.hpkg --dry-run` verifies the file against the enrolled publisher and reports the mapping and exact unsigned closure upload intent. With a disposable HTTPS loopback registry, use `publish signed.hpkg --key PATH -o logged.hpkg` to submit that intent. The client checks the receipt, log inclusion, status and retrieved bytes, then writes a new signed file with inclusion evidence. The output must not exist. Retry the identical submission after an interrupted response. Public App submission remains disabled. A release selector such as `pkg.example/ada/notes@1` selects an eligible stable version from the verified log. An exact selector checks the complete spelling.

`update --instance personal pkg.example/ada/notes@2 --plan --json` selects installation review. Combining it with customization or dependency options fails. Review requires the same publisher lineage and name and greater version precedence. Build metadata alone never advances the floor. A static offline review cannot establish the host predecessor, reserve an alias, authorize work or start a guest.

#### Installing an App archive

Plan the installation on the host first, then submit that plan:

```sh
hirsel deploy notes.hpkg --as personal --plan-out review.json --json
hirsel op decide @review.json --json
```

The plan asks the saved host context, or `--context NAME`, and changes nothing. It reviews the archive again from its bytes, reserves no name, and reports `result.installation`:

| Field | Meaning |
|---|---|
| `tenant`, `alias` | The owner and the `--as` name. The pair names one installation on a host. |
| `install_id`, `operation` | 32 hexadecimal digits each. `--request-id` sets the second. |
| `root`, `declarations`, `release` | The App's identity, and the signed name and version, or null. |
| `members` | Each member's group on the host, `app-INSTALL_ID-MEMBER`. |
| `permissions` | Every reviewed offer of the App's own members: member, key, kind, interface, identity and review text. |
| `publications` | Each App publication's host member, Places class, source member, tree digest, asset generation and reviewed offers. |
| `sites` | Each host name and path that a member serves, with its `reach`: `public`, `private`, `stream` or `turn`. |
| `previous` | The last revision the host saved under this name, or null for the first one. It may have been refused or failed. |
| `changes` | What differs from the App as it is installed when the plan is made: the old and new roots and releases, the settings, and the members, permission offers and publications added, removed or changed. Each member is compared with the release it runs, whichever revision installed it. The settings, sites and publications are those of the last revision that took effect as a whole. `settings` names each `--set` value that is new, left out or different, with its old and new value. After a refused first install nothing is installed, so everything is added. When a failed update left a member at another release than the rest, the printed plan names that release. A changed offer or publication gives both versions. `sites` lists the rows added and removed, so a path that becomes public appears in both. |
| `inputs` | The archive with its digest, settings, recipes and stores, or the retained revision for a rollback. Both record the context. |

`result.revision` is the whole installation as the host would save it. The settings are those of an ordinary deployment. Every member has one tenant: `deploy.tenant`, or `default` without it. Bind a locally built recipe with `--recipe MEMBER=HASH` and `--code-store DIR`. An archive may publish a site through its reviewed `app.publication` rows. Bind every operator site slot with `--set deploy.origin.NAME=HOST` or `--set 'deploy.suffix.NAME=*.HOST'` during the install plan. The archive never claims that name by itself. A site publication moves with the installation revision, and removing one stops serving it. The plan reports its tree and asset generation and any public reach change for review.

Plan another archive, or the same one with other settings, under the same tenant and name to update the installation. Keep the revision from the first plan if you might need it again.

```sh
hirsel deploy notes-v2.hpkg --as personal --plan-out update.json --json
hirsel op decide @update.json --wait
hirsel rollback --revision "$FIRST_REVISION" --plan-out undo.json --json
hirsel op decide @undo.json --wait
```

A signed release keeps its publisher lineage and name. Its version must advance the highest installed version, or be exactly the release of that version. For an unsigned installation, only its owner can replace the pin. Verify a new archive independently and give its root with `--root sha256:HEX`. A pin cannot replace a signed release.

The release that is installed can take other settings, for example to move the App to another domain:

```sh
hirsel deploy notes.hpkg --as personal --set deploy.origin.web=new.example --plan-out move.json
hirsel op decide @move.json --wait
```

This is an update like any other: it has its own revision, its own approval and a rollback, which restores the old settings. Each plan states all the settings. One that you leave out goes back to its default, and the plan lists it as removed. A setting that is fixed for an installed member, such as `deploy.trusted` or `deploy.listen`, still refuses the plan, and the refusal gives the `--set` that keeps the installed value. A member whose own configuration stays the same keeps running. Approval covers the complete App revision, and restart recovery resumes the saved member requests.

The same programs with the same settings are refused as already installed. An App that was built again with a changed library is an update, also when its own sources and version stayed the same. After a failed update it is a new attempt. Once a member was retired, the same release installs it again: with an empty Store if it was retired with `--delete-store`, otherwise on the Store that the host kept. While the host is still deleting the old Store, it refuses the plan with `busy`. An App is removed once none of its members has a group and none kept a Store. The next install under its alias is another App with its own ID, and a plan or an approval of the removed App does not apply to it. Settings are kept in the plan and shown in it, so do not put a secret in one.

When an update or rollback leaves out a member, the host running it keeps it available for calls, waking it if it goes cold. Once every member of the new release is installed and running, the host retires the omitted member's group and keeps its Store. A refusal or failure before this step leaves the member in place. A member that was already retired has nothing left to remove, and a Store that was kept stays under its name. While it is still being retired, the host refuses the plan with `busy`.

For a Fleet member, the Catalog asks the controller to retire the group on the host that runs it. The Catalog keeps its record of a remote group until the controller confirms that the group is gone. If the controller refuses, the member stays in place and the installation reports the member and reason in `removal_failure`. A retired Fleet Place keeps its Store and reserves its name until `hirsel fleet remove --place P` erases it.

If a new or changed member needs a departing member's web name, listener, tenant group slot or memory under the host's configured `capacity_bytes` limit, the live review names both members and the resource for each conflict. The host installs the independent members first; one that has since gone idle counts as running. It then retires the holder and installs the member that needs the resource. Members that depend on that member still wait for it. The host refuses a dependency cycle before saving the plan.

The holder keeps serving through earlier failures and refusals. The host asks for the replacement's approvals before retiring the holder whenever possible. A new group needs its listener and group slot at creation. In that case creation approval comes first, but admission and any Fleet registration decision follow retirement because they need the newly created group and its admitted program.

Only the latest saved plan decides which removals to start, including after a restart. Once the Catalog records a Fleet retirement request, it repeats that same request until the controller gives a final answer. A replacement plan must wait for that answer, also when the member's group is already gone. If the replacement fails after retirement, the failure names both members. The host keeps the retired member's Store, and `hirsel rollback` brings the member back with its data. In a Fleet, the retired Place still has the member's name. A rollback or an update that would bring the member back is then refused before anything changes, and the refusal names the command that erases the Place.

An update or rollback succeeds once the members that it leaves out have ended. The command waits for them up to 15 seconds, or as long as `--wait` allows. A member that is still draining then has the state `retiring`, and the command exits 75. If a removal was refused, the member has the state `failed` with the reason, and the command exits 1. The host finishes removals on its own, including after a restart. The installation reports `settled: false` until the groups are gone. Their names stay with the installation.

An update can add, remove and change the sites of an installed member. The old sites serve until the member's new release is installed. A failed update keeps them, and a rollback restores those of its release. A name that another App uses refuses the whole update before anything changes. To move a site between two members that both stay in the App, remove it in one update and add it in a later one.

Rollback uses an earlier installed revision in the host's retention window. It restores the release and its reviewed offers and never rewinds Store data. Store compatibility checks still apply. Neither an update nor a rollback restores session consent.

`hirsel op decide @FILE` first refuses a file in which [any part was changed](cli.md#a-saved-plan-is-used-as-written), including a permission offer or its review text. Grants are changed in the App, not in the plan file. It then checks the archive again, or asks the host for the retained revision. It submits exactly the planned revision against `previous`. It refuses another host or changed archive. If the host has moved on, the command exits 75 without submitting. `--approve` takes the planned revision. To change a limit, make a new plan.

The host saves the revision and the member requests together. After a restart or a lost reply, submit the same file again. The host rejoins the saved requests and keeps completed work. If the host stopped before a member's cutover, that member's update starts again under the approval it has. Submit within `host.operator.admission_ms` (10 minutes by default) of the host's return. After it, the member has failed and needs a new plan. Submitting a new update or rollback of the App before then takes over at once whenever only requests left open by a restart (with no attempt running and nothing switched) stand in the way: in the same transaction those requests end as failed, naming the replacing revision, and submitting the old plan file afterwards is refused with that reason. Members the interrupted update already finished stay as they are, and the new plan is checked against what is installed. An update that is running or held for a decision still blocks a new one. A host can still hold a member, for example when its plan asks for more than the reviewed file. The command then exits 75 and names it. [One decision](cli.md#deciding-a-held-deployment) covers every held member and takes the update to its end.

`hirsel op decide` [approves](cli.md#deciding-a-held-deployment) the first or a later release of an App, with all its held members, including a reviewed change of its Place classes.

`hirsel deploy notes.hpkg --as personal --plan --offline` checks the archive locally. The host revision and the comparison with the installed permissions remain unresolved. Make a live plan before submitting.

Read back what the host saved with [`hirsel call --instance personal --tenant default --member KEY --list --json`](cli.md#selecting-installed-app-permissions).

#### The archive's bytes

Counts, lengths and numbers are minimal unsigned LEB128, text and bytes carry a length before them, and a flag is one byte, 0 or 1. An App archive is the nine ASCII bytes `HIRSAPPAR`, version byte 1, the 32-byte App root, the header with its length before it, and the payload bodies. The header holds at most 8 MiB:

1. A signed flag. When it is 1, the signed statement and the signature follow, each as counted bytes. The signature is the signer's registry subject as text, the scope's grant generation, and the proof as counted bytes.
2. The payload count, then one row for each payload: a kind byte, the 32-byte key, a compressed flag, the stored length, the SHA-256 digest of the stored bytes and the expanded length.

Rows are in strictly increasing order of kind and key, and the bodies follow in the same order. Kind 6 is a library in one Zstandard frame, keyed by its library root. Kind 12 is the App record and occurs once. Kind 13 is a file, keyed by its SHA-256 digest. The root is the digest of the App record under the domain `hirsel.app-root.v1`. The signature and the compressed library frames stay outside it. An App archive isn't a [closure bundle](launch.md#content-addressed-publications), and a file that opens with that envelope's magic is refused as an App.

The proof signs 32 bytes: the digest, under the domain `hirsel.app-release-proof.v1`, of the statement's own digest under `hirsel.app-release.v1`, the subject as text and the generation. A reader takes a signed archive only when the user's registry route and that registry's verified log agree with it. The statement names the route's origin, the archive's root, and the scope's enrollment by the SHA-256 digest of the intent that first bound the scope. The generation is the scope's current one, and the subject's grant allows publishing the App. Anything else is refused, and so is a scope whose log the reader can't verify. Reviewing an App archive and `hirsel update --instance --offline` read the log this user last verified, and `hirsel publish` fetches the current one.

The record carries the declaration digest, taken under the domain `hirsel.app-declaration.v2` over the App key and then the sites, facts, manifests, permission offers and publications. Each of these five is a count followed by its rows in increasing byte order. A manifest row is the member selector and the SHA-256 digest of its normalized manifest. A publication row is:

| Field | Encoding |
|---|---|
| Configuration key | Text |
| Digest of the published source tree | 32 bytes |
| Assets | A flag, then the 32-byte asset generation digest when it is 1 |
| Key of the captured Local Place | Text |

#### Normalized manifests

An App holds each manifest in a normalized form, so comments and layout never change the root. The value is written on one line as `pkg_v1.Package(…)` or `pkg_v1.Workspace(…)`, with `, ` between items and `: ` after a label. Text is quoted as Hirsel data: `"`, `\`, newline, carriage return and tab are written `\"`, `\\`, `\n`, `\r` and `\t`, any other character that Hirsel data refuses raw in quoted text as `\u{…}` with at least two lowercase hex digits and no other leading zeros, and every other character as itself. In a package:

- Fields keep the order of the source manifest. Reordering them changes the root.
- `apps`, `tests`, `toolchain` and every field whose value is `None` are left out. A field that spells out a default stays.
- `dependencies`, `foreign`, `sources` and `assets` are sorted by key. Keys compare as counted text, so a shorter key comes first when both are under 128 bytes. A repeated key is refused.
- `Inherit` becomes the dependency that the workspace declares.
- A `locator` becomes `Store`.

For the declaration digest, a workspace keeps only `members`, `root_package` and `selections`. `members` lists the members that the App reaches, sorted, without the root package. `root_package` is present when the App reaches it. `selections` keeps the published packages that the App reaches, sorted by key as above, and is left out when none remain.

After hashing the normalized manifests, the packer adds one `apps` entry to the archived root manifest. It maps `app.hirsel`, the name used inside the archive, to the selected key. This preserves the key even when packing another file or omitting an unreached root package.

`compiler.prepare_app` and `compiler.check_app` give an App the same root as `hirsel pack`, or refuse it. They refuse an App whose Host or Local member declares `app_permissions`, and an App with an `app.publication`. Use `hirsel pack` for these.

### Static Place permission offers

Expose a named Runner endpoint with `app.expose(app.endpoint(place, "numbers", app.Runner))`. The owning package can declare one `fn app_permissions() -> List[runner.PermissionOffer]` with a literal list as its entire body. The compiler reads the checked declaration without calling the function. Omission gives that member an empty list. The [two-Place example](../../tools/tests/fixtures/permissions/api/main.hirsel) binds an offer to a registered operation.

The identity expression is `clone(code.identity(code.describe(operation)))`. The other fields are literals or Runner variants. Use the complete exported codec fingerprints. The checker compares them against the checked operation, including the result wrapper. It verifies the member, interface, kind, recovery and registered reply bound. It rejects registrations or schema expressions it cannot resolve statically. The review text is optional. Use `runner.permission_offer(key, member, interface, identity, kind, recovery, args_fp, result_fp, args_max, reply_max)` to omit it, or construct `runner.PermissionOffer` with labelled fields including `review`. Omitted text encodes as the empty string. Text must be free of ASCII controls.

The declaration digest includes the per-member map ordered by encoded member key. Each row contains the member text and a count followed by the offers in strictly increasing encoded `(key, interface, identity)` order. The complete deployment request must fit `operator.MAX_FRAME` and the saved installation revision must fit `store.VALUE_LIMIT`. Each offer carries key, member, interface, identity bytes, kind, optional recovery, argument and result fingerprints, argument and reply bounds, and review text in that order. The App encoding uses unsigned LEB128, byte-counted text and bytes, and the Runner kind and recovery tags. Compare the minimal unsigned LEB128 length prefix and payload of each field bytewise. For the same key and interface, a 256-byte identity sorts before a 255-byte identity. Distinct keys can offer the same operation and a key can cover several operations. Repeating the tuple with different metadata fails. Offers grant no authority or session consent.

### Browser access to created Places

Created Places are private by default. An `app.surface` lists the kind, name,
path, initiating origins and wake choice that the manager may expose. It
opens nothing. The manager must explicitly call `places.expose` for the
birth, exact authority and path and a nonempty subset of those origins.
The admission argument is required. There is no implicit public admission.
The defaults are a private surface, no policy handler, and `Subscribe` when a
declared permission is selected. `ByHub` and `Calls(false)` or `Calls(true)` are
explicit choices.

* `Declared(Subscribe)` admits the listed origins without a Hub call. It
  allows queries on the Wire surface. Transactions are off unless the author
  selects `Declared(Calls(false))` or `Declared(Calls(true))`. The publication
  itself identifies the grant. This choice requires Control and Grant on
  the class, and Expose and Grant on the manager's Places handle.
  A direct Wire connection gets a fresh anonymous Caller. An Authorization
  header confers no additional rights. Browser assets still require their
  authenticated handoff and live consent.
* `ByHub(name)` opts into a decision from the manager's `runner.place_entry`
  with the surface's name. List the entry in the startup plan's `calls` with
  `runner.triggers.place_entry` and supply the `call` mint in `StartupLive`.
  The handler receives `G`, a `store.Reader` and `store.Snapshot` for the
  manager's Store, the stamped `places.PlaceKey` and
  `take runner.FrontConsult`. It can read the manager's rows at the post-mint
  permission check. Return an error if a read fails.
  Each `runner.FrontConsult` carries the installed child's offered identities
  and kinds for the challenged release. Its `held` field is empty on the first
  question and carries the host's earlier caller, rights, grant and chosen
  identities after wake or on renewal, and the `key` of the latest decision. The
  handler returns a
  `runner.WireDecision` with `FrontEverything` or `FrontIdentities` containing
  identities from that list. A decision may use `FrontOwnGrant` for the
  publication's own grant or `FrontNamedGrant` for a live grant that
  `places.grant` returned for this publication. The own grant has no fixed
  rights. It gives the rights the decision states, and the host checks at each
  decision that the manager may give them with `places.grant` now, so the
  manager needs `Grant` on the class. It lasts as long as the publication: end
  the whole publication to end its connections. A named grant that ended or
  belongs to another publication refuses the connection. The host resolves the choice against its installed rows and refuses
  an identity the child did not offer. Its proof keeps those full rows, while
  `rights` still narrows query and transaction use. On a `ByHub` or
  `ChildManaged` surface, a decision with `Calls(false)` or `Calls(true)` can
  also select `granted` and `compute` entries. A `Declared` surface offers
  queries and transactions only, and no surface offers Room or Event entries
  to a decision.
  A decision's `key` is up to 128 bytes that the manager chooses, such as the id
  of the credential it checked, and may be empty. A longer one refuses the
  connection. The host does not read it and returns it only in `held.key`. It
  appears in no log or error and goes to neither the client nor the created Place.
  With it a manager can tell two credentials of one caller apart on a renewal and
  refuse the one that was replaced. A renewal may name another key.
  The host asks again after wake with the same credential, and during use
  with `credential: None`. A renewal cannot add an entry that its earlier
  proof did not allow. The host asks for a renewal when half of the decision's
  time is left, also when the client sends nothing. The connection goes on
  under the decision it has meanwhile. If the manager is being replaced, the
  host asks its next run. If the manager has no room for the question or does
  not answer it in time, the host asks again when half of the time then left has
  passed. If no new decision comes, the connection closes at
  the earlier decision's `expires_ms` and gets nothing after it. A missing
  entry, a refusal, an unknown identity or a
  stale decision closes the connection. The host never falls back to declared
  access.

The optional `runner.on_front_policy` handles grant ends. By default an end
completes when the host has recorded every physical close. With a handler
it also requires the manager's durable policy commit. Neither choice changes
the admission argument.

Use `places.endpoint(p,
generation, birth)` on the owning manager to check the current binding.
`Private` means there is no open service. `Unavailable` means the binding
could not be verified. `UnavailableReason(text)` says why: no installed
release declares the class, as when a Hub runs outside an installed App. Only `Bound(origin, publication, activation,
surface)` identifies a usable site. Check the activation and surface before
use and resolve again after a restart or cutover.
A publication belongs to the activation of the birth it was opened for, and is
judged under the App revision that admitted the release this activation runs. So an
update of the App leaves the site of a created Place as it is: the site serves the
release that runs, with that release's assets, until the Place is upgraded or
retired or the site is withdrawn. A page that needs the manager's
decision waits while the manager changes versions, and an open connection goes on under
its last decision until that one expires. Access ends at once when the
App's current revision no longer declares the class or publishes the member there,
when the manager or the operator withdraws the site, and when the person's own
access is withdrawn.

A login belongs to a person and a site. It lasts through an update of the App and an
upgrade of the Place as long as the release that runs offers the selected permission
unchanged in every field, including its review text. If the permission changes, the
login ends and the person signs in again. An open connection keeps
its caller and rights. If the manager's next decision names others, the connection
closes with 4401 and the client opens a new one.

When a Place upgrade has ended the old publication and the Hub is exposing the new
one, a page already admitted for the created site's origin waits within its request
deadline and then uses the new publication's assets and permissions. If the Hub does
not expose it again before that bound, the page receives HTTP 503 with `Retry-After`
and the old publication is never used. A waiting page whose login has ended, or whose
permission the new release changed, receives that answer at once, and the other pages
keep waiting. A Hub withdrawal or a removed Place ends the site immediately.

When an update of the App replaces its Hub, a page that the old Hub had not admitted
yet waits for the new one, if the Place keeps its run. While the created Place itself
is upgraded, a new page waits, and a page that was already being served finishes on the
release it began with. A page that the host gives up while the App or the Place changes
receives HTTP 503 with `Retry-After`.

After an upgrade of the birth its publication admits nobody and `places.endpoint`
answers `Unavailable`.
Call `places.expose` again to reopen the site. If the manager also holds End, this
ends the old publication, closes its connections and answers `Busy` until that end
is complete, so repeat the call. Otherwise it answers `Busy` until a holder of End
has ended the old publication. A publication of the current activation is never
ended this way.
A birth has one open exposure. `places.expose` with the same surface, origins (in any
order) and admission answers the site that is open, also after a restart of the host or the
manager. An `expose` that differs changes nothing and answers `Exposed(text)`, which names
each difference. To change a site, expose it the same way to get it, end it with
`places.end`, then expose it anew. While an earlier exposure is still ending, `expose`
answers `Busy`.
For either admission mode the author chooses the Wire permission.
`Subscribe` grants no calls. `Calls(false)` admits fresh calls and
`Calls(true)` also permits requests for recovery. Permission alone creates
no saved positions. The relay executes `runner.transact_unrecovered` entries
and reports missing history for a queue it cannot resume. An open subscription
receives the initial view and subsequent changes until the client unsubscribes,
access ends or the session closes.
A `granted` entry also needs the created Place's own consent: its startup plan
lists the entry in `calls`, and an unlisted one answers `NotAllowed`. A
`granted` or `compute` call runs beside the connection's other calls until its
own deadline, at most 300 seconds. A connection has at most 32 such calls
running and gets `Overloaded` for the next. If the decision or the publication
ends during such a call, the host cancels it and the caller gets no result. A
`granted` call that a narrower decision ends answers `InDoubt`, because it can
already have acted outside. A closed connection leaves it in doubt as well.

The managed Wire manifest gives each entry's `args_max` and `reply_max` in bytes.
Native and page clients ask for the largest argument among the entries they select,
including space for the call header. The Place grants what fits its session budget
and the public relay's 256 KiB delivery, including the entry schemas and framing.
A 4 KiB entry keeps its 4 KiB argument limit even if another entry accepts 1 MiB.
Before sending a call or query, the client checks the encoded size against both
the entry and the current grant. A refusal reports the size and the exceeded limit.
A smaller grant after reconnect cannot turn a pending call into a fresh call.

A WireOnly surface cannot serve browser assets. A bodyless GET of `manifest.json`
below the Wire path goes through the same admission as a connection to that path. The
Hub sees the Wire path and the same `DirectWire` audience, Origin and credential. Its
decision applies only to that read. The running Place describes the entries the decision
allows. The subsequent upgrade needs its own decision.
A page on a listed Origin can `fetch` the manifest with an `Authorization` header. It reads
the catalog, or the status of a refusal: 403 for a credential the Hub refuses, and 503 with
`Retry-After` while the Hub is away or the Place sleeps and the surface does not wake it.
A page on another Origin reads nothing. This covers the manifest only: the App's routes and
assets keep their own rules.

For a bound BrowserAssets surface, the installation owner uses a
key-authenticated operator connection and a live session with consent
for the exact child selection. `AppSiteAsk(grant, selection)` answers
`Private` when the class has no BrowserAssets front, `Unavailable` when
no site is live, and `Bound(publication, origins)` with the live
service publication number and the approved initiating Origins, which are the
ones the App's `app.surface` lists. It asks
the Front nothing and issues no handoff. `AppHandoffAsk(grant, selection,
publication, origin)` takes that publication number and one of those
Origins. Keep the one-use answer in memory for the
[browser form submission](../../core/programs/runner/RUNNER-SPEC.md).
The session must remain live while the browser uses the site.

#### Guest handoff

Each issuer approves its own entry in a cross-deployment invitation. After
authenticating the recipient, the installation owner sends
`AppGuestHandoffAsk(selection, publication, origin, recipient, until_ms)`
over its key-authenticated operator connection. Use the complete
`AppSelection` from the current permission projection, the publication
from the manager's bound endpoint and one approved initiating HTTPS Origin.
`AppRecipient(authority, subject)` names the authenticated recipient in
the issuer's invitation system. Each field takes 1–256 bytes. The issuer
owns invitation redemption, recovery and delivery to that recipient.

The host checks the owner, installation, revision, member, birth,
activation, serving generation, projection, offer key, interface and
callable identity before it returns `AppGuestHandoffAnswer(guest, url, code)`. The requested
exclusive Unix millisecond expiry must be in the future and at most
`host.guest_max_ms` milliseconds away.
`guest.until_ms` is that expiry.
The host also enforces elapsed time on its monotonic clock.

Use `platform.browser.guest_handoff(selection, publication, origin,
recipient, until_ms, now_ms, exchange)`. Keep the returned `AppGuest`
handle with the issuer. Give the recipient only the `Handoff` form, over
the approved channel. POST `code` from that exact Origin to
`https://<authority>/hirsel/handoff` before `host.browser_handoff_ms` milliseconds
elapse and before the grant expires.
The code is a one-use bearer value. Front commits the usual host-only
cookie for protected asset GET and HEAD requests. A supplied guest
Origin must match the initiating Origin. The browser needs no
operator key or machine enrollment. The in-memory approval survives
operator disconnect and is independent of every owner App session.

The cookie grants no Wire operations. After redemption the issuer can
read or subscribe to the approved Query for that recipient.
For a hosted member without a child site, call
`browser.guest_reader(selection, recipient, until_ms, now_ms, exchange)`
after redeeming the invitation. Its `AppGuestReaderAsk(selection, recipient,
until_ms)` returns `AppGuestReaderAnswer(guest)` only for a checked Query
on a direct member of the owner's installation. It issues no code or
cookie and cannot select a published child. The same `host.guest_max_ms` limit applies.

Authenticate the recipient before each read or subscription and look up
its retained handle.
`browser.query_guest(guest, args, now_ms, exchange)` sends
`AppGuestQueryAsk(guest, args)` and decodes the single Runner view in
`AppResultAnswer`. The host selects the original offer and supplies the
Runner permission Caller. Its issuer is 2 and its stable subject is
`browser.guest_subject(guest.issuer, selection.scope.install_id, recipient)`.
`guest.issuer` names the Fleet, or the host when it is in none.
The recipient cannot supply a different offer or Caller.

For live delivery dedicate one authenticated operator connection to
`browser.subscribe_guest(guest, args, now_ms, exchange)`. Keep it open
after `AppGuestSubscribeAsk(guest, args)`. The first
`AppGuestFrameAnswer(frame)` supplies a Holder Batch with one
`Complete` for sub 1. Pass each subsequent answer on that connection to
`browser.guest_frame(answer)` for a matching `Delta` or replacement
`Complete` in release order. No further read request is needed.
With an `OperatorClient`, use `operator.open_guest_stream(client, until)`
with a deadline covering the stream. Supply
`operator.guest_exchange(mut stream, take ask)` as both exchange callbacks
and read updates with `operator.next_guest_answer(mut stream)`. The
one-shot `operator.exchange` closes after a single reply.

The host sends Runner a Query-only `SubscribePermission` under the same
guest subject and exact selection. It matches each `PlacePermissionFrame`
to its child and ticket and rechecks the owner key, approval, installation,
birth, activation, generation and offer before forwarding.
The stream ends when the grant expires, bounded by the original monotonic
deadline. A lost binding or withdrawn grant cancels the
ticket and discards late frames. Clear the image on terminal `ErrorAnswer`
or disconnect. A new subscription starts with a fresh image.

To stop one stream, call `browser.unsubscribe_guest(guest, exchange)` on
that connection. Send `AppGuestUnsubscribeAsk(guest)`, discard any
intervening frames and return `AppGuestUnsubscribedAnswer` to the helper.
Finish with `operator.close_guest_stream(take stream)`. Closing without
unsubscribing also cancels its ticket. Other subscriptions and the guest
grant remain usable.

For a browser handoff selecting a recovered transaction, the issuer can
submit a recipient's action after redemption. Verify the recipient before
each action. Retain the live guest handle, a fresh 16-byte operation ID
and the exact encoded arguments before calling
`browser.issue_guest(guest, operation, args, now_ms, exchange)`.
`AppGuestIssueAsk(guest, operation, args)` returns
`AppRequestAnswer(request)`. Keep the resulting `GuestRequest` with
the issuer. `browser.guest_request_id(issued)` reads its 16-byte stream ID.

`browser.dispatch_guest(issued, now_ms, exchange)` sends
`AppGuestDispatchAsk(guest, request, args)`. It accepts an
`AppResultAnswer` carrying a single Runner `Done` for that stream at
position zero. Inspect its outcome before acknowledging the action.
After a lost issue or dispatch reply, repeat issuance with the same
guest, operation and arguments, then dispatch the same request to recover
the retained receipt. For the same guest subject, the host rejects reuse
of a retained operation with different arguments or a different grant.
Use a new operation only for a new action.
The host refuses unrecovered transactions and keeps reader grants and
query calls read-only.

On withdrawal, call `browser.end_guest(guest, exchange)` on the issuing
host. `AppGuestEndAsk(guest)` requires the same owner key and returns
`AppAcceptedAnswer`. Stop forwarding immediately, including when a reply
is lost. Withdrawal, expiry, owner key or site revocation, replacement of
the checked binding and host restart invalidate outstanding codes and
cookies. The host closes in-flight Front exchanges and cancels pending
queries, subscriptions and transactions. The host refuses further
issuance, dispatch and receipt recovery under the withdrawn grant. A late reply cannot
resume delivery. A transaction already committed remains committed.
Other live approvals remain independent.

For private same-pack calls, `places.wire(p, net, reach, SamePack, 65536u64)`
requires both the scoped Places grant and a Net grant for the issued base.
Use only a `Linked` result for this route. Stop on `Public` or refusal.
An owner can call an installed member through the operator connection.

```sh
hirsel call --tenant test --instance notes --member api -- main/double --arg 7
hirsel mcp --tenant test --instance notes --member api --allow main/double
```

The [installed commands](cli.md#selecting-installed-app-permissions) resolve
each entry on the serving member. Permission covers one member, key,
interface and callable identity. Another key for the same entry can have
different application limits. Sharing a key across entries or members
grants no additional access.

For a hosted Place, `AppHostedCaller.install_id` names the installation
that owns the **caller** (A). Supply its physical Place name and current
birth. The host checks both against A, including the attachment when
applications share a Hub. Only A's owner can open this session.

The owner may explicitly approve an exact `AppSelection` on A or on
another installation B on the same host that the same operator owns.
`selection.scope.install_id` names the **target**. For example, a Place born
under A can use one approved entry in B without gaining access to B's other
offers. A paired caller remains limited to its paired installation.

Hosted callers use the operator API. The CLI refuses `--hosted-caller`.
Only the serving Place can issue and dispatch under its hosted session.

The host checks the caller's revision, birth, activation and serving
generation and the target's current owner, release and exact offer on each use,
including request recovery. Removing the selection or ending the session
withdraws consent. Replacing, retiring or transferring either installation,
replacing the caller or target birth, or cutting over either activation
also stops reuse. A retiring or updating target still answers calls it accepted
until it stops. Calls waiting at takeover can finish as described below.
Transferring the target to another owner cancels those too. A replacement
needs new consent for subsequent calls and cannot recover the old request.
An update that leaves the target member's release unchanged keeps its consent.

For a recovered transaction, keep the same `--request-id` (32 hex digits)
when retrying an interrupted call while the session is live. Before sending
a consent edit, the CLI saves the grant, edit and set IDs, expected revision
and exact selections. After a lost edit reply it replays that edit and
checks the current consent before use. Before issuance it saves the exact
call intent. The original selection and arguments recover the same request
after a lost issue reply. Changing either after issuance conflicts.
Removing and later approving the selection again does not revive that request.

#### Repeating a request on another host

An App that moves within a Fleet, by a planned move or after its host failed, takes
its receipts along in its Store. The same operation ID from the same caller with the
same entry and arguments then returns the first result on the new host and changes
nothing. Another entry or other arguments are refused. The App knows a caller by an
identity that names no host:

| Caller | Identity in a Fleet |
|---|---|
| operator key | the Fleet and the public key |
| account on a host's own socket | the Fleet; every host admits one such account, so these are one operator |
| Place of an App | the Fleet, the App's installation ID and the Place name |
| guest | the Fleet, the App's installation ID and the recipient |
| paired caller | the Fleet, the pairing ID, its kind and its subject |

The Fleet is named by its public key. A host outside a Fleet uses its own Catalog
instance instead, for as long as it stays outside. It can join a Fleet only while it
has opened no App Store, so no receipt changes its caller by joining.

The App keeps a receipt for 60 days and for a caller's latest 256 requests. After
that a repeat is a new request. An unrecovered transaction keeps no receipt, so no
host can tell its repeat from a new call.

A request that the host issued before it used these identities is refused when it is
sent again on that host, because it may have been applied. Read the App's data first.

During an update the serving release answers calls until takeover. At the
switch, the host holds undispatched calls to installed members and created
Places when both releases offer the same permission to the same caller.
This includes a write whose only dispatch the Runner stopped before submission.
A signed-in guest can issue a request while the Place switches. Its intent
stays bound to the original approval. Before delivery the host checks the
full offer and the site again, including its owner, authority and origins.
The call keeps its request ID and deadline in the same bounded queue used for
idle Apps. The host checks consent and the serving offer again before
delivery. If the switch starts over, the old run can answer. A write that
may already have run never follows its replacement.

When a call cannot wait, the host reports “This call was not applied” in
two cases. In both it releases the operation and request together first.

- The App is changing versions, or it cannot run now, and no run of it took this
  request.
- The serving Runner stopped a transaction at the write pause before
  submitting it, and the host witnessed its issuance and only dispatch.

Retry with the same operation ID, issuing a new request against the serving
release with its current approval. If an earlier attempt was sent, the host
says instead that it may have been applied. After an update it also says that
repeating the call cannot read its outcome, so the caller has to read the App.
A lost reply, cancellation,
competing dispatch or restart leaves the original binding in place. A pause on
a later attempt cannot settle an earlier one. A hosted caller receives
`platform.hosted.NotApplied`. `hirsel call --instance` retries by itself
and prints the refusal after four attempts.

These refusals never mean missing permission.

An App that goes idle keeps its consent and refuses no call. The host holds a
call that arrives while the App is Cold or stopping, wakes the App and delivers
the call to the new run. The call's own limit and the bounded queue of sent calls
apply while it waits. A Runner that is stopping answers that it did not run a
call, and the host then holds that call too. A member or Hub that went idle does
not stop calls to the members that need it either. A call whose permission was
withdrawn is refused at once and wakes nothing.

If a run ends without answering a call it was sent, or answers that it does not know the outcome:

- The host sends a query, a compute entry or a recovered transaction to the next run.
  The App's receipt keeps a recovered transaction from applying twice.
- The host reports that any other call may have been applied.

A call that has no answer ten seconds after dispatch, or when its session ends,
ran out of time. The host reports this as a busy refusal, never as missing
permission. A query or compute entry changes no data, so the call is safe to
repeat. Any other call may still have been applied. For a recovered transaction,
send the same request again to read its outcome. For an unrecovered one, read
the App's data first. A hosted caller receives `platform.hosted.Uncertain`.

### Calls from a serving Place

The host opens the caller's session with `AppHostedSessionAsk` and approves the
selection with a consent edit. The standalone CLI lists an installed member's offers with
`call --instance --list`. `call --instance` and `mcp --instance` invoke entries through the
same operator session, consent and dispatch requests.

A serving class child can use its own `places.Seed` in a Process or Packed
execution. It needs no `Places` grant or child class of its own. Approve the
child's Place and birth. The host checks both, the serving generation and the
live session on every call. No operator credentials enter the Place.

```hirsel
fn call_hosted(
    seed: places.Seed,
    operation: Bytes,
    args: Bytes,
) -> Result[runner.Frame, platform.hosted.Error] waits {
    let exchange = scoped fn(take frame: Bytes) -> Option[Bytes] waits {
        places.seed_hosted_exchange(seed, frame)
    }
    let seen = platform.hosted.observe(exchange)?
    let selected = view seen.offers[0]
    let _schema = platform.hosted.schema(selected, exchange)?
    let issued = platform.hosted.issue(operation, selected, args, exchange)?
    platform.hosted.dispatch(issued, exchange)
}
```

This example assumes one approved offer. Choose an offer from the returned list,
encode the arguments using its schema and save the selection, arguments and a
16-byte operation ID before issuance. Repeat an uncertain issuance with that record.
Dispatch performs one exchange and never retries automatically.
`platform.hosted.NotApplied` means the App is changing versions. Issue
again with the same operation ID once the selected offer is available.

A manager can use its existing `places.Places` parameter instead. Bind
`let p = places.restrict(repos, [places.Hosted])` and use
`places.hosted_exchange(p, frame)` inside the closure. This authenticates the
manager's own serving birth. Consent for a child never extends to its manager.

### Publication input

`hirsel inspect ARCHIVE.hpkg --member KEY --offline --json` selects a
unique published configuration and reconstructs its input from the checked closure.
The result's `publication_input` names the publisher, configuration and member.
`payload` is the lowercase hex encoding of the exact Places tree body with
the package selector, ordered grants, projected manifest, lock and files.
`tree` is the domain-separated review digest. The launcher seals the raw
payload separately. `assets` maps each named root to relative file names
and hex contents, including empty roots. `asset_generation` is the reviewed
generation in hex or null. Inspection conveys no permission to publish.

### Attach a signed publication to a running Hub

The installation owner can review a signed release with one published
member against an existing manager. The release must declare the same
Published class and the same recovered transaction the owner selects on
the running manager. The transaction is the application's own interface
for accepting work. The CLI has no generic manager RPC.

Use `hirsel call --instance site --tenant test --member hub --list` to
identify the operation. The operator API binds the manager's exact offer
to the attachment, together with the manager alias, a fresh nonempty child
key and the action. Review the existing manager's revision,
birth, activation, Store, class policy and ceiling, the selected operation,
the child release, tree, assets and permissions. This saves no new roots,
service recipes, sites or manager grants. Each child starts a separate
installation with its own publisher, version floor and empty consent.

A saved intent awaiting the manager returns `AwaitManager` with exit 75.
Use the manager's reviewed interface to submit the checked publication
input, the original 16-byte `result.distribution.operation`, the 32-byte
`result.revision`, the child key and the installation ID. Only the manager
stages packages and assets, retains the finished handle and calls
`places.publish(p, tree, Installed(revision), intent)`. It can recover
with `places.publication(p, intent)`. On creation it uses the installation
ID as the seed and wakes the child. If publication remains in doubt,
keep the same operation, revision, tree and finished asset handle.
Reuse the saved decision to check settlement. The CLI checks the birth
receipt or committed upgrade against the current child and Store.

An `Installed` result reports the child's identity separately from
`result.endpoint`. A class without an approved front and origin is
`Private`. With a reviewed front, the endpoint is `Unavailable` to the
CLI. Check the live binding separately with the manager. The CLI cannot
resolve that binding from a group name, suffix or installation receipt.

For `update --instance notes`, use the same manager and key with
`site,01,upgrade,empty` for an upgrade with no held entries, or explicitly
choose `release` or `cancel` for all held entries. The manager uses the
reviewed predecessor and activation, the same operation and those fates.
For `site,01,retire` supply the exact current release and bindings. The
manager removes the reviewed birth under the existing class disposition.
