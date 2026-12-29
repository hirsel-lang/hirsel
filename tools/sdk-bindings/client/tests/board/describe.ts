import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import {bindDynamic, Client, decodeDescribe, type EventTransport, type SubscriptionCodec,
  type DescribeSchema, type DynamicRow, type Want} from '../../client/live.js';
import {MemoryStorage} from '../../client/memory.js';
import {Malformed, values} from '../../client/protocol/codec.js';

// The launcher’s browser_describe_golden law writes these bytes and checks them with Describe::read.
const golden = Buffer.from(readFileSync(new URL('./describe.hex', import.meta.url), 'utf8').trim(), 'hex');
const max = (1n << 64n) - 1n;
const {u32, u64, bytes, string} = values;
const u = (n: number) => u32.encode(n);
const w = (n: bigint) => u64.encode(n);
const b = (...n: number[]) => Uint8Array.of(...n);
const cat = (...chunks: Uint8Array[]) => Buffer.concat(chunks);
const blob = (...chunks: Uint8Array[]) => bytes.encode(cat(...chunks));
const name = (s: string) => string.encode(s);
const unit = b(3, 0, 0, 0, 0, 0);
const header = cat(u(0xffffffff), u(14), blob(), name('t'), w(1n), blob());
const tail = new Uint8Array(20);
const document = (...entries: Uint8Array[]) => cat(header, u(entries.length), ...entries, tail);
function simple(args = unit, path = 'm/test', kind = 0) {
  return cat(u(kind), name('\x03app@1/' + path + '()'), blob(args), blob(unit), u(0), w(0n), u(0), w(1n), w(2n), blob());
}

test('Describe v14 preserves Rust entry order, exact words, schema roles and both disclosure bytes', () => {
  const offset = cat(b(1), golden, b(2)).subarray(1, -1);
  const d = decodeDescribe(offset);
  offset.fill(0);
  assert.deepEqual(d.identity, {digest: new Uint8Array(32).fill(7), target: 'café', n_place: max});
  assert.deepEqual(d.kinds, ['query', 'transact', 'room', 'event']);
  assert.deepEqual(d.stubs.map(e => e.key), ['m/view', 'm/move', 'm/chat', 'm/news']);
  const [query, move, room, event] = d.stubs;
  assert.equal(query.kind, 'query');
  assert.equal(query.want.args_fp, 0x679b0e2adaf39430n);
  assert.equal(query.want.result_fp, 0x3f880858cf8f5db9n);
  assert.deepEqual(query.reads, {tag: 'Primary'});
  assert.deepEqual(query.slots.map(s => [s.name, s.kind, s.disclosed]), [['cards', 'table', true], ['count', 'cell', false]]);
  assert.deepEqual(query.slots[0].key.encode(1n), b(0,0,0,0,0,0,0,1));
  assert.deepEqual(query.slots[0].keyJson.encode(1n), w(1n));
  assert.deepEqual(query.slots[1].key.encode(undefined), b());
  assert.deepEqual(move.want.recovery, {tag: 'Some', value: {tag: 'Participating'}});
  assert.equal(move.result.decode(move.args.encode(max)), max);
  assert.equal(room.kind, 'room');
  assert.equal(room.room.messageMax, 64);
  assert.equal(event.kind, 'event');
  assert.deepEqual(event.slots.map(s => s.disclosed), [true, false]);
  assert.equal(event.payload.decode(name('news')), 'news');
});

test('Rust golden round-trips byte for byte through the decoded descriptors', () => {
  // This fixture uses only scalars, primary reads and empty metadata sections.
  const scalar = (s: DescribeSchema) => b(s.key ? 4 : 3, 0, 0, 0, 0, Number(s.root[0]));
  const d = decodeDescribe(golden);
  const entries = d.stubs.map(e => {
    const {identity, recovery, args_fp, result_fp} = e.want;
    const kind = ['compute', 'transact', 'query', 'granted', 'room', 'event'].indexOf(e.kind);
    let result: Uint8Array = scalar(e.result);
    if ('slots' in e) {
      const slots = cat(u(e.slots.length), ...e.slots.map(s => cat(name(s.name), u(s.kind === 'cell' ? 1 : 0),
        blob(s.kind === 'cell' ? b() : scalar(s.key)), blob(scalar(s.keyJson)), blob(scalar(s.row)), b(+s.disclosed))));
      if (e.kind === 'room') {
        const {state, message, peers, spokes, stateMax, messageMax} = e.room;
        result = cat(blob(result), blob(slots), blob(scalar(state)), blob(scalar(message)),
          u(peers), u(spokes), u(stateMax), u(messageMax));
      } else if (e.kind === 'event') {
        result = cat(name('hirsel.event.v1'), blob(result), slots, blob(scalar(e.payload)));
      } else result = cat(blob(result), slots);
    }
    const option = recovery.tag === 'None' ? u(0)
      : cat(u(1), u(['Recovered', 'Unrecovered', 'Participating'].indexOf(recovery.value.tag)));
    return cat(u(kind), blob(identity), blob(scalar(e.args)), blob(result), option, w(e.replyMax),
      e.kind === 'query' ? cat(u(1), u(0)) : u(0), w(args_fp), w(result_fp), blob(e.revision));
  });
  assert.deepEqual(cat(u(0xffffffff), u(14), blob(d.identity.digest), name(d.identity.target), w(d.identity.n_place),
    blob(d.revision), u(entries.length), ...entries, tail), golden);
});

