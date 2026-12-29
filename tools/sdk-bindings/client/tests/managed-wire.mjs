import assert from 'node:assert/strict';
import {join} from 'node:path';
import {after, test} from 'node:test';
import {loadRuntime} from '../../../../core/programs/runner/tests/client.mjs';
import {Frame} from '../protocol/frame.js';
import './runner-frame-contract.mjs';
import './sdk-http-laws.mjs';

const sdk = await loadRuntime();
after(sdk.dispose);
const bytes = (...values) => Uint8Array.of(...values);
const none = {tag: 'None'};
const edit = {identity: bytes(11), args_fp: 7n, result_fp: 8n, recovery: {tag: 'Some', value: {tag: 'Recovered'}}};
const read = {...edit, identity: bytes(12), recovery: none};
const alice = {issuer: 2, subject: bytes(1, 1)};
const bob = {issuer: 2, subject: bytes(2, 1)};
const restored = {issuer: 2, subject: bytes(1, 2)};
const tick = () => new Promise(resolve => setImmediate(resolve));
async function drain() { for (let i = 0; i < 8; ++i) await tick(); }

const editOther = {...edit, identity: bytes(13)};
const readOther = {...read, identity: bytes(14)};

async function tab(t, storage, managed = true, wants = [edit, read], options = {}) {
  const links = [], units = [];
  const client = await sdk.Client.open({
    managed, url: 'wss://service.invalid/', storage, wants,
    kinds: wants.map(want => want.recovery.tag === 'Some' ? 'transact' : 'query'),
    stubs: wants.map((_, slot) => ({key: ['add', 'read', 'subtract', 'summary'][slot], argsMax: 4096n, replyMax: 8192n, args: {decode: raw => raw}})),
    ...options,
    onPublication: unit => units.push(unit),
    socket(_url, protocols) {
      const sent = [];
      const link = {sent, protocols, close() {}, bufferedAmount: 0,
        send(raw) {
          const frame = Frame.decode(raw);
          sent.push(frame);
          if (frame.tag === 'QueueResume') {
            const {stream, epoch, settled} = frame.value;
            link.emit({tag: 'QueueReady', values: [stream, epoch, {tag: 'Owned', values: [BigInt(link.claims().length), settled, link.prefix ?? settled]}]});
          }
        },
        emit(frame) { link.onmessage({data: Frame.encode(frame)}); },
        async welcome(caller, suffix = [2, 1], release = 3, positions = 64, budget = 65536, frame = 65536) {
          const credit = BigInt(Math.min(budget + 128, frame - 12));
          const prefix = Frame.encode({tag: 'Welcome', values: [caller, 9n,
            {calls: 64n, byte_count: credit, share_calls: 64, share_bytes: credit}, frame, BigInt(budget),
            new Uint8Array(32).fill(release), 'test', 4096n, 123456n, 864000000n, {hi: 1n, lo: 4n}, 0,
            {item_bytes: Number(credit), positions, retained_bytes: credit}]});
          link.onmessage({data: managed ? Uint8Array.from([...prefix, ...suffix]) : prefix});
          for (const _ of sent[0].values[0]) link.emit({tag: 'Placed', value: {tag: 'Ready', value: 0}});
          await drain();
        },
        batch(version, groups, replies = []) {
          link.emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, groups, [], [], replies, none, none]});
        },
        image(value) {
          const id = sent.findLast(frame => frame.tag === 'Subscribe').values[0];
          link.batch(1n, [{tag: 'Complete', values: [id, bytes(value), [], []]}]);
        },
        calls() { return sent.filter(f => f.tag === 'Call').flatMap(f => f.values[0].map(start => start.values[1])); },
        claims() { return sent.filter(f => f.tag === 'QueueResume').map(f => f.value); },
        answer(index, value) {
          const {epoch, handle, position} = link.calls()[index];
          link.batch(BigInt(index + 2), [], [{epoch, handle, position, send_id: BigInt(index),
            result: {tag: 'Decided', value: {tag: 'Returned', value: bytes(value)}}}]);
        },
      };
      links.push(link);
      queueMicrotask(() => link.onopen());
      return link;
    },
  });
  t.after(() => client.close());
  await t.waitFor(() => assert.ok(links[0]?.sent.length === 1));
  const link = links[0];
  assert.equal(link.protocols[0], managed ? 'hirsel.18' : 'hirsel.17');
  assert.equal(link.sent[0].tag, 'Hello');
  return {client, link, links, units, submit: n => client.call(edit, bytes(n), raw => raw[0])};
}

