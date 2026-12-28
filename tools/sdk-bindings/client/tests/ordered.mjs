import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {after, test} from 'node:test';
import {loadRuntime} from '../../../../core/programs/runner/tests/client.mjs';
import {Frame} from '../protocol/frame.js';

const sdk = await loadRuntime();
after(sdk.dispose);
const {Fifo, KeyTable} = await import(`${sdk.dir}/fifo.js`);
const bytes = (...values) => Uint8Array.of(...values);
const want = {identity: bytes(1), args_fp: 2n, result_fp: 3n, recovery: {tag: 'Some', value: {tag: 'Recovered'}}};

test('intent order survives wraparound, delayed replies, collisions and reinsertion', () => {
  const table = new KeyTable(), expected = new Map();
  const set = (key, value) => { table.set(key, value); expected.set(key, value); };
  const check = () => {
    assert.deepEqual(table.snapshotEntries(), [...expected]);
    assert.deepEqual([...table.values()], [...expected.values()]);
    for (const [key, value] of expected) assert.equal(table.get(key), value);
  };
  for (let i = 0; i < 2048; ++i) {
    const key = i % 7 === 0 ? String(i) : (BigInt(i) << 64n) | BigInt(i % 11);
    set(key, i);
    if (expected.size > 40) {
      const oldest = expected.keys().next().value;
      const remove = i % 200 < 100 ? oldest : key;
      assert.equal(table.take(remove, () => true), undefined);
      assert.equal(table.take(remove), expected.get(remove));
      expected.delete(remove);
      assert.equal(table.has(remove), false);
    }
    if (i % 31 === 0) check();
  }
  for (let i = 0; i < 4097; ++i) set(BigInt(i), i);
  check();
  for (let i = 0; i < 4097; ++i) assert.equal(table.delete(BigInt(i)), expected.delete(BigInt(i)));
  set(1n, 1);
  set(2n, 2);
  set(1n, 3);
  check();
  table.clear();
  expected.clear();
  set(1n, 4);
  check();
});

test('FIFO cancellation preserves the next live item across wraparound and growth', () => {
  const fifo = new Fifo(), live = [];
  for (let i = 0; i < 512; i++) {
    const item = {id: i};
    fifo.add(item);
    live.push(item);
    if (i % 5) {
      const [removed] = live.splice(i % 3 ? 0 : live.length >> 1, 1);
      assert.ok(fifo.delete(removed));
      assert.equal(fifo.delete(removed), false);
      assert.equal(fifo.next(removed), live[0]);
    }
    const rows = [];
    fifo.appendTo(rows);
    assert.deepEqual(rows, live);
    for (let j = 0; j < live.length; j++) assert.equal(fifo.next(live[j]), live[j + 1]);
  }
});

test('memory ledger isolates colliding queues, replacement slots and retained replies', async () => {
  const storage = new sdk.MemoryStorage(), state = sdk.fresh();
  await storage.write(state);
  const lease = await storage.lock('install', true);
  try {
    const ledger = storage[sdk.memoryLedger](state);
    const slots = [];
    for (let i = 0; i < 80; i++) {
      const queue = (BigInt(i) << 64n) | 9n;
      const row = {queue, key: 'same', order: 1n, intent: BigInt(i), caller: null, want, args: bytes(i), at: 1};
      slots.push(ledger.admitOne(row, false));
      row.args.fill(255);
    }
    const snapshot = await storage.read();
    for (let i = 0; i < slots.length; i++) {
      const row = snapshot.queue[sdk.queueKey((BigInt(i) << 64n) | 9n, 1n)];
      assert.equal(row.intent, BigInt(i));
      assert.deepEqual(row.args, bytes(i));
    }
    const target = slots[43], outcome = {tag: 'Returned', value: bytes(7)};
    const delivery = {unit: 0n, index: 0, stream: 's', epoch: 1n, outcome};
    ledger.commitSettleOne(target, delivery, {outcome}, 's', undefined, false);
    ledger.commitSettleOne(slots[0], delivery, undefined, 's', undefined, true);
    ledger.commitSettleOne(slots[1], delivery, undefined, 's', undefined, false);
    outcome.value.fill(255);
    ledger.commitReceiptOne(slots[0]);
    assert.equal(slots[0].live, false);
    assert.equal(slots[0].delivery, undefined);
    assert.deepEqual(slots[1].delivery.outcome.value, bytes(7));
    ledger.commitReceipt(slots.slice(1));
    assert.equal(slots[1].live, false);
    assert.equal(slots[1].delivery, undefined);
    const key = sdk.queueKey(target.queue, target.order);
    const saved = await storage.read();
    assert.deepEqual(Object.keys(saved.queue), [key]);
    assert.deepEqual(saved.queue[key].args, bytes(43));
    assert.deepEqual(saved.queue[key].retained.outcome.value, bytes(7));
    assert.equal(saved.queue[key].delivery, undefined);
    saved.queue[key].retained.outcome.value.fill(23);
    assert.deepEqual((await storage.read()).queue[key].retained.outcome.value, bytes(7));
    await storage.write(saved);
    const replaced = storage[sdk.memoryLedger](state).slot(target.queue, target.order, target);
    assert.deepEqual(replaced.retained.outcome.value, bytes(23));
    assert.equal(ledger.slot(slots[0].queue, 1n, slots[0]), undefined);
    const fresh = {...saved.queue[key], queue: slots.at(-1).queue, intent: 99n, retained: undefined};
    ledger.admitOne(fresh, false);
    assert.equal((await storage.read()).queue[sdk.queueKey(fresh.queue, 1n)].intent, 99n);
  } finally { await lease.release(); }
});

const none = {tag: 'None'};
async function openOrdered(t, wants, credit, settings, clock, storage = new sdk.MemoryStorage(), options = {}) {
  const calls = [], windows = [];
  let emit, handle = 0n;
  const client = await sdk.Client.open({
    ...options, storage, settings, clock, url: 'wss://service.invalid/', wants, kinds: wants.map(() => 'transact'),
    socket() {
      const link = {close() {}, bufferedAmount: 0, send(raw) {
        const frame = Frame.decode(raw);
        if (frame.tag === 'Hello') {
          emit({tag: 'Welcome', values: [{issuer: 1, subject: new Uint8Array(16)}, 1n,
            {calls: BigInt(credit), byte_count: 65536n, share_calls: credit, share_bytes: 65536n}, 65536, 65536n,
            bytes(3), 'test', 1024n, 14000000n, 5184000000n, {hi: 0n, lo: 0n}, 0,
            {item_bytes: 65524, positions: 64, retained_bytes: 65536n}]});
          for (let i = 0; i < wants.length; i++) emit({tag: 'Placed', value: {tag: 'Ready', value: i}});
        } else if (frame.tag === 'Window') {
          windows.push(frame.values[1]);
        } else if (frame.tag === 'QueueResume') {
          const {stream, epoch, settled} = frame.value;
          emit({tag: 'QueueReady', values: [stream, epoch, {tag: 'Owned', values: [++handle, settled, settled]}]});
        } else if (frame.tag === 'Call') {
          for (const {tag, values: [, start]} of frame.values[0]) calls.push({tag, ...start, send_id: BigInt(calls.length)});
        }
      }};
      emit = frame => link.onmessage({data: Frame.encode(frame)});
      queueMicrotask(() => link.onopen());
      return link;
    },
  });
  t.after(() => client.close());
  await client.whenReady();
  return {client, storage, calls, windows, emit};
}

test('settling errors, failures and local refusals returns capacity without acknowledgement', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 2, {'client.queue.intents_max': 1});
  const submit = options => client.call(want, bytes(5), () => ({tag: 'Error'}), options);
  assert.equal((await submit({deadlineMs: 0})).tag, 'Refused');
  for (const outcome of [{tag: 'Returned', value: bytes(5)}, {tag: 'Failed', value: {tag: 'Gone'}}]) {
    const call = submit();
    await t.waitFor(() => assert.equal(calls.length, outcome.tag === 'Returned' ? 1 : 2));
    const {handle, epoch, position, send_id} = calls.at(-1);
    const reply = {handle, epoch, position, send_id, result: {tag: 'Decided', value: outcome}};
    emit({tag: 'Batch', values: [position + 1n, {tag: 'Holder'}, 0n, [], [], [], [reply], none, none]});
    assert.equal((await call).tag, outcome.tag);
    assert.deepEqual(client.pending(), []);
    assert.deepEqual((await storage.read()).queue, {});
    await assert.rejects(client.acknowledge(call.intent), {code: 'NotRetained'});
  }
});

for (const durable of [true, false]) test('per-call durability overrides client default ' + durable, async t => {
  const once = {...want, identity: bytes(2), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [want, once], 8, undefined, undefined, undefined, {durable});
  const submit = (entry, n, options) => client.call(entry, bytes(n), raw => raw[0], options);
  const a = submit(want, 1, durable ? {durable: false} : undefined);
  const b = submit(once, 2, {durable: false});
  await t.waitFor(() => assert.equal(calls.length, 2));
  assert.deepEqual(calls.map(c => c.tag), ['StreamStart', 'LocalStart']);
  assert.deepEqual(client.pending().map(row => row.phase.tag), ['Sent', 'Sent']);
  assert.equal(a.stored, undefined);
  assert.equal(b.stored, undefined);
  assert.deepEqual((await storage.read()).queue, {});
  const [{stream, p}, {id}] = calls;
  assert.equal(p, 0n);
  const outcome = n => ({tag: 'Returned', value: bytes(n)});
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [{stream, p, outcome: outcome(1)}],
    [{id, outcome: outcome(2)}], [], none, none]});
  assert.deepEqual(await Promise.all([a, b]), [1, 2].map(value => ({tag: 'Returned', value})));
  assert.deepEqual(client.pending(), []);
  const c = submit(want, 3, durable ? undefined : {durable: true});
  await t.waitFor(() => assert.equal(calls.length, 3));
  assert.equal(calls[2].tag, 'NumberedStart');
  assert.deepEqual(Object.values((await storage.read()).queue).map(row => row.intent), [c.intent]);
  const {handle, epoch, position, send_id} = calls[2];
  const reply = {handle, epoch, position, send_id, result: {tag: 'Decided', value: outcome(3)}};
  emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], [reply], none, none]});
  assert.deepEqual(await c, {tag: 'Returned', value: 3});
});