test('Describe refuses every truncated prefix, invalid flags, invalid UTF-8 and surplus data', () => {
  for (let i = 0; i < golden.length; i++) assert.throws(() => decodeDescribe(golden.subarray(0, i)), Malformed, 'prefix ' + i);
  assert.throws(() => decodeDescribe(cat(golden, b(0))), /trailing/);
  // Offsets in the fixed fixture. Shortening a result must not borrow the next field.
  for (const [at, value, reason] of [
    [0, 0, /version/], [4, 12, /version/], [48, 0xff, /UTF-8/], [101, 6, /entry kind/],
    [109, 2, /identity/], [122, 0xff, /UTF-8/],
    [169, 0xff, /UTF-8/], [174, 5, /slot kind/], [182, 3, /role/], [192, 4, /role/],
    [208, 2, /disclosure/], [246, 255, /disclosure/], [247, 1, /recovery/], [259, 0, /reads option/],
    [263, 2, /reads/], [375, 0, /recovery option/], [379, 3, /recovery/], [673, 0, /fingerprint/],
    [golden.length - 4, 2, /sizing option/],
  ] as const) {
    const broken = Buffer.from(golden);
    broken[at] = value;
    assert.throws(() => decodeDescribe(broken), reason, 'offset ' + at);
  }
  const before = golden.subarray(0, 147), after = golden.subarray(247);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 246)), after)), /truncated/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), b(0)), after)), /truncated/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(0), b(0)), after)), /trailing/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(1)), after)), /retention tag/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(3)), after)), /retention tag/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(2), w(0n)), after)), /retention max_bytes/);
  assert.throws(() => decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(2), w(64n), b(0)), after)), /trailing/);
  const vol = decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(0)), after)).stubs[0];
  assert.equal(vol.kind, 'query');
  assert.deepEqual(vol.retention, {tag: 'Volatile'});
  const pin = decodeDescribe(cat(before, blob(golden.subarray(151, 247), u(2), w(65536n)), after)).stubs[0];
  assert.equal(pin.kind, 'query');
  assert.deepEqual(pin.retention, {tag: 'Pinnable', maxBytes: 65536n});
  for (const at of [8, 97, 137, 161, 165]) {
    const broken = Buffer.from(golden);
    broken.writeUInt32LE(0xffffffff, at);
    assert.throws(() => decodeDescribe(broken), Malformed);
  }
});

test('Describe bounds schema recursion, definition indices, tombstones and nested frames', () => {
  const record = (removed: number, ref: number) => cat(b(3), u(1), name('S'), u(0), b(0), u(1),
    b(removed), name('n'), b(6, 19), u(ref));
  const {args} = decodeDescribe(document(simple(record(0, 0)))).stubs[0];
  assert.deepEqual(args.decode(w(max)), {n: max});
  assert.deepEqual(args.encode({n: max}), w(max));
  for (const invalid of [record(2, 0), record(0, 1), cat(unit, b(0)), b(3,0,0,0,0,21,0),
    b(3,0,0,0,0,22), b(3,255,255,255,255,0), cat(b(3,0,0,0,0), new Uint8Array(513).fill(16), b(0))])
    assert.throws(() => decodeDescribe(document(simple(invalid))), Malformed);
  const limit = cat(b(3,0,0,0,0), new Uint8Array(512).fill(16), b(0));
  assert.equal(decodeDescribe(document(simple(limit))).stubs.length, 1);
});

test('Describe canonicalizes escaped names, rejects duplicate keys and honors Follower reads', () => {
  const d = decodeDescribe(document(simple(unit, 'a/b%2ec/%2f%25', 3), simple(unit, '__proto__/constructor')));
  assert.deepEqual(d.kinds, ['granted', 'compute']);
  assert.deepEqual(d.stubs.map(e => e.key), ['a.b%2Ec/%2F%25', '__proto__/constructor']);
  assert.throws(() => decodeDescribe(document(simple(), simple(unit, 'm/%74est'))), /duplicate/);
  for (const path of ['test', '/test', 'm/', 'm/%', 'm/%ff']) assert.throws(() => decodeDescribe(document(simple(unit, path))), Malformed);
  const follower = decodeDescribe(cat(golden.subarray(0, 263), u(1), w(max), golden.subarray(267))).stubs[0];
  assert.equal(follower.kind, 'query');
  assert.deepEqual(follower.reads, {tag: 'Follower', value: max});
});

