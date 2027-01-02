# TypeScript client runtime

Run `hirsel sdk ts .` to generate browser and Node ES modules and their TypeScript
declarations. The default `sdk/main/` bindings import the sibling `sdk/client/`.
Copy or serve both directories together.

```ts
import {Client} from './sdk/client/live.js';
import {MemoryStorage} from './sdk/client/memory.js';
import {bind, identity, kind, want} from './sdk/main/entries.js';

const client = await Client.open({
  url: 'wss://example.test/hirsel',
  wants: want,
  kinds: kind,
  identity,
  storage: new MemoryStorage(),
});
await client.whenReady();
const api = bind(client);
const stop = client.observe(unit => console.log(unit));
```

`client/kernel.js` contains the client step and the generated protocol.
`client/live.js` runs a session with WebSocket and clock drivers. Use
`client/durable-browser.js` for IndexedDB and Web Locks, or
`client/node.js` for a private local state directory. Processes
sharing a Node state directory must share a PID namespace.

For latency tests, pass the factory returned by `delayingSocketForTest` as
the `socket` option of `Client.open` or `openPlace`.

```ts
import {delayingSocketForTest} from './sdk/client/testing.js';

const socket = delayingSocketForTest({sendMs: 40, receiveMs: 80});
```

Each delay defaults to zero and accepts a fixed number of milliseconds or
a function of the outbound bytes or inbound payload. The factory uses the
platform WebSocket by default. Supply `createSocket` for a scripted peer or
`clock` to control its timers from a test. Frames keep their order in each
direction, and the client's deadline still runs while the socket holds a reply.

Custom storage drivers hold the installation lock across directory changes and
implement `patch(scope, streams)` as one atomic update of the supplied lease
records. Return false if the installation generation or record ownership has
changed. Commit the pending position before sending it and its successor before
resolving the call. Browser storage uses IndexedDB version 3. Opening a
database of any other version rejects with `StorageVersion` and changes nothing.
`eraseBrowserStorage()` deletes it, with its pending work, only when the host calls it.

Use a stable credential to recover work after a disconnect. The driver
supplies the credential for the WebSocket upgrade and refreshes it once after a credential
refusal. A principal change clears the previous principal's images. Pending
work can recover only under its original principal.

Subscribe to read committed content. The session stream delivers Batch, Gap,
Ended and Room units. Add `client/signals.js` if an application wants
to preview pending changes. The [subscription example](tests/subscription-cache.ts)
shows how to read a committed row and project an edit while a call is pending.

A Room subscription samples each peer's state at a playout delay with
`room.playout(...)` and `room.sample(peer, nowUs)`. A sample is
`{before, after, fraction, pastUs, stale}`. `pastUs` is how far playout runs
past the newest state, for extrapolation, and `stale` marks more than
250,000 µs. [Sampling peer state](../../../docs/spec/sdk.md#sampling-peer-state)
gives the rule. A peer's state is decoded at its first read, so a state replaced
before anyone read it costs no decode. `client.roundTrip` and `room.roundTrip`
give the session's smoothed round trip, its variation and its least sample in
microseconds, and `RoomPlayouts` with `onPeerState` lets a Worker own the link while
the render thread samples ([Link in a Worker](../../../docs/spec/sdk.md#link-in-a-worker)).

## Dynamic bindings

When the Place is only known at runtime, decode its binary Describe v14 once. The generated
`sdk/client/` directory can be installed as `@hirsel/client`. In a browser serving the SDK
directly, import the same exports from `./sdk/client/live.js`.

```ts
import {Client, decodeDescribe, bindDynamic} from '@hirsel/client';
import {MemoryStorage} from '@hirsel/client/memory.js';

const description = decodeDescribe(bytes);
const client = await Client.open({...description, url, storage: new MemoryStorage()});
const api = bindDynamic(description, client);
const view = api.subscribe('board/cards', undefined);
const outcome = await api.call('board/move', move);
view.unsubscribe();
await client.close();
```

`decodeDescribe` expects one complete `Uint8Array` and throws `Malformed` on invalid wire data.
It returns the client options `identity`, `wants`, `kinds` and `stubs`, plus `revision`, `tables`,
`bindings`, `hooks`, `hostEntries` and optional `sizing`. Each stub has its canonical export
`key`, argument and result codecs, and the original `want`. Query, event and room slots carry
`disclosed`, ordered `key`, `keyJson` and `row` codecs. Use the stub's key verbatim for
`call(key, args, options?)`, `subscribe(key, args)` (queries and events) or
`room(key, args, handlers?)`. Values are decoded at runtime and typed as `unknown`.
Observe publications and close handles as with generated bindings.

## App permissions

Use `client/app.js` with an authenticated operator channel. Select one binding
from the verified projection for the reviewed member. Keep its exact scope,
including the activation and offer digest. Other bindings with the same key
or identity require their own selection.

```ts
import {selectOffer, callApp} from './sdk/client/app.js';

const {key, interface: iface, identity} = selectOffer(scope.member, offers, reviewed);
const selection = {scope, key, interface: iface, identity};
const result = await callApp(journal, operator, operation, {grant, selection, args});
```

Supply the authenticated grant separately from argument bytes. The operator
accepts the tagged asks and returns the corresponding answer or rejects with
the original refusal, conflict or transport error. Use a distinct 16-byte
caller operation for each intentional call. Journal `begin` must atomically
save the operation and full intent if absent and return the original row
with a null request until issuance succeeds. If the grant, selection or
arguments changed, `callApp` throws `ConflictClass` before contacting the
operator. Journal `issued` must durably
bind the 16-byte Platform request before resolving. Serialize updates per
operation and never replace a binding or treat a failed read as absence.

After a lost reply, reopen the journal and call again with the original
operation and intent. An outstanding issue reconciles with the same operation.
A saved request goes directly to dispatch to recover the original receipt.
If the record is unavailable or authority has expired, preserve uncertainty.
Never substitute a new operation or request to recover.

## Runtime development

The `.ts` sources generate the Node runtime modules and the single minified
browser bundle (`dist/client.js`, `dist/client.js.br`, `dist/client.js.gz`,
`dist/client.js.map`, `dist/client.d.ts`, plus the opt-in `dist/tap.browser.js`
and its `.br`/`.gz` copies). For a source change, install the pinned tools in
`package.json` (`npm ci` or `npm install`), run `node emit-runtime.mjs`, and
regenerate the embedded Hirsel modules with `node emit-web.mjs`. This also
writes the Compute codec and declarations in
`compiler/hirsel-guest-eval/sdk_compute_codec.hirsel` from the shared part
of `protocol/codec.js` and `protocol/codec.d.ts`. Regenerate the
shared protocol with `hirsel sdk ts-protocol --output protocol` from the
matching toolchain.

The [client contract](../../../docs/spec/CLIENT-SPEC.md) defines the protocol.
[Generated bindings](../../../docs/spec/sdk.md) describes the application API.
