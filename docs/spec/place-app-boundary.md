# Place behavior and App publication

**Design proposal.** This describes the target contract. [App composition](app.md)
describes the current implementation, including the restricted relay for created Places.

A Place defines what it does. An App can connect it to other programs and request
an address for it. The host decides whether it can bind that address and enforces
the resources and authority granted to the deployment. Publishing an address
grants no right to invoke an operation.

## A counter exposed two ways

Consider a counter with a query for its value, a recovered transaction to add a
number, and a private maintenance operation. Its author chooses these interfaces.

| Request | What the Place does |
| --- | --- |
| `GET /` | Serve a file from a granted directory. No Runner session. |
| `GET /api/value` | Read the query through an HTTP binding. |
| `POST /api/add` | Verify the request and its retry identity, then call the registered transaction. |
| Wire subscription | Subscribe to that same query and receive changes. |
| Wire call | Call that same transaction under Wire recovery rules. |

The author can ship only HTTP, only Wire, both or neither. There is no inferred
URL or public Wire slot for the maintenance operation. A CLI can use the two
offered operations over Wire without any application HTTP routes.

Here is the complete composition for an HTTP-only counter package named `local/counts`.

```hirsel unbuilt
pub fn compose() -> List[app.Decl] {
    let counter = app.program("counter", "services/counter")
    [
        app.host(counter),
        http.publish(http.site("counter.example", counter)),
    ]
}
```

Changing the host name leaves the Place's operation identities and Store alone.
Changing the HTTP binding is a Place release change. Moving the code to a
different directory need not change the stable member key `counter`.

## What an entry means

- A startup function boots a program or Place. Packaging may select the function.
  `app.entry` selects a runnable program. Neither creates a request handler.
- A Runner entry is a typed operation in the Place's registry. Its kind determines
  caller context, effects, and recovery. A computation has no implied durability.
  Trigger-only operations stay internal. Registration alone grants no public access.
- An HTTP route dispatches an HTTP method and path inside the Place. It can use
  an entry, several operations, or none. A Wire client addresses offered operations
  directly and needs no matching HTTP route.