test('Describe validates collections, HTTP, hooks, Place entry fingerprints and sizing', () => {
  const tables = cat(u(1), name('items'), u(5), u(2), b(6));
  const http = cat(u(1), name('get'), u(0), name('/'), blob(), u(1), name('id'), u(1), u(3),
    b(200, 0, 144, 1), w(1n), w(2n), w(3n), w(max), u(1), w(max), name('id'), blob(b(1)));
  const hook = (role: number) => cat(u(role), blob(b(1)), blob(), w(1n), w(max));
  const prefix = cat(header, u(0), tables, http, u(2), hook(0), hook(1));
  // CRC-64-AVRO of zero bytes is the seed.
  const fp = w(0xc15d213aa4d7a795n);
  const host = (suffix = 0) => cat(name('hub'), blob(b(1), fp, fp, b(suffix)), blob(), blob(), w(1n), w(1n), w(65536n), blob());
  const d = decodeDescribe(cat(prefix, u(1), host(), u(1), blob(u(1), b(9))));
  assert.equal(d.tables[0].kind, 'seqtable');
  assert.equal(d.bindings[0].errorStatus, 400);
  assert.equal(d.bindings[0].defaults[0].definition, max);
  assert.deepEqual(d.hooks.map(h => h.role), ['connect', 'disconnect']);
  assert.equal(d.hostEntries[0].name, 'hub');
  assert.deepEqual(d.sizing, Uint8Array.of(1,0,0,0,9));
  const badFp = host();
  badFp[16] ^= 1;
  for (const invalid of [cat(u(1), badFp, u(0)), cat(u(1), host(1), u(0)), cat(u(2), host(), host(), u(0)),
    cat(u(0), u(1), blob(u(2))), cat(u(0), u(1), blob(u(1), new Uint8Array(1 << 20)))])
    assert.throws(() => decodeDescribe(cat(prefix, invalid)), Malformed);
  assert.throws(() => decodeDescribe(cat(header, u(0), tables, http, u(2), hook(1), hook(0), u(0), u(0))), /hook/);
  assert.throws(() => decodeDescribe(cat(header, u(0), tables.subarray(0, -1), b(7), http, new Uint8Array(12))), /collection/);
  const invalidMethod = Buffer.from(http);
  invalidMethod.writeUInt32LE(5, 11);
  assert.throws(() => decodeDescribe(cat(header, u(0), tables, invalidMethod, new Uint8Array(12))), /HTTP method/);
});

test('dynamic bindings dispatch exact wants, typed arguments, projection codecs, rooms and events', async () => {
  const d = decodeDescribe(golden);
  const client = await Client.open({...d, url: 'ws://scripted', storage: new MemoryStorage(),
    socket: () => ({binaryType: '', onopen: null, onmessage: null, onclose: null, onerror: null, send() {}, close() {}})});
  try {
    let calls = 0;
    let projection: SubscriptionCodec<unknown, Record<string, DynamicRow>, Record<string, unknown>> | undefined;
    const transport: EventTransport = new Proxy(client, {get(target, method) {
      if (method === 'call') return (want: Want, args: Uint8Array, decode: (bytes: Uint8Array) => unknown) => {
        assert.equal(want, d.wants[1]);
        assert.deepEqual(args, w(max));
        calls++;
        return Promise.resolve({tag: 'Returned', value: decode(args)});
      };
      if (method === 'subscribe') return (want: Want, args: Uint8Array, codec: NonNullable<typeof projection>) => {
        assert.equal(want, d.wants[0]);
        assert.deepEqual(args, b());
        if (projection) assert.equal(codec, projection);
        projection = codec;
        const key = codec.key('cards', 1n);
        const row = codec.row({slot: 0, key: cat(u(5), key), value: {tag: 'Some', value: name('title')}});
        assert.deepEqual(row, {slot: 'cards', key: 1n, value: {tag: 'Some', value: 'title'}});
        assert.deepEqual(codec.encodeRow!('cards', key, row).raw, name('title'));
        assert.throws(() => codec.slot(2), Malformed);
        assert.throws(() => codec.key('unknown', 0), Malformed);
        calls++;
      };
      if (method === 'room') return (...[want, , , , room]: Parameters<EventTransport['room']>) => {
        assert.equal(want, d.wants[2]);
        assert.equal(room.message.decode(name('hello')), 'hello');
        calls++;
      };
      if (method === 'subscribeEvent') return (...[want, topic, payload]: Parameters<EventTransport['subscribeEvent']>) => {
        assert.equal(want, d.wants[3]);
        assert.deepEqual(topic, w(9n));
        assert.equal(payload(name('payload')), 'payload');
        calls++;
      };
      return Reflect.get(target, method);
    }});
    const api = bindDynamic(d, transport);
    assert.deepEqual(await api.call('m/move', max), {tag: 'Returned', value: max});
    api.subscribe('m/view', undefined);
    api.subscribe('m/view', undefined);
    api.room('m/chat', undefined);
    api.subscribe('m/news', 9n);
    assert.throws(() => api.call('m/view', undefined), TypeError);
    assert.throws(() => api.subscribe('m/move', 1n), TypeError);
    assert.throws(() => api.room('missing', undefined), TypeError);
    assert.equal(calls, 5);
  } finally { await client.close(); }
});