test('managed requests use the selected entry and the current Place grant before sending', async t => {
  const once = {...edit, identity: bytes(15), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const small = 4096, large = 1 << 20, grant = 200 << 10;
  const stub = argsMax => ({key: 'entry', argsMax: BigInt(argsMax), replyMax: 8192n, args: {decode: raw => raw}});
  const tiny = await tab(t, new sdk.MemoryStorage(), true, [once], {stubs: [stub(small)]});
  assert.equal(tiny.link.sent[0].values[1].byte_count, BigInt(small + 52 + 17 + once.identity.length));
  for (const want of [edit, once]) {
    const {client, link} = await tab(t, new sdk.MemoryStorage(), true, [want, read, editOther],
      {stubs: [stub(large), stub(large), stub(small)]});
    assert.equal(link.sent[0].values[1].byte_count, BigInt(large + 52 + 17 + want.identity.length));
    await link.welcome(alice, [2, 1], 3, 64, grant, 262144);
    for (const [entry, limit] of [[editOther, small], [want, grant]]) {
      const error = {code: 'WindowRefused', head: limit + 1, max: limit};
      await assert.rejects(client.call(entry, new Uint8Array(limit + 1), raw => raw), error);
    }
    assert.throws(() => client.subscribe(read, new Uint8Array(grant + 1)),
      {code: 'WindowRefused', head: grant + 1, max: grant});
    assert.deepEqual(link.calls(), []);
    assert.deepEqual(link.claims(), []);
    assert.equal(client.pending().length, 0);
    client.subscribe(read, new Uint8Array(grant));
    const reply = client.call(want, new Uint8Array(grant).fill(7), raw => raw[0]);
    await t.waitFor(() => assert.equal(link.calls().length, 1));
    assert.equal(link.sent.find(f => f.tag === 'Subscribe').values[2].length, grant);
    const {arg, epoch, handle, position} = link.calls()[0];
    assert.equal(arg.length, grant);
    assert.equal(arg[grant - 1], 7);
    link.batch(1n, [], [{epoch, handle, position, send_id: 0n,
      result: {tag: want === once ? 'OnceDecided' : 'Decided', value: {tag: 'Returned', value: bytes(8)}}}]);
    assert.deepEqual(await reply, {tag: 'Returned', value: 8});
  }
});

test('anonymous held image survives reopen, managed reads require a fresh Complete and end on withdrawal', async t => {
  const storage = new sdk.MemoryStorage();
  const ordinary = await tab(t, storage, false);
  await ordinary.link.welcome({issuer: 1, subject: new Uint8Array(16)});
  ordinary.client.subscribe(read, bytes(4));
  await drain();
  ordinary.link.image(44);
  await drain();
  await ordinary.client.close();
  const control = await tab(t, storage, false);
  const old = control.client.subscribe(read, bytes(4));
  await t.waitFor(() => assert.ok(old.value().tag === 'Ready'));
  assert.deepEqual(old.value(), {tag: 'Ready', value: bytes(44)});
  assert.equal(old.current(), false);
  await control.client.close();

  const {client, link} = await tab(t, storage);
  const query = client.subscribe(read, bytes(4));
  const feed = client.feeds.attach(query, {query: {slots: []}, codec: {}});
  const adapter = sdk.signals(client);
  const signal = adapter.track(query, () => {});
  await drain();
  assert.deepEqual(query.value(), {tag: 'Pending'});
  assert.equal(feed.current().tag, 'Unavailable');
  await link.welcome(alice, [1, 0]);
  assert.equal(signal.value().tag, 'Pending');
  link.image(55);
  await drain();
  assert.deepEqual(signal.value(), {tag: 'Ready', value: bytes(55)});
  assert.equal(feed.current().tag, 'Ready');
  assert.ok(client.kept);
  assert.equal((await client.pin(query, 4096)).tag, 'Unsupported');
  await client.withdraw(query);
  assert.equal(query.value().tag, 'Ended');
  assert.equal(signal.value().tag, 'Ended');
  assert.equal(feed.current().tag, 'Ended');
  link.image(66);
  await drain();
  assert.equal(query.value().tag, 'Ended');
  adapter.close();
});

test('missing fields, anonymous Caller, invalid flags and widened subscribe mode fail closed', async t => {
  for (const [caller, suffix] of [[alice, []], [alice, [2]], [alice, [0, 0]], [alice, [2, 2]],
    [alice, [1, 1]], [{...alice, issuer: 1}, [2, 1]]]) {
    const {client, link, submit} = await tab(t, new sdk.MemoryStorage());
    await link.welcome(caller, suffix);
    assert.equal(client.state, 'Incompatible');
    assert.equal(client.admission, undefined);
    await assert.rejects(submit(3), {code: 'CallDenied'});
    assert.deepEqual(link.sent.map(f => f.tag), ['Hello']);
  }
});

test('a managed open names the explicit frame option it refuses', async () => {
  await assert.rejects(sdk.Client.open({managed: true, frame: Frame, url: 'wss://service.invalid/',
    storage: new sdk.MemoryStorage(), wants: [], kinds: []}),
  {code: 'ManagedFrameGiven', message: /managed open .* remove the `frame` option/});
});

test('a managed query pins the admitted image without rebinding the installation', async t => {
  const storage = new sdk.NodeStorage(join(sdk.dir, 'managed-images'), {codeBytesMax: 4096});
  const code = bytes(1, 2, 3);
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', code));
  const release = [{ref: {name: 'app.js', digest, bytes: code.length}, bytes: code}];
  const {client, link} = await tab(t, storage, true, [edit, read], {offline: {release}});
  const query = client.subscribe(read, bytes(4));
  await link.welcome(alice, [1, 0]);
  await t.waitFor(() => assert.ok(link.sent.some(frame => frame.tag === 'Subscribe')));
  link.image(55);
  await t.waitFor(() => assert.equal(query.value().tag, 'Ready'));
  const pin = await client.pin(query, 4096);
  assert.equal(pin.tag, 'Ready');
  assert.equal((await storage.read()).caller, null);
  const [[key]] = await storage.kept.headers();
  await client.kept.setOffline(alice, 'allow');
  const open = async () => client.kept.open(key, alice, release.map(a => a.ref), await storage.read());
  const saved = await open();
  assert.equal(saved.tag, 'Saved');
  assert.deepEqual(saved.snapshot.value, bytes(55));
  await client.withdraw(query);
  assert.deepEqual(await open(), {tag: 'Refused', reason: 'Revoked'});
});

test('managed admission supports Rooms, events and HTTP with the caller’s fetch policy', async t => {
  const events = {...read, identity: bytes(20)}, room = {...read, identity: bytes(21)};
  const requests = [];
  const {client, link} = await tab(t, new sdk.MemoryStorage(), true, [edit, events, room], {
    kinds: ['transact', 'event', 'room'],
    http: {url: 'https://service.invalid/hirsel', redirect: 'follow', headers: {Authorization: 'Bearer supplied'},
      fetch: async (url, init) => {
        requests.push([url.pathname, init.redirect, init.headers.get('Authorization')]);
        return new Response('ok', {headers: {'Idempotent-Outcome': 'committed'}});
      }},
  });
  await link.welcome(alice);
  const event = client.subscribeEvent(events, bytes(), raw => raw);
  const membership = client.room(room, bytes(), {}, {}, {});
  await t.waitFor(() => assert.equal(link.sent.filter(frame => frame.tag === 'Subscribe').length, 2));
  assert.equal(membership.peers().size, 0);
  const result = await client.callHttp(edit, {path: '/.hirsel/op/update', body: '1'});
  assert.equal(result.tag, 'Returned');
  assert.deepEqual(requests, [['/.hirsel/op/update', 'follow', 'Bearer supplied']]);
  event.unsubscribe();
  membership.leave();
});

test('a fresh call can be allowed independently of prior recovery', async t => {
  const storage = new sdk.MemoryStorage();
  const first = await tab(t, storage);
  await assert.rejects(first.submit(8), {code: 'CallDenied'});
  await assert.rejects(first.client.switchCaller(alice), {code: 'WelcomeRequired'});
  await first.link.welcome(alice);
  const uncertain = first.submit(13);
  await drain();
  assert.equal(first.link.calls().length, 1);
  first.link.onclose({code: 4402});
  assert.deepEqual(await uncertain, {tag: 'LocallyUnknown'});
  const view = await tab(t, storage);
  await view.link.welcome(alice, [1, 0]);
  await assert.rejects(view.submit(14), {code: 'CallDenied'});
  assert.throws(() => view.client.latest({t: 1n, n: 1n}), {code: 'RecoveryDenied'});
  assert.deepEqual(view.client.pending('arguments'), []);
  assert.deepEqual(view.link.claims(), []);
  assert.deepEqual(view.link.calls(), []);
  const fresh = await tab(t, storage);
  await fresh.link.welcome(alice, [2, 0]);
  assert.deepEqual(fresh.client.admission, {mode: 'Call', recovery: false});
  assert.deepEqual(fresh.client.pending(), []);
  assert.throws(() => fresh.client.latest({t: 1n, n: 1n}), {code: 'RecoveryDenied'});
  const next = fresh.submit(15);
  await drain();
  assert.deepEqual(fresh.link.calls().map(c => c.arg), [bytes(15)]);
  assert.notDeepEqual(fresh.link.claims()[0].stream, first.link.claims()[0].stream);
  fresh.link.answer(0, 17);
  assert.deepEqual(await next, {tag: 'Returned', value: 17});
});

test('a recovered call waits for a taken position and is refused where none can come free', async t => {
  const once = {...edit, identity: bytes(15), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  for (const managed of [false, true]) {
    const full = await tab(t, new sdk.MemoryStorage(), managed, [edit, once]);
    await full.link.welcome(alice, [2, 0], 3, 1);
    const calls = [full.submit(21), full.submit(22)];
    await drain();
    assert.deepEqual(full.link.calls().map(call => call.arg), [bytes(21)]);
    full.link.answer(0, 31);
    await t.waitFor(() => assert.equal(full.link.calls().length, 2));
    full.link.answer(1, 32);
    assert.deepEqual(await Promise.all(calls), [31, 32].map(value => ({tag: 'Returned', value})));

    const {client, link, units, submit} = await tab(t, new sdk.MemoryStorage(), managed, [edit, once]);
    await link.welcome(alice, [2, 0], 3, 0);
    const code = {code: 'SavedCallUnavailable'};
    const stored = [submit(41), submit(42)];
    await Promise.all(stored.map(call => assert.rejects(call, code)));
    await assert.rejects(client.call(edit, bytes(43), raw => raw[0], {durable: false}), code);
    await drain();
    assert.deepEqual(link.calls(), []);
    assert.deepEqual(client.pending(), []);
    assert.deepEqual(units.flatMap(unit => unit.fates ?? []).filter(fate => fate.localRefusal).map(({intent, localRefusal}) => [intent, localRefusal]),
      stored.map(({intent}) => [intent, 'SavedCallUnavailable']));
    const later = client.call(once, bytes(44), raw => raw[0]);
    await t.waitFor(() => assert.equal(link.calls().length, 1));
    const {epoch, handle, position, arg} = link.calls()[0];
    link.batch(3n, [], [{epoch, handle, position, send_id: 0n, result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}}]);
    assert.deepEqual(await later, {tag: 'Returned', value: 44});
    assert.equal(client.state, 'Ready');
  }
});

test('only a granted call can be in doubt, and it ends without a retry', async t => {
  const entry = {...read, identity: bytes(16)};
  for (const kind of ['granted', 'compute']) {
    const {client, link, links} = await tab(t, new sdk.MemoryStorage(), true, [entry], {kinds: [kind]});
    await link.welcome(alice);
    const call = client.call(entry, bytes(5), raw => raw[0]);
    const ended = Promise.allSettled([call]);
    await t.waitFor(() => assert.equal(link.calls().length, 1));
    const {stream, p, arg} = link.calls()[0];
    assert.deepEqual(arg, bytes(5));
    link.emit({tag: 'Batch', values: [0n, {tag: 'Holder'}, 0n, [], [{stream, p, outcome: {tag: 'InDoubt'}}], [], [], none, none]});
    if (kind === 'granted') {
      assert.deepEqual(await call, {tag: 'InDoubt'});
      assert.equal(client.state, 'Ready');
    } else await t.waitFor(() => assert.equal(client.state, 'Incompatible'));
    await drain();
    assert.equal(links.flatMap(each => each.calls()).length, 1);
    await client.close();
    await ended;
  }
});

test('only continuous Caller and release recover the original position, request and owner', async t => {
  const storage = new sdk.MemoryStorage();
  const initial = await tab(t, storage);
  await initial.link.welcome(alice);
  const lost = initial.submit(31);
  await drain();
  const [original] = initial.link.calls(), [claim] = initial.link.claims();
  assert.equal(original.position, 0n);
  initial.link.onclose({code: 1006});
  assert.deepEqual(await lost, {tag: 'LocallyUnknown'});
  await initial.client.close();
  for (const [caller, release] of [[restored, 3], [bob, 3], [alice, 4]]) {
    const other = await tab(t, storage);
    assert.deepEqual(other.client.pending('arguments'), []);
    await other.link.welcome(caller, [2, 1], release);
    assert.equal(other.client.state, 'Ready');
    assert.deepEqual(other.client.pending('arguments'), []);
    assert.deepEqual(other.link.claims(), []);
    assert.deepEqual(other.link.calls(), []);
    assert.deepEqual(other.units.flatMap(u => u.fates ?? []), []);
    await assert.rejects(other.client.acknowledge(lost.intent), {code: 'NotRetained'});
  }
  const same = await tab(t, storage);
  assert.deepEqual(same.client.pending('arguments'), []);
  same.link.prefix = {tag: 'Some', value: 0n};
  await same.link.welcome(alice);
  const [again] = same.link.claims(), [replay] = same.link.calls();
  assert.deepEqual(again.stream, claim.stream);
  assert.deepEqual(again.binding, claim.binding);
  assert.ok(again.epoch > claim.epoch);
  assert.deepEqual([replay.position, replay.key, replay.arg], [original.position, original.key, bytes(31)]);
  same.link.answer(0, 32);
  await drain();
  assert.deepEqual(same.client.pending(), []);
  assert.deepEqual(same.units.flatMap(u => u.fates ?? []).map(f => f.intent), [lost.intent]);
});

test('two tabs of one grant lose images, previews and queues without disturbing a third Caller', async t => {
  const storage = new sdk.MemoryStorage();
  const b = await tab(t, storage);
  await b.link.welcome(bob);
  const commit = async n => {
    const result = b.submit(n);
    await drain();
    assert.equal(b.link.calls()[n].position, BigInt(n));
    b.link.answer(n, n + 1);
    assert.deepEqual(await result, {tag: 'Returned', value: n + 1});
  };
  await commit(0);
  const tabs = [];
  for (const n of [41, 42]) {
    const a = await tab(t, storage);
    await a.link.welcome(alice);
    const query = a.client.subscribe(read, bytes());
    const feed = a.client.feeds.attach(query, {query: {slots: []}, codec: {}});
    const adapter = sdk.signals(a.client, {previews: {add: (args, projection) => projection.value(query, args)}});
    const signal = adapter.track(query, () => {});
    await drain();
    a.link.image(9);
    await drain();
    const pending = a.submit(n);
    assert.deepEqual(signal.value(), {tag: 'Ready', value: bytes(n)});
    await drain();
    assert.deepEqual(a.client.pending('arguments').map(p => p.arguments), [bytes(n)]);
    assert.equal(feed.current().intents.length, 1);
    tabs.push({...a, query, feed, signal, pending});
  }
  assert.notDeepEqual(tabs[0].link.claims()[0].stream, tabs[1].link.claims()[0].stream);
  for (const [i, a] of tabs.entries()) {
    a.link.onclose({code: 4402});
    assert.equal(a.query.value().tag, 'Pending');
    assert.equal(a.signal.value().tag, 'Pending');
    assert.notEqual(a.feed.current().tag, 'Ready');
    assert.deepEqual(a.client.pending('arguments'), []);
    assert.deepEqual(await a.pending, {tag: 'LocallyUnknown'});
    await drain();
    assert.equal(a.client.state, 'BindingRevoked');
    await commit(i + 1);
    a.client.reconnect();
    await drain();
    await a.links[1].welcome(restored);
    assert.deepEqual(a.links[1].claims(), []);
    assert.deepEqual(a.client.pending(), []);
    assert.equal(a.signal.value().tag, 'Pending');
  }
  assert.equal(b.links.length, 1);
  assert.equal(b.link.claims().length, 1);
  assert.deepEqual(Object.values((await storage.read()).queue).map(row => row.args[0]).sort(), [41, 42]);
});

test('partial durable prefix recovers only the committed request and retains the unknown suffix', async t => {
  const storage = new sdk.MemoryStorage();
  const writer = await tab(t, storage);
  await writer.link.welcome(alice);
  const a = writer.submit(1), b = writer.submit(2);
  await drain();
  assert.deepEqual(writer.link.calls().map(row => row.position), [0n, 1n]);
  writer.link.onclose({code: 1006});
  assert.deepEqual(await Promise.all([a, b]), [{tag: 'LocallyUnknown'}, {tag: 'LocallyUnknown'}]);
  await writer.client.close();
  const smaller = await tab(t, storage);
  smaller.link.prefix = {tag: 'Some', value: 0n};
  await smaller.link.welcome(alice, [2, 1], 3, 64, 0);
  assert.deepEqual(smaller.link.calls(), []);
  assert.equal(smaller.link.claims().length, 1);
  await smaller.client.close();
  const next = await tab(t, storage, true, undefined, {retain: 'transport-errors'});
  next.link.prefix = {tag: 'Some', value: 0n};
  await next.link.welcome(alice);
  assert.deepEqual(next.link.calls().map(row => row.position), [0n]);
  next.link.answer(0, 7);
  await drain();
  assert.deepEqual(next.link.calls().map(row => row.position), [0n]);
  assert.deepEqual(next.client.pending('arguments').map(p => [p.arguments, p.phase]),
    [[bytes(2), {tag: 'Retained', value: {tag: 'LocallyUnknown'}}]]);
  await next.client.close();
  const owner = await tab(t, storage, true, undefined, {retain: 'transport-errors'});
  await owner.link.welcome(alice);
  assert.deepEqual(owner.link.claims(), []);
  assert.deepEqual(owner.client.pending().map(p => p.phase.tag), ['Retained']);
  await owner.client.acknowledge(b.intent);
  assert.deepEqual(owner.client.pending(), []);
});

test('disk reopen without evidence of a decision never reissues the first position', async t => {
  const dir = join(sdk.dir, 'managed-queue');
  const writer = await tab(t, new sdk.NodeStorage(dir));
  await writer.link.welcome(alice);
  await writer.client.whenReady();
  const sent = writer.submit(89);
  await t.waitFor(() => assert.ok(writer.link.calls().length === 1));
  writer.link.onclose({code: 1006});
  assert.deepEqual(await sent, {tag: 'LocallyUnknown'});
  await writer.client.close();

  const other = await tab(t, new sdk.NodeStorage(dir));
  await other.link.welcome(restored);
  await other.client.whenReady();
  assert.deepEqual(other.client.pending('arguments'), []);
  assert.deepEqual(other.link.claims(), []);
  await other.client.close();

  const original = await tab(t, new sdk.NodeStorage(dir), true, undefined, {retain: 'transport-errors'});
  assert.deepEqual(original.client.pending('arguments'), []);
  await original.link.welcome(alice);
  await t.waitFor(() => assert.ok(original.client.pending()[0]?.phase.tag === 'Retained'));
  assert.equal(original.link.claims().length, 1);
  assert.deepEqual(original.link.calls(), []);
  assert.deepEqual(original.client.pending()[0].phase.value, {tag: 'LocallyUnknown'});
  await original.client.close();
});

test('ordinary rebind never adopts managed work with matching Caller bytes', async t => {
  const storage = new sdk.MemoryStorage();
  const earlier = await tab(t, storage, false);
  await earlier.link.welcome(alice);
  await earlier.client.close();
  const writer = await tab(t, storage);
  await writer.link.welcome(alice);
  const once = writer.client.call(read, bytes(80), raw => raw);
  await drain();
  assert.equal(writer.link.calls().length, 1);
  writer.link.onclose({code: 4402});
  assert.deepEqual(await once, {tag: 'LocallyUnknown'});
  await writer.client.close();
  const ordinary = await tab(t, storage, false);
  await ordinary.link.welcome(alice);
  assert.deepEqual(ordinary.client.pending('arguments'), []);
  assert.deepEqual(ordinary.link.calls(), []);
});

test('managed admission governs both call slots and both views by mode', async t => {
  for (const [mode, recovery] of [[1, 0], [2, 0], [2, 1]]) {
    const {client, link} = await tab(t, new sdk.MemoryStorage(), true, [edit, read, editOther, readOther]);
    // A Ready listener reads the admission its session runs under.
    const atReady = [];
    client.observeState(state => { if (state === 'Ready') atReady.push(client.admission); });
    await link.welcome(alice, [mode, recovery]);
    const granted = {mode: mode === 1 ? 'Subscribe' : 'Call', recovery: recovery === 1};
    assert.deepEqual(atReady, [granted]);
    assert.deepEqual(client.admission, granted);
    for (const want of [read, readOther]) client.subscribe(want, bytes(4));
    await drain();
    assert.deepEqual(link.sent.filter(f => f.tag === 'Subscribe').map(f => f.values[1]), [1, 3]);
    const latest = () => client.latest({t: 1n, n: 1n});
    if (recovery) latest();
    else assert.throws(latest, {code: 'RecoveryDenied'});
    for (const [slot, want] of [[0, edit], [2, editOther]]) {
      const call = client.call(want, bytes(8 + slot), raw => raw[0]);
      if (mode === 1) {
        await assert.rejects(call, {code: 'CallDenied'});
        continue;
      }
      await drain();
      const at = link.calls().length - 1;
      assert.equal(link.calls()[at].slot, slot);
      link.answer(at, 19 + slot);
      assert.deepEqual(await call, {tag: 'Returned', value: 19 + slot});
    }
    await drain();
    assert.equal(link.sent.filter(f => f.tag === 'Latest').length, recovery);
    assert.deepEqual(link.calls().map(call => call.slot), mode === 1 ? [] : [0, 2]);
    if (mode === 1) assert.deepEqual(link.claims(), []);
  }
});

test('independent once queues refill in held order while other heads remain outstanding', async t => {
  const once = {...edit, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  for (const managed of [false, true]) {
    const {client, link} = await tab(t, new sdk.MemoryStorage(), managed, [once]);
    await link.welcome(alice);
    const submit = (queue, value) => client.call(once, bytes(value), raw => raw[0], {queue: String(queue)});
    const keys = Array.from({length: 34}, (_, i) => i);
    const first = keys.map(i => submit(i, i));
    await t.waitFor(() => assert.equal(link.calls().length, keys.length));
    const sent = () => link.calls().map(call => call.arg[0]);
    assert.deepEqual(sent(), keys);
    const refill = [33, 32, 31, 0];
    const second = refill.map(i => submit(i, i + 100));
    await drain();
    assert.deepEqual(sent(), keys);
    const reply = (version, indices) => {
      const calls = link.calls();
      link.batch(version, [], indices.map(i => {
        const {epoch, handle, position, arg} = calls[i];
        return {epoch, handle, position, send_id: BigInt(i), result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}};
      }));
    };
    reply(1n, refill);
    await t.waitFor(() => assert.deepEqual(sent(), [...keys, 100, 131, 132, 133]));
    reply(2n, [...keys.filter(i => !refill.includes(i)), 34, 35, 36, 37]);
    assert.deepEqual(await Promise.all([...first, ...second]),
      [...keys, 133, 132, 131, 100].map(value => ({tag: 'Returned', value})));
    assert.deepEqual(client.pending(), []);
  }
});

test('refill keeps colliding live and retained intents distinct across withdrawal and ack', async t => {
  const storage = new sdk.MemoryStorage();
  const {client, link, submit} = await tab(t, storage, false, [edit], {retain: 'all'});
  await link.welcome(alice);
  const calls = Array.from({length: 65}, (_, i) => submit(i));
  const stop = new AbortController();
  const tail = client.call(edit, bytes(65), raw => raw[0], {signal: stop.signal});
  await t.waitFor(() => assert.equal(link.calls().length, 64));
  const withdrawn = assert.rejects(tail, {name: 'AbortError'});
  stop.abort();
  await withdrawn;
  const pending = () => client.pending('arguments').map(row => row.arguments[0]);
  assert.deepEqual(pending(), calls.map((_, i) => i));
  const failed = {tag: 'Failed', value: {tag: 'Raised', value: 1}};
  link.batch(1n, [], link.calls().map(({epoch, handle, position, arg}, i) => ({
    epoch, handle, position, send_id: BigInt(i),
    result: {tag: 'Decided', value: i === 0 ? failed : {tag: 'Returned', value: arg}},
  })));
  assert.deepEqual(await Promise.all(calls.slice(0, 64)),
    [failed, ...calls.slice(1, 64).map((_, i) => ({tag: 'Returned', value: i + 1}))]);
  assert.deepEqual(pending(), [0, 64]);
  await assert.rejects(client.acknowledge(calls[64].intent), {code: 'NotRetained'});
  await client.acknowledge(calls[0].intent);
  assert.deepEqual(pending(), [64]);
  link.emit({tag: 'Credit', values: [9n, {calls: 65n, byte_count: 131072n, share_calls: 64, share_bytes: 65536n}]});
  await t.waitFor(() => assert.equal(link.calls().length, 65));
  assert.equal(link.calls()[64].position, 64n);
  link.answer(64, 87);
  assert.deepEqual(await calls[64], {tag: 'Returned', value: 87});
  assert.deepEqual(client.pending(), []);
  assert.deepEqual(Object.keys((await storage.read()).queue), []);
});