test('playout uses the selected history, delay ceiling and stale horizon', async () => {
  const {RoomPlayouts} = await import(`${sdk.dir}/room.js`);
  const config = {tick: n => n, rate: 1000, minDelayUs: 300000};
  const make = options => new RoomPlayouts(raw => raw[0], {...config, ...options});
  assert.throws(() => make({}), RangeError);
  assert.throws(() => make({history: 0, maxDelayUs: 500000}), RangeError);
  for (const history of [2, 70]) {
    const player = make({history, maxDelayUs: 500000});
    for (let i = 0; i < 70; ++i) {
      player.observe(1, bytes(i), i * 1000);
      assert.equal(player.sample(1, i * 1000).before, Math.max(0, i - history + 1));
    }
    assert.equal(player.sample(1, 869000).stale, false);
    assert.equal(player.sample(1, 869001).stale, true);
  }
});

test('a saved request whose form media lost its type or its body is refused as corrupt', async () => {
  const state = sdk.fresh(1n), id = {t: 1n, n: 2n}, lane = sdk.streamHex(id);
  const http = {path: '/.hirsel/op/form', body: 'name=a%2Bb', contentType: 'application/x-www-form-urlencoded'};
  state.directory.push(lane);
  state.streams[lane] = {id, caller: {issuer: 7, subject: Uint8Array.of(65)}, next: 0n, retired: false, minter: 1n, sent: true,
    pending: {p: 0n, intent: 1n, order: 0n, want, args: new Uint8Array(), slot: 0, http, inflight: true, untouched: false, remintsLeft: 1}};
  assert.deepEqual(sdk.decodeState(sdk.encodeState(state)).streams[lane].pending.http, http);
  for (const bad of [{...http, contentType: 'text/plain'}, {path: http.path, contentType: http.contentType}]) {
    state.streams[lane].pending.http = bad;
    assert.throws(() => sdk.decodeState(sdk.encodeState(state)), sdk.CorruptState);
  }
});

test('a saved scalar quota stays intact until acknowledged while another intent sends', async t => {
  const storage = new sdk.MemoryStorage(), state = sdk.fresh(1n);
  const old = {queue: 5n, key: 'payments', order: 0n, intent: 7n, caller: null, want, args: bytes(13), at: Date.now(),
    retained: {outcome: {tag: 'Refused', value: {tag: 'RoomMembershipQuota', value: 8}}, deliveryVersion: 4n}};
  const key = sdk.queueKey(5n, 0n);
  state.queue[key] = structuredClone(old);
  state.queue[sdk.queueKey(5n, 1n)] = {...old, order: 1n, intent: 9n, args: bytes(31), retained: undefined};
  await storage.write(sdk.decodeState(sdk.encodeState(state)));
  const first = await openOrdered(t, [want], 8, undefined, undefined, storage, {retain: 'all'});
  const reason = {tag: 'Retained', value: {tag: 'LocalRefusal', value: 'SavedRefusalSchema'}};
  await t.waitFor(() => assert.deepEqual(first.calls.map(c => c.arg[0]), [31]));
  assert.deepEqual(first.client.pending()[0].phase, reason);
  const {handle, epoch, position, send_id} = first.calls[0];
  const reply = {handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: bytes(42)}}};
  first.emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [reply], none, none]});
  await t.waitFor(() => assert.deepEqual(first.client.pending().map(row => row.phase), [reason]));
  assert.deepEqual((await storage.read()).queue[key], old);
  await first.client.close();
  const second = await openOrdered(t, [want], 8, undefined, undefined, storage, {retain: 'all'});
  assert.deepEqual(second.client.pending().map(row => row.phase), [reason]);
  assert.deepEqual((await storage.read()).queue[key], old);
  await second.client.acknowledge(7n);
  assert.equal((await storage.read()).queue[key], undefined);
  assert.deepEqual(second.calls, []);
});

test('stored count and bytes refill on success but stay charged for a retained error until acknowledgement', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 8,
    {'client.queue.intents_max': 2, 'client.queue.bytes_max': 3}, undefined, undefined, {retain: 'all'});
  const submit = arg => client.call(want, arg, raw => raw[0] === 1 ? {tag: 'Error'} : raw[0]);
  const arg = bytes(1, 2), first = submit(arg);
  arg.fill(99);
  await assert.rejects(submit(bytes(3, 4)), {code: 'CallQueueFull'});
  const second = submit(bytes(5));
  await assert.rejects(submit(bytes()), {code: 'CallQueueFull'});
  await t.waitFor(() => assert.equal(calls.length, 2));
  const reply = ({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}});
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], calls.map(reply), none, none]});
  assert.deepEqual(await first, {tag: 'Returned', value: {tag: 'Error'}});
  assert.deepEqual(await second, {tag: 'Returned', value: 5});
  await assert.rejects(submit(bytes(6, 7)), {code: 'CallQueueFull'});
  assert.deepEqual(Object.values((await storage.read()).queue).map(row => row.intent), [first.intent]);
  const third = submit(bytes(8));
  await client.acknowledge(first.intent);
  const fourth = submit(bytes(9, 10));
  await t.waitFor(() => assert.equal(calls.length, 4));
  assert.deepEqual(calls.map(c => [c.position, ...c.arg]), [[0n, 1, 2], [1n, 5], [2n, 8], [3n, 9, 10]]);
  emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], calls.slice(2).map(reply), none, none]});
  assert.deepEqual(await Promise.all([third, fourth]), [8, 9].map(value => ({tag: 'Returned', value})));
  assert.deepEqual((await storage.read()).queue, {});
});

test('restoring above the safe integer range reports exact capacity and frees exactly the restored bytes', async () => {
  const {initialState, step} = await import(`${sdk.dir}/kernel.js`);
  const limit = BigInt(Number.MAX_SAFE_INTEGER);
  const state = initialState({wants: 1, hasCredentialSource: false}, [], [want], undefined, {bytes: limit, work: 3n});
  const host = value => step(state, {tag: 'Host', value}).refusal;
  assert.deepEqual(host({tag: 'Open', value: {required: [], hard: {bytes: 4096n, work: 64n},
    reserve: {bytes: 64n, work: 1n}}}), none);
  // Seed the aggregate without allocating petabytes of arguments.
  state.stored.admit(Number.MAX_SAFE_INTEGER);
  const queue = new Uint8Array(16), id = new Uint8Array(16);
  step(state, {tag: 'Restore', intent: {intent: id, order: 1n, entry: want, queue,
    arguments: bytes(1, 2), phase: {tag: 'Queued'}}});
  const call = {tag: 'Call', values: [new Uint8Array(16).fill(3), want, bytes(), none, queue]};
  assert.deepEqual(host(call), {tag: 'Some', value: {tag: 'Capacity', value: {
    required: {bytes: limit + 2n, work: 3n}, hard: {bytes: limit, work: 3n}, owed: []}}});
  step(state, {tag: 'Forget', intents: [0n]});
  assert.equal(state.stored.bytes, limit);
  assert.deepEqual(host(call), none);
  step(state, {tag: 'Forget'});
  assert.equal(state.stored.bytes, 0n);
  assert.equal(state.stored.work, 0n);
});

test('interleaved ordered replies advance each durable prefix through its last row', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 64);
  const pending = ['a', 'b', 'a', 'b'].map((queue, i) => client.call(want, bytes(i), raw => raw[0], {queue}));
  await t.waitFor(() => assert.equal(calls.length, 4));
  const replies = calls.sort((a, b) => a.arg[0] - b.arg[0]).map(({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}}));
  assert.deepEqual(replies.map(r => r.position), [0n, 0n, 1n, 1n]);
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], replies, none, none]});
  assert.deepEqual(await Promise.all(pending), [0, 1, 2, 3].map(value => ({tag: 'Returned', value})));
  const saved = await storage.read();
  assert.deepEqual(saved.queue, {});
  assert.deepEqual(Object.values(saved.streams).filter(s => s.ordered).map(s => s.ordered.settled), [1n, 1n]);
});

test('a numbered successor requests credit as soon as the last busy scan word reopens', async t => {
  const once = {...want, identity: bytes(2), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, windows, emit} = await openOrdered(t, [once, want], 33);
  const pending = Array.from({length: 33}, (_, i) => client.call(once, bytes(i), raw => raw[0], {queue: String(i)}));
  await t.waitFor(() => assert.equal(calls.length, 33));
  assert.ok(calls.every(c => c.tag === 'OnceStart' && c.position === c.send_id));
  const next = client.call(want, bytes(33), raw => raw[0], {queue: '32'});
  await next.stored;
  const reply = ({handle, epoch, position, send_id, arg, tag}) => ({handle, epoch, position, send_id,
    result: {tag: tag === 'OnceStart' ? 'OnceDecided' : 'Decided', value: {tag: 'Returned', value: arg}}});
  const first = calls.find(c => c.arg[0] === 32);
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [reply(first)], none, none]});
  assert.deepEqual(await pending[32], {tag: 'Returned', value: 32});
  await t.waitFor(() => assert.deepEqual(windows.at(-1), {calls: 33, byte_count: 33n * 71n, head_bytes: 71}));
  assert.equal(calls.length, 33);
  emit({tag: 'Credit', values: [1n, {calls: 34n, byte_count: 65536n, share_calls: 33, share_bytes: 65536n}]});
  await t.waitFor(() => assert.equal(calls.length, 34));
  const last = calls.at(-1);
  assert.deepEqual([last.tag, last.handle, last.position, last.arg], ['NumberedStart', first.handle, 0n, bytes(33)]);
  emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], calls.filter(c => c !== first).map(reply), none, none]});
  assert.deepEqual(await Promise.all([...pending, next]), Array.from({length: 34}, (_, value) => ({tag: 'Returned', value})));
  assert.deepEqual((await storage.read()).queue, {});
});

