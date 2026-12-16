import assert from 'node:assert/strict';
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
    outcome.value.fill(255);
    ledger.commitReceipt(slots);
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

test('interleaved ordered replies advance each durable prefix through its last row', async t => {
  const storage = new sdk.MemoryStorage(), calls = [], none = {tag: 'None'};
  let emit, handle = 0n;
  const client = await sdk.Client.open({
    storage, url: 'wss://service.invalid/', wants: [want], kinds: ['transact'],
    socket() {
      const link = {close() {}, bufferedAmount: 0, send(raw) {
        const frame = Frame.decode(raw);
        if (frame.tag === 'Hello') {
          emit({tag: 'Welcome', values: [{issuer: 1, subject: new Uint8Array(16)}, 1n,
            {calls: 64n, byte_count: 65536n, share_calls: 64, share_bytes: 65536n}, 65536, 65536n,
            bytes(3), 'test', 1024n, 14000000n, 5184000000n, {hi: 0n, lo: 0n}, 0,
            {item_bytes: 65524, positions: 64, retained_bytes: 65536n}]});
          emit({tag: 'Placed', value: {tag: 'Ready', value: 0}});
        } else if (frame.tag === 'QueueResume') {
          const {stream, epoch, settled} = frame.value;
          emit({tag: 'QueueReady', values: [stream, epoch, {tag: 'Owned', values: [++handle, settled, settled]}]});
        } else if (frame.tag === 'Call') {
          for (const {values: [, start]} of frame.values[0]) calls.push({...start, send_id: BigInt(calls.length)});
        }
      }};
      emit = frame => link.onmessage({data: Frame.encode(frame)});
      queueMicrotask(() => link.onopen());
      return link;
    },
  });
  t.after(() => client.close());
  await client.whenReady();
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
