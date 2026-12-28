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

Here is the complete composition for an HTTP-only counter package.

```hirsel unbuilt
pub fn compose() -> app.App {
    let counter = app.place("counter", "services/counter")
    app.new("counts", [
        app.host(counter, app.Process),
        http.publish(http.site("counter.example", counter)),
    ])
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

Use the [existing HTTP bindings and handler contexts](http.md#3-runner-bindings).

1. A direct binding maps one request to one eligible entry. Use Read for a query
   or compute, Subscribe for a query over SSE, and Stream or Keyed for a recovered
   transaction. Reject incompatible bindings before activation.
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

`app.hirsel` stays optional. A standalone deployment supplies the same explicit
bindings and ceilings as a composed one. Both use the same checked plan. Starting
a Place never reserves a public name on its own. An App moves as one unit.

| Owner | Decision |
| --- | --- |
| Program or Place author | Code, startup, requested capabilities, listeners, handler bindings, exported operations and application authorization. |
| App author | Single-host members, dependency wiring, asset inputs, configuration, ceilings, creation and management rights, and requested publications. |
| Operator and host | Bind names within delegated authority, validate resource limits, route, wake, meter, fence generations and revoke grants. |
| Userspace | Product roles, sessions, invitations, pairing, multi-host topology, scheduling across hosts, sharding and worker pools. |

Keep `app.endpoint` and `app.program_endpoint` as typed references for wiring.
Keep private inputs, fixed addresses, runnable programs, TURN and service
dependencies. A Runner reference names a typed interface. Wire carries calls.
These do not require two public listeners. Permission offers describe the
operations a consumer may request. They confer no consent.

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

The deployment plan needs only the target member or configuration, the selected
interface, the external address and the wake setting for a publication. Bind
the selection to the package's actual offer. Reject an unknown interface, a
protocol mismatch or a request beyond the deployment ceiling. A package update
that drops the interface cannot redirect the binding to another interface.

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

A configuration sets ceilings, including which destinations and protocols can be
published. When an App supplies only a configuration, the installed package
provides the actual interface. Validate it when the version becomes available.
A holder with exposure rights can use `places.expose` for a specific created
instance (a birth) within those ceilings. Keep creation, version publication,
exposure, granting and ending access separate.
Default to private. Resolve a request only against a live publication for that
birth and activation. An address cannot create a missing Place.

Front resolves the destination, enforces bounds and the wake decision, and
hands traffic to the selected Place's ordinary HTTP and Wire serving paths.
Keep the generation, grant and connection lifetime attached through delivery.
Do not implement another Wire interpreter in Front or require a managing Place
to relay the traffic. Packed and process execution obey the same contract.

- Reserve bounded capacity before wake. If waking is disallowed or fails, return
  unavailable within the request deadline. Revalidate the publication, activation
  and authority after wake. Release reservations on failure and cancellation.
- A repeated identical exposure resolves to the same live binding. Reject a
  conflicting claim. Ending or replacing a publication fences old admissions,
  including delayed replies. An upgrade cannot silently widen a live grant.
- A created Place can serve normal HTTP, immutable assets, SSE and Wire on the
  same terms as a static Place. Live queries continue after the first image.
  Rooms, recovered calls, resume, backpressure and permission-filtered discovery
  use the [Runner protocol](../../core/programs/runner/RUNNER-SPEC.md).
  The same capability and resource ceilings apply throughout.

## Who can call

Application code verifies credentials and chooses a Caller or refuses. Keep
local binding and optional delegated decisions through an explicitly granted
reference to an admission operation. Remove the role names `ByHub` and
`ChildManaged` and the derived `BySurface` selection. The managing program carries no implicit
authority. No callback is required for a public file or an explicitly anonymous
operation. A refused, expired or unavailable decision never becomes anonymous.

The runtime enforces the intersection of offered operations, publication and
grant rights, and the application's decision. A delegate cannot widen the
package's authority. Carry approved identity and scope as trusted runtime data.
Never derive them from caller-supplied forwarding headers. Preserve separate
operator and hosted callers, reserved issuers and bounded session lifetimes.

- **Recovery.** Use a stable, verified Caller for retries. Fresh anonymous
  identities cannot recover across requests. Keep Stream position and digest
  checks and the application claim for Keyed HTTP. Identical business input
  alone never deduplicates two calls. There is no general cross-protocol
  deduplication promise. Unrecovered writes stay send-once with an unknown
  outcome on lost reply. Never downgrade a recovered call.
- **Revocation.** Recheck before dispatch and release, including queued output.
  Renewal cannot expand access. Revoke the grant instance across active
  transports, stop future delivery and close affected streams. Confirm end
  only after affected owners acknowledge or are fenced. A committed effect
  remains committed even when its reply is withheld.
- **Origin.** Use the [HTTP and WebSocket origin rules](http.md#websocket-origin-policy)
  at the transport boundary. A native client can omit Origin where permitted.
  Enforce configured checks on a supplied Origin. Absence proves no identity.
  Wire never authenticates from ambient cookies. Ordinary HTTP cookies, login,
  CORS decisions and request forgery protections belong to the serving code.

## Remove the displaced paths

Delete the following with their callers, facts, generated codecs, tests,
settings, SDK branches, examples and obsolete documentation.

- `app.policy` and its compiler, plan, archive, review and deploy plumbing.
- The browser-specific `app.surface` declaration, `WireOnly` and `BrowserAssets`
  split, `BrowserSite`, site tokens, `/hirsel/handoff` and `__Host-hirsel`.
  Keep ordinary asset staging, HTTP responses, preflight and isolated origins.
- `AppGuest`, guest recipients, handoff, sessions, watch, read and write RPCs,
  operator proxying, and guest-only state. Compiler guest evaluation is unrelated.
- `AppPairing`, `AppPeer`, `Device`, `HubService`, `PairedCaller`, their proofs,
  catalog rows and wake queues. Keep operator enrollment, generic permissions,
  hosted exchange, consent, expiry and revocation.
- The limited created-Place relay and its independent frame dispatch. Preserve
  bounded transport forwarding and publication fencing.

Retire persistent catalog data through Store schema evolution. Old role grants
confer no new rights. Never reinterpret a retired tag, discard an unrelated
Store, or leave a second protocol, dual reader or compatibility switch.

## Observable behavior

Exercise the counter through the real host, first as a packaged Place and then
as a created Place. Check the same externally visible results.

- Serve the file, read zero, subscribe, add one and lose the reply after commit.
  Retry with the same identity, observe the original result and a value of one.
  Check the live delta, a room exchange and resume after reconnect. A conflicting
  digest must never cause another increment.
- Connect with a permitted native credential and no Origin. Reject an unapproved
  Origin, an unoffered operation, an expired grant and an attempt to reach the
  private prefix through another alias.
- While asleep, verify both no-wake refusal and permitted wake. End access while
  a reply and a stream update are pending. After confirmation neither escapes.
  Replace the activation during admission and verify the old decision is unusable.
- Publish HTTP alone and verify Wire stays closed. Connect a private consumer
  without a public site. Change only the host alias and verify the same Store
  and operation identities. A second isolated origin must not resolve the first
  Place's private assets or session.