test('opening more than 64 queues alongside a refill keeps every ready head dispatchable', async t => {
  const once = {...want, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [once], 67);
  const submit = n => client.call(once, bytes(n), raw => raw[0], {queue: String(n % 66)});
  const reply = (version, group) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
    group.map(({handle, epoch, position, send_id, arg}) => ({handle, epoch, position, send_id,
      result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}})), none, none]});
  const first = submit(0);
  await t.waitFor(() => assert.equal(calls.length, 1));
  reply(1n, calls);
  assert.deepEqual(await first, {tag: 'Returned', value: 0});
  const pending = Array.from({length: 66}, (_, i) => submit(i + 1));
  await t.waitFor(() => assert.equal(calls.length, 67));
  const group = calls.slice(1);
  assert.equal(new Set(group.map(row => row.handle)).size, 66);
  assert.equal(group.find(row => row.arg[0] === 66).handle, calls[0].handle);
  reply(2n, group);
  assert.deepEqual(await Promise.all(pending), pending.map((_, i) => ({tag: 'Returned', value: i + 1})));
  assert.deepEqual((await storage.read()).queue, {});
});

for (const recovery of ['Recovered', 'Unrecovered'])
test(`scarce credit gives each waiting ${recovery} queue its turn and reports the next head`, async t => {
  const width = 40, depth = 6, credit = 5, total = width * depth;
  const call = {...want, recovery: {tag: 'Some', value: {tag: recovery}}};
  const {client, calls, windows, emit} = await openOrdered(t, [call], credit);
  const settle = async ready => {
    for (let i = 0; i < 1000 && !ready(); i++) await new Promise(setImmediate);
    assert.ok(ready());
    await new Promise(setImmediate);
  };
  const pending = [];
  for (let seq = 0; seq < depth; seq++) for (let q = 0; q < width; q++) {
    const args = new Uint8Array((q + seq) % 7 === 3 ? 400 : 8);
    args.set([q, seq]);
    pending.push(client.call(call, args, raw => raw[1], {queue: String(q)}));
  }
  await Promise.all(pending.map(call => call.stored));
  await settle(() => calls.length === credit && windows.at(-1)?.head_bytes);
  const overhead = 52 + calls[0].key.length;
  for (let n = 0; n < total; n++) {
    const {handle, epoch, position, send_id, arg, tag} = calls[n], {head_bytes} = windows.at(-1), sent = calls.length;
    emit({tag: 'Batch', values: [BigInt(n + 1), {tag: 'Holder'}, 0n, [], [], [], [{handle, epoch, position, send_id,
      result: {tag: tag === 'OnceStart' ? 'OnceDecided' : 'Decided', value: {tag: 'Returned', value: arg}}}],
      {tag: 'Some', value: {calls: BigInt(credit + n + 1), byte_count: 65536n * BigInt(n + 2), share_calls: credit, share_bytes: 65536n}}, none]});
    assert.deepEqual(await pending[arg[1] * width + arg[0]], {tag: 'Returned', value: arg[1]});
    if (n >= total - 2 * width) { await settle(() => calls.length === Math.min(total, credit + n + 1)); continue; }
    await settle(() => calls.length === sent + 1);
    assert.equal(head_bytes, overhead + calls[sent].arg.length);
  }
  const next = Array(width).fill(0), last = Array(width).fill(0);
  calls.forEach(({arg: [q, seq]}, at) => {
    assert.equal(seq, next[q]++);
    assert.ok(at - last[q] < 2 * width, `queue ${q} waited ${at - last[q]} sends`);
    last[q] = at;
  });
  assert.deepEqual(next, Array(width).fill(depth));
});

test('revoking a busy once queue retains the unknown outcome and sends only the successor', async t => {
  const once = {...want, identity: bytes(2), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [once], 2, undefined, undefined, undefined, {retain: 'transport-errors'});
  const submit = n => client.call(once, bytes(n), raw => raw[0], {queue: 'same'});
  const head = submit(1), next = submit(2);
  await t.waitFor(() => assert.equal(calls.length, 1));
  const before = await storage.read();
  const token = Object.values(before.queue)[0].queue;
  emit({tag: 'Revoked', value: calls[0].send_id});
  await t.waitFor(() => assert.equal(calls.length, 2));
  assert.deepEqual(await head, {tag: 'LocallyUnknown'});
  assert.deepEqual(calls.map(c => [c.tag, c.arg[0], c.epoch]), [['OnceStart', 1, 1n], ['OnceStart', 2, 2n]]);
  const {handle, epoch, position, send_id, arg} = calls[1];
  assert.notEqual(handle, calls[0].handle);
  const row = {handle, epoch, position, send_id, result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}};
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [row], none, none]});
  assert.deepEqual(await next, {tag: 'Returned', value: 2});
  const retained = Object.values((await storage.read()).queue);
  assert.deepEqual(retained.map(r => [r.queue, r.intent, r.retained?.outcome]), [[token, head.intent, {tag: 'LocallyUnknown'}]]);
  assert.equal(calls.length, 2);
});

test('uneven adjacent replies keep their own receipts across smaller drains and changes of recovery mode', async t => {
  const once = {...want, identity: bytes(2), recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [want, once], 16);
  const seen = [], expected = [];
  client.observe(unit => {
    if (unit.tag === 'Batch' && unit.fates.length) seen.push(unit);
  });
  let version = 0n;
  for (const widths of [[4, 1, 2], [1, 2]]) {
    const start = calls.length, count = widths.reduce((a, b) => a + b);
    const pending = Array.from({length: count}, (_, i) =>
      client.call((start + i) % 2 ? once : want, bytes(start + i), raw => raw[0], {queue: String(i)}));
    await t.waitFor(() => assert.equal(calls.length, start + count));
    let offset = 0;
    for (const width of widths) {
      const group = calls.slice(start + offset, start + offset + width);
      const replies = group.map(({handle, epoch, position, send_id, arg, tag}) => ({handle, epoch, position, send_id,
        result: {tag: tag === 'OnceStart' ? 'OnceDecided' : 'Decided', value: {tag: 'Returned', value: arg}}}));
      emit({tag: 'Batch', values: [++version, {tag: 'Holder'}, 0n, [], [], [], replies, none, none]});
      expected.push([version, group.map(({arg}) => [pending[arg[0] - start].intent, version, arg[0]])]);
      offset += width;
    }
    assert.deepEqual(await Promise.all(pending), pending.map((_, i) => ({tag: 'Returned', value: start + i})));
    assert.deepEqual((await storage.read()).queue, {});
  }
  assert.deepEqual(seen.map(unit => [unit.version, unit.fates.map(f => [f.intent, f.deliveryVersion, f.outcome.value[0]])]), expected);
});

test('out-of-order replies release the exact byte charge after send slots are reused', async t => {
  const once = {...want, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, windows, emit} = await openOrdered(t, [once], 8);
  const wave = lengths => lengths.map((length, i) =>
    client.call(once, new Uint8Array(length).fill(i), raw => raw[0], {queue: String(i)}));
  const reply = (version, indices) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
    indices.map(index => {
      const {handle, epoch, position, send_id, arg} = calls[index];
      return {handle, epoch, position, send_id, result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}};
    }), none, none]});
  const first = wave([1, 1, 1, 1]);
  await t.waitFor(() => assert.equal(calls.length, 4));
  reply(1n, [0, 1, 2, 3]);
  const expected = [0, 1, 2, 3].map(value => ({tag: 'Returned', value}));
  assert.deepEqual(await Promise.all(first), expected);
  const second = wave([3, 5, 7, 11]);
  await t.waitFor(() => assert.equal(calls.length, 8));
  assert.deepEqual(calls.slice(4).map(c => [c.position, c.arg.length]), [[4n, 3], [5n, 5], [6n, 7], [7n, 11]]);
  reply(2n, [6, 4]);
  await t.waitFor(() => assert.deepEqual(windows.at(-1), {calls: 2, byte_count: 156n, head_bytes: 0}));
  reply(3n, [7, 5]);
  assert.deepEqual(await Promise.all(second), expected);
  assert.deepEqual((await storage.read()).queue, {});
});

test('exceeding either ordered grant leaves both cumulative counters intact', async () => {
  const {SendWindow} = await import(`${sdk.dir}/credit.js`);
  const grant = {calls: 3n, byte_count: 301n, share_calls: 3, share_bytes: 301n};
  const window = new SendWindow(1n, grant, 65536, 65524, 65536);
  window.spendOrdered(2, 200);
  for (const [count, cost] of [[2, 100], [1, 102]]) {
    assert.throws(() => window.spendOrdered(count, cost), {name: 'RangeError', message: 'Call credit exceeded'});
    assert.deepEqual(window.available(), {calls: 1n, bytes: 101n});
  }
  window.spendOrdered(1, 101);
  assert.deepEqual(window.available(), {calls: 0n, bytes: 0n});
});

test('adjacent settlement publishes each unit before its own receipt, even when an observer submits more work', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 8);
  const submit = n => client.call(want, bytes(n), raw => raw[0]);
  const pending = [1, 2, 3, 4, 5].map(submit);
  const snapshots = [];
  let extra;
  client.observe(unit => {
    if (unit.tag !== 'Batch' || !unit.fates.length) return;
    snapshots.push(storage.read());
    extra ??= submit(6);
  });
  const reply = (version, group) => {
    const rows = group.map(({handle, epoch, position, send_id, arg}) =>
      ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}}));
    emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [], rows, none, none]});
  };
  await t.waitFor(() => assert.equal(calls.length, 5));
  reply(1n, calls.slice(0, 2));
  reply(2n, calls.slice(2, 3));
  reply(3n, calls.slice(3, 5));
  assert.deepEqual(await Promise.all(pending), [1, 2, 3, 4, 5].map(value => ({tag: 'Returned', value})));
  await t.waitFor(() => assert.equal(calls.length, 6));
  reply(4n, calls.slice(5));
  assert.deepEqual(await extra, {tag: 'Returned', value: 6});
  const debts = (await Promise.all(snapshots)).map(state => Object.values(state.queue).filter(row => row.delivery)
    .map(({delivery: d}) => [d.version, d.unit, d.index, d.outcome.value[0]]));
  const all = [[1n, 0n, 0, 1], [1n, 0n, 1, 2], [2n, 1n, 0, 3], [3n, 2n, 0, 4], [3n, 2n, 1, 5]];
  assert.deepEqual(debts, [all, all.slice(2), all.slice(3), [[4n, 0n, 0, 6]]]);
  assert.deepEqual((await storage.read()).queue, {});
});