Packaged Places already own routes through `PlaceHttp`, `HttpBinding` and
`HttpHandlerRoute`. Apply the [same HTTP contracts](http.md#3-runner-bindings)
to created Places. Parse enough of the request to select the route before
performing its binding. A generic HTTP binding sees the Authorization value.
A Keyed claim can inspect explicitly selected fields and a bounded body.
The application handles cookie sessions in its own HTTP code.

1. A direct binding maps one request to one eligible entry. Use Read for a query
   or compute, Subscribe for a query or event over SSE, and Stream or Keyed for
   a recovered transaction. Room and Granted have no direct HTTP binding.
   Reject incompatible bindings before activation.
2. A managed handler can implement a webhook or aggregate reads. Its scoped
   context can use only declared operations under the live grant. Several calls
   do not form one transaction. Put an atomic change in one transaction body.
3. Raw handlers and asset fallbacks own ordinary HTTP, including uploads and
   streaming. They receive only the capabilities supplied to them. They acquire
   neither managed Store write access nor an implicit authenticated Caller.

Runner alone dispatches managed writes. Reuse its preparation, limits, receipts
and reply ordering. No self-HTTP call, generated REST facade or second entry
registry is needed. A stream or datagram listener retains its own protocol and
delivery semantics.

## Where composition ends

A standalone Place needs no `app.hirsel`. For direct deploy the operator
supplies public bindings and limits as deployment inputs. Check these under
the same publication rules as a composed site. Without a binding the Place
stays private. Code alone cannot claim a public name.

An App is a pure description. It runs no callbacks, sees no requests and
moves as one unit. The host checks it and supplies the declared capabilities.

| Owner | Decision |
| --- | --- |
| Program or Place author | Code, startup, requested capabilities, listeners, handler bindings, exported operations and application authorization. |
| App author | Single-host members, dependency wiring, asset inputs, configuration, ceilings, creation and management rights, and requested publications. |
| Operator and host | Bind names within delegated authority, validate resource limits, route, wake, meter, fence generations and revoke grants. |
| Userspace | Product roles, sessions, invitations, pairing, multi-host topology, scheduling across hosts, sharding and worker pools. |

These [composition declarations](app.md#app-1-one-value-in-ordinary-hirsel) remain.

- `app.program` and `app.program_entry` name any program, including a Place.
  `app.host(program)` runs a service in a process. Only created Places have
  a choice of rooms. SDK outputs, assets, memory and capability ceilings
  remain composition facts.
- `app.endpoint`, `app.fixed` and `app.expose` describe the provider.
  `app.connect` takes an `app.EndpointTarget` or `app.SiteTarget`. Services
  receive arguments and commands receive environment variables.
  A created Place cannot declare a connection.
- `app.create`, `app.manage` and `app.publish` declare ceilings on the `Places`
  handle the host gives a holder. The holder exercises that capability at
  runtime. A permission offer describes what a consumer can request. Only
  an actual grant authorizes the operation.

Three decisions remain independent.

1. **Register** behavior once in the package. Derive offered operations and
   HTTP bindings from Runner registration, `Describe` and the selected startup
   plan. Reuse its HTTP and Wire metadata. Do not require a second author-written
   list of routes or entries.
2. **Connect** a consumer to an endpoint or grant a typed reference. Neither
   an internal connection nor an operation offer claims a public address.
3. **Publish** an existing endpoint or site under an authorized name. Keep
   transport-specific address claims such as `http.publish`. A publication
   selects a target, an address and permitted wake behavior. `app.publish`
   grants authority to publish **code versions** for a configuration. It does
   not expose a running instance.

### Address selection

Keep `http.site`, `http.publish`, `http.site_path` and `http.private_path`.
One site claim supplies a target and address. The selected package's
`PlaceConfig.http` and `PlaceConfig.wire` determine what it can serve.
An ordinary HTTP claim selects HTTP alone. Wire requires an explicit selection
on the site, alone or alongside HTTP. Record the selection in the checked
plan, including for a standalone deployment. Reject an empty selection, a
protocol mismatch or an excess over the ceiling. An update cannot silently
add Wire to an existing HTTP-only publication.

For HTTP the host selects the site and longest matching path prefix on a segment
boundary. Preserve the request path and query for the Place. A prefix claim
selects a backend, never an operation. Reject conflicting claims. A private
prefix stays unreachable through aliases and alternative Place paths. A missing
route, denied upgrade or failed admission cannot fall through to a different
backend. A shared listener can carry HTTP and Wire only when both are published.
A site must never accidentally expose a Wire upgrade or its manifest through a
catch-all HTTP binding. Give independently controlled content distinct origins.
A path prefix cannot isolate two tenants on the same origin.

## Created Places use the same serving code

A configuration bounds the allowed suffix, protocols, wake behavior and
resources. For a configuration supplied without code, check the installed
version's actual listeners before exposure. Use one isolated TLS origin
`<birth>.<suffix>` for both protocols. A created Place cannot be reached at
`/place/<birth>/` on a shared site. The isolated origin cannot route to a
sibling or to the creator through a reserved path.

The following describes the target operations, without prescribing syntax.

- **Expose.** A holder with exposure rights calls `places.expose` with the
  birth, expected generation, selected protocols and wake choice. The host
  derives the address within the reserved suffix. Store wake on this publication,
  bounded by the configuration. The result is a route handle. Identical retries
  resolve to the same live binding. Reject conflicting claims. A lookup through
  `places.endpoint` grants no control and never creates a missing Place.
- **Serve.** Front checks TLS authority, protocol and publication, reserves
  bounded capacity and applies the wake rule. Recheck birth, incarnation,
  activation, release and publication generation after wake and before handoff.
  Hand the connection or request to Runner's normal `serve_sockets` and
  `PlaceHttp` paths. Keep the publication fence through delivery. The host
  neither interprets Wire frames nor calls a managing Place per request.
- **Drain.** Stop new admissions to an old publication when its activation
  changes. Wait only within the request deadline for a new authorized binding.
  If service is unavailable, including a sleeping target with wake disabled,
  return HTTP 503 with `Retry-After` before upgrade. Release reservations on
  cancellation or failure. Never serve stale content.
- **End.** `places.end(route, operation_id)` withdraws the entire publication.
  Fence pending handoffs, close its connections and stop further output.
  A repeated operation is idempotent. `places.status` reports confirmation
  only after every affected owner acknowledges or is fenced. A stale handle
  cannot withdraw a replacement.

Packed and process execution share this contract. The current relay already
delivers live view changes. Preserve that behavior through the native
[Runner protocol](../../core/programs/runner/RUNNER-SPEC.md), alongside rooms,
recovered transactions, resume, backpressure and scoped discovery.

## Who can call

The Place verifies credentials and chooses a Caller or refuses. A public file
needs no Caller. A named operation may allow an anonymous session. A denied,
expired or unavailable binding never falls back to anonymous. Runner checks
the operation, granted scope, deadline and budget. Forwarded identity headers
confer no authority.

**The host has no per-user admission callback.** A published Place may wake
before it rejects a credential. Use bounded wake and connection budgets.
A creator may issue credentials the Place verifies, but cannot force untrusted
code to check them. If access must be checked before wake or independently of
the target, keep the target private and publish a trusted userspace service
that calls it through scoped references. Direct publication makes this extra
hop unnecessary when the target owns its access decisions.

- **Identity.** Reserve issuer 0 for internal use, 1 for anonymous sessions
  and 2 for the host's permission projection. Apply one reserved-issuer check
  to every application-supplied named Caller, including Wire and Keyed claims.
  Move any application examples or binders using these values to application
  issuers. Keep the host's existing projected identities stable. Never relabel
  an existing receipt as belonging to another principal.
- **Recovery.** Use a stable, verified Caller for retries. Fresh anonymous
  identities cannot recover across requests. Keep Stream position and digest
  checks and the application claim for Keyed HTTP. Identical business input
  alone never deduplicates two calls. There is no general cross-protocol
  deduplication promise. Unrecovered writes stay send-once with an unknown
  outcome on lost reply. Never downgrade a recovered call or report an
  uncertain outcome as proof that no effect occurred.
- **Revocation.** The Place uses Runner's watched binding and stream guards
  for per-session revocation. Check expiry and revocation before dispatch and
  at output release, including queued frames and SSE. Do not release more
  output after revocation. Bytes already sent cannot be recalled. A committed
  effect remains committed even when its reply is withheld.
- **Origin.** Use the [HTTP and WebSocket origin rules](http.md#websocket-origin-policy)
  at the transport boundary. A native client can omit Origin where permitted.
  Enforce configured checks on a supplied Origin. Absence proves no identity.
  Wire never authenticates from ambient cookies. Ordinary HTTP cookies, login,
  CORS decisions and request forgery protections belong to the serving code.

## Remove the displaced paths

Remove the following in one cutover, including callers, compiler checks,
archives, generated codecs, Fleet forwarding, SDK branches, settings and tests.

- `app.policy`, `app.surface`, `Serving`, `SurfaceOrigin`, and the
  `WireOnly | BrowserAssets` split in `places.Surface` and `ClassFront`.
- `places.Admission` including `ByHub`, `ChildManaged`, `Declared`, the class
  selector `BySurface`, `FrontConsult`, `WireDecision`, `on_front_policy` and
  consult renewal. Remove publication-specific `places.grant` and the grant
  selection argument of `places.end`. Keep scoped Place references, operator
  grants, expiry and ordinary Runner binding watches.
- The second Wire interpreter in `FrontRelay` and its restricted opening
  and delivery paths. Keep shared forwarding, private links, budgets and fences.
- `BrowserSite`, `AppSite`, owner site and handoff requests and replies,
  `BrowserAsset`, `BrowserHandoff`, browser messages and tokens,
  `/hirsel/handoff`, `__Host-hirsel` and `host.browser_handoff_ms`. Keep
  transport preflight, immutable asset staging and origin isolation.
- `AppGuest`, `AppRecipient`, `guest_identity`, guest RPCs, guest delivery kinds,
  `SubscribePermission`, `PlacePermissionFrame` and `host.guest_max_ms`.
  Preserve native live views and generic permission invocation.
- `AppPairing`, `AppPeer`, `Device`, `HubService`, `PairedCaller`, their proofs,
  `AppWake`, pairing queues and `platform.app_pairings`. Keep machine
  enrollment and compiler sandbox guest evaluation.

Move the operator session and consent functions from the browser module to
the operator client. Move `InstallChanged`, `app_revoked` and `app_drop_grants`
out of pairing. Preserve `DirectCaller`, `HostedCaller`, `platform.hosted` and
revocation on install change.

Retire archive tags 19 and 34 and mark removed protocol ordinals. Use Store
schema evolution to invalidate old exposures and retire affected grants and
pairings before decoding retained rows with the new schema. Preserve unrelated
rows and application Stores. A removed variant marker alone cannot convert a
live row. Do not retain a second reader or serving protocol.

Update consumers directly. At implementation, fold these rules into the App,
launch, HTTP and Runner specifications and remove this proposal.

## Observable behavior

Exercise the counter with both protocols through the real host, first as a
packaged Place and then as a created Place. Include a room for the connection
test. Check the same externally visible results.

- Serve the file, read zero, subscribe, add one and lose the reply after commit.
  Retry on the same protocol with the same Caller, retry key and input.
  Observe the original result and a value of one. Repeat for the other protocol
  with an independent counter.
  Check the live delta, a room exchange and resume after reconnect. A conflicting
  digest must never cause another increment.
- Connect with a permitted native credential and no Origin. Reject an unapproved
  Origin, an unoffered operation, an expired grant and an attempt to reach the
  private prefix through another alias. Exercise every issuer byte through both
  a Wire binder and a Keyed claim. Verify refusal of 0, 1 and 2 while a genuine
  host permission still works.
- While asleep, verify both no-wake refusal and permitted wake. End access while
  a reply and a stream update are pending. After confirmation neither escapes.
  Replace the activation during admission and verify the old decision is unusable.
- Publish HTTP alone and verify Wire stays closed. Connect a private consumer
  without a public site. Change only the host alias and verify the same Store
  and operation identities. A second isolated origin must not resolve the first
  Place's private assets or session.
- Open a catalog containing retired and surviving rows. Check that the old
  publication is closed and an unrelated hosted caller still recovers its
  receipt. Changing the installation must still revoke its outstanding grant.