test('a suspended issue preserves its batch across a new submission and presents mixed receipts in order', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 8, undefined, undefined, undefined, {retain: 'all'});
  const patch = storage.patch.bind(storage), issues = [], seen = [];
  let release;
  storage.patch = async (scope, streams, edits) => {
    const starts = Object.values(edits).filter(row => row?.position !== undefined && !row.delivery && !row.retained);
    if (starts.length) {
      issues.push(starts.map(row => [row.position, row.args[0]]));
      if (issues.length === 1) await new Promise(resolve => { release = resolve; });
    }
    return patch(scope, streams, edits);
  };
  const submit = n => client.call(want, bytes(n), raw => raw[0] === 2 ? {tag: 'Error'} : raw[0]);
  const pending = [1, 2, 3, 4].map(submit);
  await t.waitFor(() => assert.deepEqual(issues, [[[0n, 1], [1n, 2], [2n, 3], [3n, 4]]]));
  pending.push(submit(5));
  assert.deepEqual(calls, []);
  assert.ok(Object.values((await storage.read()).queue).every(row => row.position === undefined));
  release();
  await pending[4].stored;
  assert.deepEqual(client.pending().map(row => row.phase.tag), ['Sent', 'Sent', 'Sent', 'Sent', 'Queued']);
  assert.deepEqual(calls.map(c => [c.position, c.arg[0]]), issues.flat());
  client.observe(unit => {
    if (unit.tag === 'Batch' && unit.fates.length) seen.push([unit.version, unit.fates.map(fate => fate.intent),
      client.pending('arguments').filter(row => row.phase.tag === 'Retained').map(row => row.arguments[0])]);
  });
  const reply = (version, group) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
    group.map(({handle, epoch, position, send_id, arg}) => ({handle, epoch, position, send_id,
      result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}})), none, none]});
  reply(1n, calls.slice(0, 4));
  await t.waitFor(() => assert.equal(calls.length, 5));
  assert.deepEqual(issues[1], [[4n, 5]]);
  assert.deepEqual([calls[4].position, calls[4].arg[0]], [4n, 5]);
  reply(2n, calls.slice(4));
  assert.deepEqual(await Promise.all(pending), [1, {tag: 'Error'}, 3, 4, 5].map(value => ({tag: 'Returned', value})));
  assert.deepEqual(seen, [[1n, pending.slice(0, 4).map(p => p.intent), [2]], [2n, [pending[4].intent], [2]]]);
  await client.acknowledge(pending[1].intent);
  assert.deepEqual((await storage.read()).queue, {});
});

for (const storageKind of ['memory', 'patched']) test(`a ${storageKind} issue split at the frame limit sends the remaining arguments exactly once`, async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 3);
  const patch = storage.patch.bind(storage), issues = [];
  if (storageKind === 'patched') storage.patch = async (scope, streams, edits) => {
    const positions = Object.values(edits).filter(row => row?.position !== undefined && !row.delivery).map(row => row.position);
    if (positions.length) issues.push(positions);
    return patch(scope, streams, edits);
  };
  // Three starts cost 65,526 bytes, within credit but too large with the 12-byte frame header.
  const args = [1, 2, 3].map(n => new Uint8Array(21772).fill(n));
  const pending = args.map(arg => client.call(want, arg, raw => raw[0]));
  await t.waitFor(() => assert.equal(calls.length, 3));
  if (storageKind === 'patched') assert.deepEqual(issues, [[0n, 1n], [2n]]);
  assert.deepEqual(calls.map(c => c.position), [0n, 1n, 2n]);
  assert.deepEqual(calls.map(c => c.arg), args);
  const replies = calls.map(({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg.slice(0, 1)}}}));
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], replies, none, none]});
  assert.deepEqual(await Promise.all(pending), [1, 2, 3].map(value => ({tag: 'Returned', value})));
  await t.waitFor(async () => assert.deepEqual((await storage.read()).queue, {}));
});

test('a rejected issue write sends no calls and leaves every queued position unallocated', async t => {
  const {client, storage, calls} = await openOrdered(t, [want], 8);
  const patch = storage.patch.bind(storage);
  let refused;
  storage.patch = async (scope, streams, edits) => {
    if (Object.values(edits).some(row => row?.position !== undefined)) {
      refused = Object.values(edits).map(row => row.position);
      throw new Error('issue write failed');
    }
    return patch(scope, streams, edits);
  };
  const pending = [1, 2, 3, 4].map(n => client.call(want, bytes(n), raw => raw[0]));
  const done = Promise.allSettled(pending);
  await t.waitFor(() => assert.equal(client.state, 'StorageUnavailable'));
  assert.deepEqual(refused, [0n, 1n, 2n, 3n]);
  assert.deepEqual(calls, []);
  const saved = await storage.read();
  assert.deepEqual(Object.values(saved.queue).map(row => [row.args[0], row.position]), [1, 2, 3, 4].map(n => [n, undefined]));
  assert.ok(Object.values(saved.streams).every(row => row.ordered?.allocated === undefined));
  await client.close();
  assert.ok((await done).every(result => result.value?.tag !== 'Returned'));
});

test('a suspended settlement and receipt keep adjacent replies separate from reentrant work', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 8);
  const submit = n => client.call(want, bytes(n), raw => raw[0]);
  const pending = [1, 2, 3, 4].map(submit);
  await t.waitFor(() => assert.equal(calls.length, 4));
  const patch = storage.patch.bind(storage), writes = [], seen = [];
  let release, extra;
  storage.patch = async (scope, streams, edits) => {
    writes.push(Object.values(edits).map(row => row?.delivery?.version ?? null));
    if (writes.length <= 2) await new Promise(resolve => { release = resolve; });
    return patch(scope, streams, edits);
  };
  const reply = (version, group) => {
    const rows = group.map(({handle, epoch, position, send_id, arg}) =>
      ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}}));
    emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [], rows, none, none]});
  };
  client.observe(unit => {
    if (unit.tag !== 'Batch' || !unit.fates.length) return;
    seen.push([unit.version, unit.fates.map(fate => fate.intent)]);
    extra ??= submit(5);
  });
  reply(1n, calls.slice(0, 2));
  reply(2n, calls.slice(2, 3));
  await t.waitFor(() => assert.deepEqual(writes, [[1n, 1n, 2n]]));
  reply(3n, calls.slice(3));
  assert.deepEqual(seen, []);
  assert.ok(Object.values((await storage.read()).queue).every(row => !row.delivery));
  release();
  await t.waitFor(() => assert.deepEqual(writes, [[1n, 1n, 2n], [null, null]]));
  assert.deepEqual(seen, [[1n, [pending[0].intent, pending[1].intent]]]);
  assert.equal(calls.length, 4);
  release();
  assert.deepEqual(await Promise.all(pending), [1, 2, 3, 4].map(value => ({tag: 'Returned', value})));
  await t.waitFor(() => assert.equal(calls.length, 5));
  reply(4n, calls.slice(4));
  assert.deepEqual(await extra, {tag: 'Returned', value: 5});
  assert.deepEqual(seen, [[1n, [pending[0].intent, pending[1].intent]], [2n, [pending[2].intent]],
    [3n, [pending[3].intent]], [4n, [extra.intent]]]);
  await t.waitFor(async () => assert.deepEqual((await storage.read()).queue, {}));
});

test('adjacent WAL receipts refill a numbered queue before any outstanding suffix replies', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'hirsel-refill-'));
  const {client, storage, calls, emit} = await openOrdered(t, [want], 40, undefined, undefined, new sdk.NodeStorage(dir));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const submit = n => client.call(want, bytes(n), raw => raw[0]);
  const pending = Array.from({length: 40}, (_, i) => submit(i));
  const reply = (version, group, grant) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
    group.map(({handle, epoch, position, send_id, arg}) => ({handle, epoch, position, send_id,
      result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}})), grant, none]});
  await t.waitFor(() => assert.equal(calls.length, 40));
  const refill = pending.slice(0, 4).map((call, i) => call.then(() => { pending.push(submit(40 + i)); }));
  for (let i = 0; i < 4; i++) {
    reply(BigInt(i + 1), [calls[i]], {tag: 'Some', value: {calls: BigInt(41 + i), byte_count: 65536n,
      share_calls: 40, share_bytes: 65536n}});
  }
  await Promise.all(refill);
  await Promise.all(pending.slice(40).map(call => call.stored));
  await t.waitFor(() => assert.equal(calls.length, 44));
  assert.deepEqual(calls.map(c => [c.send_id, c.position, c.arg[0]]),
    Array.from({length: 44}, (_, i) => [BigInt(i), BigInt(i), i]));
  reply(5n, calls.slice(4), none);
  assert.deepEqual(await Promise.all(pending), Array.from({length: 44}, (_, value) => ({tag: 'Returned', value})));
  await t.waitFor(async () => assert.deepEqual((await storage.read()).queue, {}));
});

test('ordered WAL settlement follows another writer through partial receipts, replacement and reopen', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'hirsel-ordered-'));
  const storage = new sdk.NodeStorage(dir), other = new sdk.NodeStorage(dir);
  const {client, calls, emit} = await openOrdered(t, [want], 8, undefined, undefined, storage);
  t.after(() => rm(dir, {recursive: true, force: true}));
  const pending = [0, 1, 2, 3, 4, 5].map(n => client.call(want, bytes(n), raw => raw[0]));
  await t.waitFor(() => assert.equal(calls.length, 6));
  const state = await storage.read(), stream = state.directory.find(name => state.streams[name].ordered);
  const key = order => sdk.queueKey(7n, order);
  const owed = (order, unit, index = 0) => ({queue: 7n, key: 'other', order, intent: order, caller: state.caller,
    want, args: bytes(80), at: 1, delivery: {stream, epoch: 1n, unit, index, outcome: {tag: 'Returned', value: bytes(80)}}});
  const edit = async (driver, work) => {
    const lease = await driver.lock('install', true);
    try { await work(driver); } finally { await lease.release(); }
  };
  const patch = storage.patch.bind(storage), batches = [];
  storage.patch = async (scope, streams, edits) => {
    const rows = Object.values(edits).filter(r => r?.delivery?.version !== undefined);
    const ok = await patch(scope, streams, edits);
    if (ok && rows.length) batches.push(rows.map(r => [r.delivery.unit, r.delivery.index]));
    return ok;
  };
  const reply = async (start, end) => {
    const rows = calls.slice(start, end).map(({handle, epoch, position, send_id, arg}) =>
      ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}}));
    emit({tag: 'Batch', values: [BigInt(end), {tag: 'Holder'}, 0n, [], [], [], rows, none, none]});
    assert.deepEqual(await Promise.all(pending.slice(start, end)), rows.map(r => ({tag: 'Returned', value: Number(r.position)})));
  };
  await reply(0, 1);
  await edit(other, async db => assert.equal(await db.patch(state, {}, {
    [key(1n)]: owed(1n, 6n), [key(2n)]: owed(2n, 12n), [key(3n)]: owed(3n, 12n, 1),
  }), true));
  await reply(1, 3);
  await edit(storage, async db => {
    assert.equal(await db.patch({...state, generation: state.generation ^ 1n}, {}, {[key(1n)]: owed(1n, 99n)}), false);
    assert.equal(await db.patch(state, {}, {[key(2n)]: null}), true);
  });
  await reply(3, 4);
  await edit(storage, async db => assert.equal(await db.patch(state, {}, {[key(3n)]: owed(3n, 2n)}), true));
  await reply(4, 5);
  await edit(storage, async db => {
    const snapshot = await db.read();
    snapshot.queue[key(1n)] = owed(1n, 22n);
    await db.write(snapshot);
  });
  await reply(5, 6);
  assert.deepEqual(batches, [[[0n, 0]], [[13n, 0], [13n, 1]], [[13n, 0]], [[7n, 0]], [[23n, 0]]]);
  await edit(new sdk.NodeStorage(dir), async db => {
    assert.deepEqual((await db.read()).queue, {[key(1n)]: owed(1n, 22n), [key(3n)]: owed(3n, 2n)});
    const next = async () => (await db[sdk.readInstallationRows](state)).nextDeliveryUnit(0);
    assert.equal(await next(), 23n);
    assert.equal(await db.patch(state, {}, {[key(3n)]: owed(3n, sdk.maxU64)}), true);
    assert.equal(await next(), sdk.maxU64 + 1n);
    assert.equal(await db.patch(state, {}, {[key(3n)]: null}), true);
    assert.equal(await next(), 23n);
    assert.equal(await db.patch(state, {}, {[key(1n)]: null}), true);
    assert.equal(await next(), 0n);
  });
});

test('a patch override preserves exact partial receipt units and cannot bypass a read override', async () => {
  const storage = new sdk.MemoryStorage(), state = sdk.fresh();
  const patch = storage.patch.bind(storage);
  storage.patch = async (...args) => patch(...args);
  const lease = await storage.lock('install', true);
  try {
    const key = order => sdk.queueKey(1n, order);
    for (const [order, unit] of [[1n, 3n], [2n, 9n]]) {
      state.queue[key(order)] = {queue: 1n, key: 'one', order, intent: order, caller: null, want, args: bytes(1), at: 1,
        delivery: {unit, index: 0, stream: 's', epoch: 1n, outcome: {tag: 'Returned', value: bytes(1)}}};
    }
    await storage.write(state);
    assert.equal(storage[sdk.memoryLedger](state), undefined);
    assert.equal(storage[sdk.readInstallationRows](state).nextDeliveryUnit(0), 10n);
    assert.equal(await storage.patch(state, {}, {[key(2n)]: null}), true);
    assert.equal(storage[sdk.readInstallationRows](state).nextDeliveryUnit(0), 4n);
    assert.equal(storage[sdk.readInstallationRows]({...state, generation: state.generation ^ 1n}), undefined);
    storage.read = async () => null;
    assert.equal(storage[sdk.readInstallationRows](state), undefined);
  } finally { await lease.release(); }
});

test('batch delivery units follow the largest committed unit through partial receipts and overflow', async () => {
  const storage = new sdk.MemoryStorage(), state = sdk.fresh();
  await storage.write(state);
  const lease = await storage.lock('install', true);
  try {
    const ledger = storage[sdk.memoryLedger](state), max = (1n << 64n) - 1n;
    const entries = [3n, max, 7n, 9n].map((unit, i) => {
      const row = {queue: 1n, key: 'one', order: BigInt(i), intent: BigInt(i), caller: null, want, args: bytes(i), at: 1};
      const delivery = {unit, index: 0, stream: 's', epoch: 1n, outcome: {tag: 'Returned', value: bytes(i)}};
      return {slot: ledger.admitOne(row, true), delivery};
    });
    ledger.commitSettle(entries, [], [], true, undefined, 3);
    assert.equal(entries[3].slot.delivery, undefined);
    assert.equal(ledger.nextDeliveryUnit(0), max + 1n);
    ledger.commitReceiptOne(entries[1].slot);
    assert.equal(ledger.nextDeliveryUnit(0), 8n);
    ledger.commitReceipt([entries[0].slot, entries[2].slot]);
    assert.equal(ledger.nextDeliveryUnit(0), 0n);
    assert.deepEqual(Object.values((await storage.read()).queue).map(row => row.intent), [3n]);
  } finally { await lease.release(); }
});

test('a replaced final slot refuses the whole adjacent settlement without publishing the valid prefix', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 4);
  const published = [];
  client.observe(unit => { if (unit.tag === 'Batch') published.push(...unit.fates); });
  const pending = [10, 11, 12].map(n => client.call(want, bytes(n), raw => raw[0]));
  const outcomes = Promise.allSettled(pending);
  await t.waitFor(() => assert.equal(calls.length, 3));
  const state = await storage.read();
  const [key, row] = Object.entries(state.queue).find(([, value]) => value.intent === pending[2].intent);
  assert.equal(await storage.patch(state, {}, {[key]: {...row, intent: row.intent ^ 1n}}), true);
  const before = await storage.read();
  const replies = calls.map(({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}}));
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], replies.slice(0, 2), none, none]});
  emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], replies.slice(2), none, none]});
  await t.waitFor(() => assert.equal(client.state, 'Incompatible'));
  assert.deepEqual(published, []);
  assert.deepEqual(await storage.read(), before);
  await client.close();
  assert.ok((await outcomes).every(result => result.value?.tag !== 'Returned'));
});

test('an immediate refill can overtake the outstanding suffix of an ordered send batch', async t => {
  const once = {...want, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [once], 10);
  const call = i => client.call(once, bytes(i), raw => raw[0], {queue: String(i % 4)});
  const reply = (version, indices) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
    indices.map(index => {
      const {handle, epoch, position, send_id, arg} = calls[index];
      return {handle, epoch, position, send_id, result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}};
    }), none, none]});
  const warm = [0, 1, 2, 3].map(call);
  await t.waitFor(() => assert.equal(calls.length, 4));
  reply(1n, [0, 1, 2, 3]);
  await Promise.all(warm);
  const pending = [4, 5, 6, 7].map(call);
  await t.waitFor(() => assert.equal(calls.length, 8));
  reply(2n, [4, 5]);
  await Promise.all(pending.slice(0, 2));
  pending.push(call(8), call(9));
  await t.waitFor(() => assert.equal(calls.length, 10));
  reply(3n, [9, 6, 8, 7]);
  assert.deepEqual(await Promise.all(pending), [4, 5, 6, 7, 8, 9].map(value => ({tag: 'Returned', value})));
  assert.deepEqual((await storage.read()).queue, {});
});

for (const recovered of [true, false]) {
  test(`a drained ${recovered ? 'numbered' : 'once'} pipeline can refill before reporting idle`, async t => {
    const timers = new Map(), clock = {
      now: () => 10, random: () => 0.5,
      set(fn, ms) { timers.set(fn, ms); return fn; }, clear(fn) { timers.delete(fn); },
    };
    const entry = recovered ? want : {...want, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
    const {client, calls, emit, windows} = await openOrdered(t, [entry], 32, undefined, clock);
    const submit = n => client.call(entry, bytes(n), raw => raw[0], recovered ? undefined : {queue: String(n % 8)});
    const wave = offset => Array.from({length: 8}, (_, i) => submit(offset + i));
    const reply = (version, offset) => emit({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, [], [], [],
      calls.slice(offset).map(({handle, epoch, position, send_id, arg}) => ({handle, epoch, position, send_id,
        result: {tag: recovered ? 'Decided' : 'OnceDecided', value: {tag: 'Returned', value: arg}}})), none, none]});
    const first = wave(0);
    await t.waitFor(() => assert.deepEqual(windows.at(-1), {calls: 8, byte_count: 568n, head_bytes: 0}));
    const prior = windows.length;
    reply(1n, 0);
    await Promise.all(first);
    await new Promise(resolve => setImmediate(resolve));
    const next = wave(8);
    await t.waitFor(() => assert.equal(calls.length, 16));
    assert.deepEqual(calls.slice(8).map(c => [c.position, c.arg[0]]),
      Array.from({length: 8}, (_, i) => [BigInt(i + 8), i + 8]));
    assert.deepEqual(windows.slice(prior), []);
    reply(2n, 8);
    await Promise.all(next);
    await new Promise(resolve => setImmediate(resolve));
    for (const [fn, ms] of timers) if (!ms) { timers.delete(fn); fn(); }
    await t.waitFor(() => assert.deepEqual(windows.slice(prior), [{calls: 0, byte_count: 0n, head_bytes: 0}]));
    const one = submit(16);
    await Promise.resolve();
    assert.deepEqual(calls.at(-1).arg, bytes(16));
    reply(3n, 16);
    assert.deepEqual(await one, {tag: 'Returned', value: 16});

    const last = wave(17);
    await t.waitFor(() => assert.equal(calls.length, 25));
    await t.waitFor(() => assert.equal(windows.at(-1).calls, 8));
    reply(4n, 17);
    await Promise.all(last);
    await new Promise(resolve => setImmediate(resolve));
    assert.ok([...timers.values()].includes(0));
    if (recovered) {
      emit({tag: 'Credit', values: [1n, {calls: 32n, byte_count: 65536n, share_calls: 0, share_bytes: 0n}]});
      await t.waitFor(() => assert.deepEqual(windows.at(-1), {calls: 0, byte_count: 0n, head_bytes: 0}));
    } else await client.close();
    assert.equal([...timers.values()].includes(0), false);
  });
}

test('a repeated send ID cannot retire a full run or publish a partial result', async t => {
  const once = {...want, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
  const {client, storage, calls, emit} = await openOrdered(t, [once], 3);
  const published = [];
  client.observe(unit => { if (unit.tag === 'Batch') published.push(...unit.fates); });
  const pending = [0, 1, 2].map(n => client.call(once, bytes(n), raw => raw[0], {queue: String(n)}));
  const outcomes = Promise.allSettled(pending);
  await t.waitFor(() => assert.equal(calls.length, 3));
  const before = await storage.read();
  const replies = [calls[0], calls[1], calls[0]].map(({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'OnceDecided', value: {tag: 'Returned', value: arg}}}));
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], replies, none, none]});
  await t.waitFor(() => assert.equal(client.state, 'Incompatible'));
  assert.deepEqual(published, []);
  assert.deepEqual(await storage.read(), before);
  await client.close();
  assert.ok((await outcomes).every(result => result.value?.tag !== 'Returned'));
});

test('ordered sends keep full IDs, charges and issue order across the run limit', async () => {
  const {OrderedSends} = await import(`${sdk.dir}/queues.js`);
  const {callsMax} = await import(`${sdk.dir}/credit.js`);
  const sends = new OrderedSends();
  const start = (1n << 64n) - 1n - BigInt(callsMax);
  const items = Array.from({length: callsMax + 1}, (_, i) =>
    ({id: start + BigInt(i), item: {}, bytes: BigInt(i + 1)}));
  const check = rows => {
    assert.equal(sends.size, rows.length);
    assert.deepEqual([...sends.values()].map(s => s.id), rows.map(s => s.id));
    assert.equal(sends.bytes, rows.reduce((total, row) => total + row.bytes, 0n));
    rows.forEach((row, i) => assert.equal(sends.get(row.id, i), row));
  };
  const full = items.slice(0, callsMax);
  full.forEach(row => sends.add(row));
  check(full);
  assert.equal(sends.retireRun(callsMax), true);
  check([]);
  items.forEach(row => sends.add(row));
  check(items);
  assert.equal(sends.get(start - 1n), undefined);
  const removed = items.splice(1, 1)[0];
  sends.delete(removed);
  assert.equal(sends.get(removed.id), undefined);
  check(items);
  sends.clear();
  check([]);
  assert.ok(items.every(row => row.item.inFlight === undefined));
});

test('partial retirement preserves exact byte charges through wraparound and reordered refill', async () => {
  const {OrderedSends} = await import(`${sdk.dir}/queues.js`);
  const {callsMax} = await import(`${sdk.dir}/credit.js`);
  const sends = new OrderedSends(), live = [];
  let id = (1n << 63n) + 1n;
  const refill = () => {
    while (live.length < callsMax) {
      const row = {id, item: {}, bytes: id % 997n + 1n};
      id += 3n;
      live.push(row);
      sends.add(row);
    }
  };
  const check = () => {
    assert.equal(sends.size, live.length);
    assert.deepEqual([...sends.values()], live);
    assert.equal(sends.bytes, live.reduce((n, row) => n + row.bytes, 0n));
    live.forEach((row, i) => assert.equal(sends.get(row.id, i), row));
  };
  for (const n of [1, 17, callsMax - 3, 5]) {
    refill();
    check();
    assert.equal(sends.retireRun(n), true);
    live.splice(0, n);
    check();
    sends.delete(live.shift());
    check();
  }
  refill();
  check();
  const late = live.splice(-2, 1)[0];
  assert.equal(sends.get(late.id), late);
  assert.equal(sends.retireRun(1), false);
  sends.delete(late);
  check();
  sends.clear();
  assert.ok(live.every(row => row.item.inFlight === undefined));
});

test('owned frames and the native writer share pending cursors but never share their rows', async () => {
  const {OrderedDispatch} = await import(`${sdk.dir}/ordered.js`);
  const dispatch = new OrderedDispatch({}, true);
  dispatch.open({hi: 0n, lo: 0n}, 0, {positions: 4});
  const claim = handle => ({handle, phase: handle === undefined ? 'claiming' : 'owned', cursor: 0n, record: {ordered: {epoch: 1n, allocated: 1n}}});
  const busy = {...claim(1n), dispatched: {inFlight: 0n}}, waiting = claim(undefined);
  dispatch.claimList.push(busy, waiting, claim(3n), claim(4n));
  dispatch.markCursors();
  assert.deepEqual(dispatch.cursors(0, false), []);
  const owned = dispatch.cursors(1, true);
  assert.deepEqual(owned, [{handle: 3n, epoch: 1n, through: 0n}]);
  assert.equal(dispatch.fillCursors(4, true), 1);
  assert.equal(dispatch.cursorBuffer[0].handle, 4n);
  assert.deepEqual(dispatch.cursors(4, true), []);
  waiting.handle = 2n; waiting.phase = 'owned';
  assert.equal(dispatch.fillCursors(4, false), 2);
  assert.deepEqual(dispatch.cursorBuffer.map(row => row.handle), [1n, 2n]);
  assert.deepEqual(owned, [{handle: 3n, epoch: 1n, through: 0n}]);
  assert.deepEqual(dispatch.cursors(4, false), []);
});

test('ordered issue rows encode the exact Call bytes when batch and cursor counts shrink', async () => {
  const {CallWriter, OrderedFrameScratch, callHeader} = await import(`${sdk.dir}/credit.js`);
  const writer = new CallWriter(), scratch = new OrderedFrameScratch();
  const high = (1n << 64n) - 1n;
  for (let i = 0; i < 6; i++) {
    scratch.entries.push({once: i % 2 === 0, handle: high - BigInt(i), epoch: high, position: BigInt(i),
      key: bytes(i, 2, 3), arg: new Uint8Array(i * 19).fill(i + 1), binding: 17 + i, deadline: 91 - i});
    scratch.cursors.push({handle: BigInt(i), epoch: high, through: high - BigInt(i)});
  }
  for (const [count, cursors] of [[6, 6], [3, 0], [2, 1], [4, 3]]) {
    scratch.size = callHeader;
    const starts = scratch.entries.slice(0, count).map(({once, handle, epoch, position, key, arg, binding, deadline}) => {
      scratch.size += 52 + key.length + arg.length;
      return {tag: once ? 'OnceStart' : 'NumberedStart', values: [arg.length, {
        handle, epoch, position, key, arg, slot: binding, deadline_ms: deadline, trace: none}]};
    });
    const expected = Frame.encode({tag: 'Call', values: [starts, scratch.cursors.slice(0, cursors)]});
    assert.deepEqual(writer.encodeOrdered(scratch, count, cursors), expected);
  }
  scratch.clearRefs(6);
  assert.ok(scratch.entries.every(row => !row.key.length && !row.arg.length));
});

test('overriding memory storage sees only the fields in the original submission', async t => {
  const {client, storage, calls} = await openOrdered(t, [want], 2);
  const patches = [];
  const patch = storage.patch.bind(storage);
  storage.patch = (scope, streams, queue) => {
    for (const record of Object.values(queue)) if (record) patches.push(Object.keys(record).sort());
    return patch(scope, streams, queue);
  };
  const pending = client.call(want, bytes(4), raw => raw[0]);
  const done = Promise.allSettled([pending]);
  await pending.stored;
  assert.deepEqual(patches[0], ['args', 'at', 'caller', 'intent', 'key', 'order', 'queue', 'want']);
  await t.waitFor(() => assert.equal(calls.length, 1));
  await client.close();
  await done;
});

test('direct memory settlement fails closed on a replaced slot without observers and materializes sent phases', async t => {
  const {client, storage, calls, emit} = await openOrdered(t, [want], 8);
  const [first, second, third] = [1, 2, 3].map(n => client.call(want, bytes(n), raw => raw[0]));
  await t.waitFor(() => assert.equal(calls.length, 3));
  assert.deepEqual(client.pending().map(row => row.phase), [
    {tag: 'Sent', value: 0n}, {tag: 'Sent', value: 1n}, {tag: 'Sent', value: 2n},
  ]);
  const reply = ({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}});
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [reply(calls[0])], none, none]});
  assert.deepEqual(await first, {tag: 'Returned', value: 1});
  assert.deepEqual(client.pending().map(row => row.phase), [{tag: 'Sent', value: 1n}, {tag: 'Sent', value: 2n}]);
  const fourth = client.call(want, bytes(4), raw => raw[0]);
  await t.waitFor(() => assert.equal(calls.length, 4));
  const state = await storage.read();
  const [key, row] = Object.entries(state.queue).find(([, value]) => value.intent === fourth.intent);
  assert.equal(await storage.patch(state, {}, {[key]: {...row, intent: row.intent ^ 1n}}), true);
  const before = await storage.read();
  const outcomes = Promise.allSettled([second, third, fourth]);
  emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], calls.slice(1).map(reply), none, none]});
  await t.waitFor(() => assert.equal(client.state, 'Incompatible'));
  assert.deepEqual(await storage.read(), before);
  await client.close();
  assert.ok((await outcomes).every(result => result.value?.tag !== 'Returned'));
});

test('default-age sweep expires waiting intents in order, re-arms for later intents and spares dispatched work', async t => {
  let now = 100;
  const timers = new Map();
  const clock = {
    now: () => now, random: () => 0.5,
    set(fn, ms) { const id = Symbol(); timers.set(id, {fn, at: now + ms}); return id; },
    clear(id) { timers.delete(id); },
  };
  const fireDue = () => {
    for (const [id, entry] of [...timers]) {
      if (entry.at <= now) { timers.delete(id); entry.fn(); }
    }
  };
  const {client, storage, calls, emit} = await openOrdered(t, [want], 1, {'client.queue.age_ms': 50}, clock);
  const dispatched = client.call(want, bytes(1), raw => raw[0]);
  await t.waitFor(() => assert.equal(calls.length, 1));
  now = 110;
  const waiting1 = client.call(want, bytes(2), raw => raw[0]);
  await waiting1.stored;
  now = 125;
  const waiting2 = client.call(want, bytes(3), raw => raw[0]);
  await waiting2.stored;
  now = 160;
  fireDue();
  assert.deepEqual(await waiting1, {tag: 'Refused', value: {tag: 'Deadline'}});
  let settled2 = false;
  waiting2.then(() => { settled2 = true; });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(settled2, false);
  now = 175;
  fireDue();
  assert.deepEqual(await waiting2, {tag: 'Refused', value: {tag: 'Deadline'}});
  const {handle, epoch, position, send_id, arg} = calls[0];
  emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [{
    handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}},
  }], none, none]});
  assert.deepEqual(await dispatched, {tag: 'Returned', value: 1});
  assert.deepEqual((await storage.read()).queue, {});
});

test('Claim phase transitions cover blocked, retired, stale Revoked and managed unconfirmed cursor flush', async () => {
  const {OrderedDispatch} = await import(`${sdk.dir}/ordered.js`);
  const history = {hi: 0n, lo: 0n}, caller = {issuer: 1, subject: new Uint8Array(16)};
  const streamId = {t: 1n, n: 2n}, stream = sdk.streamHex(streamId);
  const makeQueue = (token, items) => {
    const fifo = new Fifo();
    for (const item of items) fifo.add(item);
    return {token, stream, lease: {lost: new Promise(() => {}), release: async () => {}}, items: fifo, records: items.length, width: 1};
  };
  const makeHarness = ({managed = false, items = [], allocated = 1n, settled = 0n, genesis = false} = {}) => {
    const retries = [], capacities = [], recovered = [], published = [];
    let failed = 0, pumps = 0;
    const queue = makeQueue(1n, items);
    for (const item of items) item.queue = queue;
    const streamRecord = {id: streamId, caller, next: 0n, retired: false, minter: 1n, sent: true,
      ordered: {token: 1n, epoch: 1n, genesis, history, branch: 0, settled, allocated}};
    const state = {
      caller, nextDelivery: 0n,
      stream: name => name === stream ? streamRecord : undefined,
      intent: key => items.find(i => i.key === key)?.record,
      nextDeliveryUnit(extra = 0) { const u = this.nextDelivery; this.nextDelivery += BigInt(extra + 1); return u; },
    };
    const host = {
      managed, canResume: () => true, caller: () => caller, now: () => 100n, clock: () => 100, deadline: () => 5000,
      current: () => true, gone: () => false, shareRequest: () => false, pump: () => { pumps++; },
      releaseLedger() {}, acquireLedger: () => undefined,
      rows: fn => fn(state), patch: () => true, send() {},
      retry(ms, fn) { retries.push({ms, fn}); },
      fail: async () => { failed++; }, fence: async () => {},
      capacity(s, p, req, rep) { capacities.push({s, p, req, rep}); },
      recovered(unit) { recovered.push(unit); return true; },
      resubscribe: async () => {}, undecided() {},
      queues: {
        allBusy: false, directDispatch: true,
        owned: () => [queue], updateScan() {},
        collectDispatch(out, needs) {
          const owed = [];
          for (const item of queue.items) if (item.record.delivery) owed.push(item);
          if (owed.length) return owed;
          out.push(queue);
          if (!queue.claim || queue.claim.phase === 'retired') needs.push(queue);
        },
        settleItem: () => true, present() {}, publish(item, outcome) { published.push({item, outcome}); },
        applySettlement(item, edits) { if (edits[item.key] === null) queue.items.delete(item); },
      },
    };
    const dispatch = new OrderedDispatch(host, false);
    dispatch.open(history, 0, {positions: 8});
    const claim = {
      queue, record: structuredClone(streamRecord), phase: 'claiming', auth: {ledger: {}, epoch: 0, caller, history, branch: 0},
      handle: undefined, cursor: undefined, reported: settled, unconfirmed: undefined,
      issueStamp: 0, issueAllocated: undefined, replyStamp: 0, replyThrough: undefined, dispatched: undefined, onceInFlight: undefined,
    };
    queue.claim = claim; dispatch.claimList.push(claim); dispatch.claiming = claim;
    return {dispatch, host, queue, claim, streamRecord, retries, capacities, recovered, published, get failed() { return failed; }, get pumps() { return pumps; }};
  };

  // claiming -> blocked (TooEarly) and retry clears owner
  const h1 = makeHarness();
  await h1.dispatch.control({tag: 'QueueReady', values: [streamId, 1n, {tag: 'TooEarly', value: 140n}]});
  assert.equal(h1.claim.phase, 'blocked');
  assert.equal(h1.claim.auth, undefined);
  assert.equal(h1.retries.length, 1);
  assert.equal(h1.retries[0].ms, 40);
  h1.retries[0].fn();
  assert.equal(h1.queue.claim, undefined);
  assert.equal(h1.failed, 0);

  // claiming -> blocked (QueueCapacity)
  const h2 = makeHarness();
  await h2.dispatch.control({tag: 'QueueReady', values: [streamId, 1n, {tag: 'QueueCapacity', values: [1n, 10n, 20n]}]});
  assert.equal(h2.claim.phase, 'blocked');
  assert.equal(h2.claim.auth, undefined);
  assert.equal(h2.capacities.length, 1);
  assert.equal(h2.failed, 0);

  // claiming -> retired (HistoryMissing)
  const item3 = {key: 'k0', durable: true, once: false, call: {}, record: {queue: 1n, key: 'q', order: 0n, intent: 1n, caller, want, args: bytes(1), at: 1, position: 1n, sent: true}};
  const h3 = makeHarness({items: [item3]});
  await h3.dispatch.control({tag: 'QueueReady', values: [streamId, 1n, {tag: 'HistoryMissing'}]});
  assert.equal(h3.claim.phase, 'retired');
  assert.equal(h3.claim.auth, undefined);
  assert.equal(h3.claim.record.retired, true);
  assert.equal(item3.record.delivery.outcome.tag, 'LocallyUnknown');
  assert.equal(h3.failed, 0);

  // Revoked on stale claim does NOT evict a replacement claiming owner; Revoked on active owner does
  const h4 = makeHarness();
  await h4.dispatch.control({tag: 'QueueReady', values: [streamId, 1n, {tag: 'Owned', values: [7n, {tag: 'Some', value: 0n}, {tag: 'Some', value: 1n}]}]});
  assert.equal(h4.claim.phase, 'owned');
  assert.equal(h4.claim.handle, 7n);
  const fakeItem = {inFlight: 99n};
  const replacement = {...h4.claim, phase: 'claiming', handle: undefined};
  h4.queue.claim = replacement;
  h4.dispatch.sends.add({id: 99n, claim: h4.claim, item: fakeItem, position: 1n, bytes: 10n, bytesNum: 10, once: false, seenStamp: 0});
  await h4.dispatch.control({tag: 'Revoked', value: 99n});
  assert.equal(h4.queue.claim, replacement);
  h4.queue.claim = h4.claim;
  h4.dispatch.sends.add({id: 100n, claim: h4.claim, item: fakeItem, position: 1n, bytes: 10n, bytesNum: 10, once: false, seenStamp: 0});
  await h4.dispatch.control({tag: 'Revoked', value: 100n});
  assert.equal(h4.queue.claim, undefined);
  assert.equal(h4.failed, 0);

  // Managed owned -> retired at unconfirmed preserves handle/cursor flush and owed receipt
  const item5 = {key: 'k1', durable: true, once: false, call: {}, record: {queue: 1n, key: 'q', order: 1n, intent: 2n, caller, want, args: bytes(5), at: 1, position: 1n}};
  const h5 = makeHarness({managed: true, items: [item5], settled: 0n, allocated: 1n});
  await h5.dispatch.control({tag: 'QueueReady', values: [streamId, 1n, {tag: 'Owned', values: [9n, {tag: 'Some', value: 0n}, {tag: 'Some', value: 0n}]}]});
  assert.equal(h5.claim.phase, 'owned');
  assert.equal(h5.claim.unconfirmed, 1n);
  h5.claim.cursor = 0n; h5.dispatch.markCursors();
  await h5.dispatch.pump({availableCallsNum: 8, availableBytesNum: 65536, frameMax: 65536, argumentMax: 65524, itemMax: 65524});
  assert.equal(h5.claim.phase, 'retired');
  assert.equal(h5.claim.handle, 9n);
  assert.deepEqual(h5.dispatch.cursors(4, false), [{handle: 9n, epoch: 1n, through: 0n}]);
  assert.equal(item5.record.delivery.outcome.tag, 'LocallyUnknown');
  await h5.dispatch.pump({availableCallsNum: 8, availableBytesNum: 65536, frameMax: 65536, argumentMax: 65524, itemMax: 65524});
  assert.equal(h5.recovered.length, 1);
  assert.equal(h5.queue.items.size, 0);
  assert.equal(h5.failed, 0);
});

test('memory and async Storage stay in parity including managedScope validation fail-closed', async t => {
  const asyncStorage = inner => ({
    version: inner.version,
    async read() { await Promise.resolve(); return inner.read(); },
    async write(state) { await Promise.resolve(); return inner.write(state); },
    async patch(scope, streams, queue) { await Promise.resolve(); return inner.patch(scope, streams, queue); },
    async lock(name, wait) { await Promise.resolve(); return inner.lock(name, wait); },
    async readImage(k) { await Promise.resolve(); return inner.readImage(k); },
    async writeImage(k, v) { await Promise.resolve(); return inner.writeImage(k, v); },
    async deleteImage(k) { await Promise.resolve(); return inner.deleteImage(k); },
    async clearImages() { await Promise.resolve(); return inner.clearImages(); },
  });
  const reply = ({handle, epoch, position, send_id, arg}) =>
    ({handle, epoch, position, send_id, result: {tag: 'Decided', value: {tag: 'Returned', value: arg}}});

  // 1. Happy-path parity across single + multi-row adjacent replies
  const runSequence = async storage => {
    const {client, calls, emit} = await openOrdered(t, [want], 8, undefined, undefined, storage);
    const p1 = client.call(want, bytes(10), raw => raw[0]);
    await t.waitFor(() => assert.equal(calls.length, 1));
    emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [reply(calls[0])], none, none]});
    const r1 = await p1;
    const p2 = client.call(want, bytes(20), raw => raw[0]);
    const p3 = client.call(want, bytes(30), raw => raw[0]);
    await t.waitFor(() => assert.equal(calls.length, 3));
    emit({tag: 'Batch', values: [2n, {tag: 'Holder'}, 0n, [], [], [], [reply(calls[1]), reply(calls[2])], none, none]});
    const [r2, r3] = await Promise.all([p2, p3]);
    const saved = await storage.read();
    const header = Object.values(saved.streams).find(s => s.ordered).ordered;
    await client.close();
    return {results: [r1, r2, r3], queueSize: Object.keys(saved.queue).length, settled: header.settled, allocated: header.allocated};
  };
  const memOut = await runSequence(new sdk.MemoryStorage());
  const asyncOut = await runSequence(asyncStorage(new sdk.MemoryStorage()));
  assert.deepEqual(memOut, asyncOut);
  assert.deepEqual(memOut, {
    results: [{tag: 'Returned', value: 10}, {tag: 'Returned', value: 20}, {tag: 'Returned', value: 30}],
    queueSize: 0, settled: 2n, allocated: 2n,
  });

  // 2. managedScope tamper fails closed identically on BOTH MemoryStorage and async Storage (settle & issue)
  for (const useAsync of [false, true]) {
    const inner = new sdk.MemoryStorage();
    const storage = useAsync ? asyncStorage(inner) : inner;
    const {client, calls, emit} = await openOrdered(t, [want], 8, undefined, undefined, storage);
    const p1 = client.call(want, bytes(7), raw => raw[0]);
    await t.waitFor(() => assert.equal(calls.length, 1));
    const snap = await inner.read();
    const [key, row] = Object.entries(snap.queue)[0];
    assert.equal(await inner.patch(snap, {}, {[key]: {...row, managedScope: 'tampered-scope'}}), true);
    const before = await inner.read();
    const settled = Promise.allSettled([p1]);
    emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [reply(calls[0])], none, none]});
    await t.waitFor(() => assert.equal(client.state, 'Incompatible'));
    assert.deepEqual(await inner.read(), before);
    await client.close();
    assert.notEqual((await settled)[0].value?.tag, 'Returned');
  }
});

test('MemoryLedger issueSingle and 1-row direct adjacent settle stay synchronous with zero Promises', async () => {
  const {OrderedDispatch} = await import(`${sdk.dir}/ordered.js`);
  const storage = new sdk.MemoryStorage(), state = sdk.fresh(1n);
  const history = {hi: 0n, lo: 0n}, caller = {issuer: 1, subject: new Uint8Array(16)};
  const streamId = {t: 1n, n: 3n}, stream = sdk.streamHex(streamId);
  state.caller = caller;
  state.directory.push(stream);
  state.streams[stream] = {id: streamId, caller, next: 0n, retired: false, minter: 1n, sent: false,
    ordered: {token: 1n, epoch: 1n, genesis: false, history, branch: 0}};
  await storage.write(state);
  const lease = await storage.lock('install', true);
  try {
    const ledger = storage[sdk.memoryLedger](state);
    const record = {queue: 1n, key: 'q', order: 0n, intent: 42n, caller, want, args: bytes(9), at: 1};
    const slot = ledger.admitOne(record, false);
    const fifo = new Fifo();
    const queue = {token: 1n, stream, lease, items: fifo, records: 1, width: 1};
    const item = {record, key: sdk.queueKey(1n, 0n), queue, call: {}, durable: true, once: false, memorySlot: slot};
    fifo.add(item);
    let sentOne = 0, directSettled = 0, dispatchedOne = 0, forgotten = 0, spent = 0;
    const host = {
      managed: false, canResume: () => true, caller: () => caller, now: () => 10n, clock: () => 10, deadline: () => 5000,
      current: () => true, gone: () => false, shareRequest: () => false, pump() {},
      acquireLedger: () => ledger, releaseLedger() {},
      sendOrderedOne() { sentOne++; },
      queues: {
        allBusy: false, directDispatch: true, owned: () => [queue], updateScan() {},
        dispatchedOne() { dispatchedOne++; },
        retainedFailure: () => null,
        forgetMemoryDirect() { forgotten++; },
      },
    };
    const dispatch = new OrderedDispatch(host, false);
    dispatch.open(history, 0, {positions: 8});
    const claim = {
      queue, record: state.streams[stream], phase: 'owned', auth: undefined, handle: 5n,
      cursor: undefined, reported: undefined, unconfirmed: undefined,
      issueStamp: 0, issueAllocated: undefined, replyStamp: 0, replyThrough: undefined, dispatched: undefined, onceInFlight: undefined,
    };
    queue.claim = claim; dispatch.claimList.push(claim);
    const win = {
      availableCallsNum: 8, availableBytesNum: 65536, frameMax: 65536, argumentMax: 65524, itemMax: 65524,
      nextSend: 0n, spendOrdered() { spent++; },
    };
    const pumped = dispatch.pump(win);
    assert.equal(pumped, undefined);
    assert.equal(sentOne, 1);
    assert.equal(dispatchedOne, 1);
    assert.equal(spent, 1);
    assert.equal(item.record.position, 0n);

    const frame = {tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [], [{
      handle: 5n, epoch: 1n, position: 0n, send_id: 0n,
      result: {tag: 'Decided', value: {tag: 'Returned', value: bytes(9)}},
    }], none, none]};
    const settled = dispatch.adjacent([frame], () => { throw new Error('directOne should bypass publish'); }, () => { directSettled++; });
    assert.equal(settled, true);
    assert.equal(directSettled, 1);
    assert.equal(forgotten, 1);
    assert.equal(claim.record.ordered.settled, 0n);
    assert.equal(claim.cursor, 0n);
    assert.equal(slot.live, false);

    // Tampered managedScope on a MemoryLedger slot fails closed on issueSingle
    let failed = 0;
    host.fail = async () => { failed++; };
    const record2 = {queue: 1n, key: 'q', order: 1n, intent: 43n, caller, want, args: bytes(8), at: 1, managedScope: 'scope-a'};
    const slot2 = ledger.admitOne(record2, false);
    slot2.managedScope = 'scope-b';
    const item2 = {record: record2, key: sdk.queueKey(1n, 1n), queue, call: {}, durable: true, once: false, memorySlot: slot2};
    fifo.delete(item); fifo.add(item2);
    await dispatch.pump(win);
    assert.equal(failed, 1);
    assert.equal(sentOne, 1);
  } finally { await lease.release(); }
});

for (const [name, waiting] of [
  ['its host has already read', link => { link.readyState = 2; setImmediate(link.closed); }],
  // One poll of the event loop reads the socket, after the submission that ended the silence.
  ['a stalled program has not read', link => setImmediate(() => { link.readyState = 2; link.closed(); })],
]) {
  test(`a Close ${name} leaves an idle once call for the next connection`, async t => {
    let us = 0;
    const clock = {now: () => Date.now(), random: () => 0, monotonicUs: () => us,
      set: (fn, ms) => setTimeout(fn, Math.min(ms, 1)), clear: id => clearTimeout(id)};
    for (const [code, kind] of [[1013, 'transact'], [1001, 'transact'], [1013, 'granted'], [1001, 'granted']]) {
      const once = {...want, recovery: kind === 'transact' ? {tag: 'Some', value: {tag: 'Unrecovered'}} : none}, links = [];
      const client = await sdk.Client.open({
        storage: new sdk.MemoryStorage(), clock, url: 'wss://service.invalid/', wants: [once], kinds: [kind],
        socket() {
          const at = links.length;
          const link = {readyState: 1, bufferedAmount: 0, calls: 0, close() {},
            closed: () => { link.readyState = 3; link.onclose({code}); },
            send(raw) {
              if (link.readyState !== 1) return;
              const frame = Frame.decode(raw), emit = reply => link.onmessage({data: Frame.encode(reply)});
              if (frame.tag === 'Hello') {
                emit({tag: 'Welcome', values: [{issuer: 1, subject: new Uint8Array(16)}, 1n,
                  {calls: 4n, byte_count: 65536n, share_calls: 4, share_bytes: 65536n}, 65536, 65536n,
                  bytes(3), 'test', 1024n, 14000000n, 5184000000n, {hi: 0n, lo: 0n}, 0,
                  {item_bytes: 65524, positions: 64, retained_bytes: 65536n}]});
                emit({tag: 'Placed', value: {tag: 'Ready', value: 0}});
              } else if (frame.tag === 'QueueResume') {
                const {stream, epoch, settled} = frame.value;
                emit({tag: 'QueueReady', values: [stream, epoch, {tag: 'Owned', values: [BigInt(at + 1), settled, settled]}]});
              } else if (frame.tag === 'Call') {
                for (const {tag, values: [, start]} of frame.values[0]) {
                  link.calls++;
                  // A connection the Runner has closed answers nothing.
                  if (link.dying) continue;
                  const value = {tag: 'Returned', value: start.arg};
                  if (tag === 'StreamStart') emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [{stream: start.stream, p: start.p, outcome: value}], [], [], none, none]});
                  else emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], [], [],
                    [{handle: start.handle, epoch: start.epoch, position: start.position, send_id: BigInt(link.calls - 1), result: {tag: 'OnceDecided', value}}], none, none]});
                }
              }
            }};
          links.push(link);
          queueMicrotask(() => link.onopen());
          return link;
        },
      });
      t.after(() => client.close());
      await client.whenReady();
      const submit = n => client.call(once, bytes(n), raw => raw[0]);
      assert.deepEqual(await submit(1), {tag: 'Returned', value: 1});
      await new Promise(done => setTimeout(done, 5));
      us += 30_000_000;
      links[0].dying = true;
      waiting(links[0]);
      assert.deepEqual(await submit(2), {tag: 'Returned', value: 2});
      assert.deepEqual(links.map(link => link.calls), [1, 1]);
    }
  });
}
