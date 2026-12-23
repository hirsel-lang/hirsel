import assert from 'node:assert/strict';
import {join} from 'node:path';
import {after, test} from 'node:test';
import {loadRuntime} from '../../../../core/programs/runner/tests/client.mjs';

const sdk = await loadRuntime();
after(sdk.dispose);
const {Inbox} = await import(join(sdk.dir, 'inbox.js'));
const {Frame} = await import(join(sdk.dir, 'protocol/frame.js'));
const none = {tag: 'None'};
const high = 0xfedcba9876543210n;
const grant = {calls: high, byte_count: high + 1n, share_calls: 32, share_bytes: high + 2n};
const returned = n => ({tag: 'Returned', value: Uint8Array.of(n)});
const ordered = (version, ...results) => ({
  tag: 'Batch', values: [version, {tag: 'Holder'}, high, [], [], [], results.map((n, i) => ({
    send_id: high + BigInt(i), handle: high + 1n, epoch: high + 2n, position: high + 3n,
    result: {tag: i % 2 ? 'OnceDecided' : 'Decided', value: returned(n)},
  })), {tag: 'Some', value: grant}, none],
});

function receiver(handlers) {
  const turns = [];
  const receive = new Inbox().receiver(1, Frame, 65536n, 65536, {
    schedule: turn => turns.push(turn), invalid: assert.fail, capacity: assert.fail, frame: assert.fail, ...handlers,
  });
  return {
    send(data) { receive({data}); },
    drain() {
      assert.equal(turns.length, 1);
      return turns.shift()();
    },
  };
}

test('one synchronous drain delivers each reply immediately and leaves its payload owned across pool reuse', () => {
  const outputs = [];
  let expected;
  const inbox = receiver({settle(frames) {
    assert.deepEqual(frames, [expected]);
    for (const row of frames[0].values[6]) outputs.push(row.result.value.value);
  }});
  for (const frame of [ordered(high, 7), ordered(high + 1n, 8, 9, 10, 11), ordered(high + 2n, 12)]) {
    expected = frame;
    const raw = Frame.encode(frame);
    const wire = new Uint8Array(raw.length + 6).fill(255);
    wire.set(raw, 3);
    inbox.send(wire.subarray(3, -3));
    assert.equal(inbox.drain(), undefined);
    assert.deepEqual(outputs.at(-1), frame.values[6].at(-1).result.value.value);
    wire.fill(0);
  }
  assert.deepEqual(outputs.map(bytes => [...bytes]), [[7], [8], [9], [10], [11], [12]]);
  for (const bytes of outputs) assert.equal(bytes.buffer.byteLength, 1);
});

test('async settlement preserves reply boundaries, credit fallback and valid progress before malformed input', async () => {
  const stream = {stream: {t: high, n: 9n}, p: 2n, outcome: returned(2)};
  const legacy = {tag: 'Batch', values: [2n, {tag: 'Reader'}, high, [], [stream], [], [], none, none]};
  const credit = {tag: 'Credit', values: [7n, grant]};
  const ping = {tag: 'Ping', value: high};
  const events = [];
  const inbox = receiver({
    async settle(frames) {
      await Promise.resolve();
      events.push(structuredClone(frames));
    },
    credit(...args) { events.push(args); return false; },
    async frame(frame) {
      await Promise.resolve();
      events.push(structuredClone(frame));
    },
    invalid() { events.push('invalid'); },
  });
  const a = ordered(1n, 1), b = ordered(3n, 3), c = ordered(4n, 4), d = ordered(5n, 5);
  for (const frame of [a, legacy, b, credit, c, ping, d]) inbox.send(Frame.encode(frame));
  inbox.send(Frame.encode(ordered(6n, 6)).slice(0, -1));
  inbox.send(Frame.encode(ordered(7n, 7)));
  const done = inbox.drain();
  assert.deepEqual(events, []);
  await done;
  assert.deepEqual(events, [[a], [legacy], [b], [7n, high, high + 1n, 32, high + 2n], credit, [c], ping, [d], 'invalid']);
});

test('colliding counter values stay exact across clients, credits and reply rows', () => {
  const events = [];
  const handlers = {settle(frames) { events.push(structuredClone(frames)); }};
  const peers = [receiver(handlers), receiver(handlers)];
  const counters = [0n, 256n, 0n, 0xffffffffn, 0xffn, 0x1000000ffn, 0xffffffffffffffffn];
  const frames = counters.map((counter, i) => {
    const frame = ordered(counter, i, i + 1);
    frame.values[6][0].send_id = counter;
    frame.values[6][1].position = counter;
    frame.values[7].value = {...grant, calls: counter, share_bytes: counter};
    return frame;
  });
  for (const [i, frame] of frames.entries()) {
    const peer = peers[i % 2];
    peer.send(Frame.encode(frame));
    assert.equal(peer.drain(), undefined);
  }
  assert.deepEqual(events, frames.map(frame => [frame]));
});

test('native reply reads respect view offsets, payload boundaries and truncated trailers', () => {
  const events = [];
  const inbox = receiver({
    settle(frames) {
      for (const frame of frames) {
        for (const row of frame.values[6]) {
          const value = row.result.value.value;
          assert.equal(value.buffer.byteLength, value.length);
          events.push(structuredClone(value, {transfer: [value.buffer]}));
        }
      }
    },
    invalid() { events.push('invalid'); },
  });
  const frame = ordered(high, 1, 2, 3, 4);
  const payloads = [0, 64, 65, 257].map(n => Uint8Array.from({length: n}, (_, i) => n + i));
  frame.values[6].forEach((row, i) => { row.result.value.value = payloads[i]; });
  const raw = Frame.encode(frame);
  const wire = new Uint8Array(raw.length + 10).fill(255);
  wire.set(raw, 5);
  inbox.send(wire.subarray(5, -5));
  inbox.send(raw.slice().buffer);
  inbox.send(wire.subarray(5, -6));
  assert.equal(inbox.drain(), undefined);
  assert.deepEqual(events, [...payloads, ...payloads, 'invalid']);
});

const {callApp, ConflictClass, selectOffer} = await import(join(sdk.dir, 'app.js'));
const bytes16 = n => new Uint8Array(16).fill(n);
const session = {issuer: bytes16(1), caller: bytes16(2), session: bytes16(3), grant: bytes16(4), until_ms: high};
const scope = {
  tenant: 'tenant', alias: 'demo', install_id: bytes16(5), revision: bytes16(6), root: bytes16(7),
  release: none, member: 'api', birth: 2n, activation: 3n, generation: 4n, digest: new Uint8Array(32).fill(8),
};
const offers = ['one', 'two'].map((key, index) => ({
  key, member: 'api', interface: 'items', identity: Uint8Array.of(3, 42), limit: index + 1,
}));
function intent(key) {
  const {identity, interface: iface} = selectOffer(scope.member, offers, {...offers[0], key});
  return structuredClone({grant: session, selection: {scope, key, interface: iface, identity},
    args: new TextEncoder().encode('{"grant":"two","key":"two","caller":"other"}')});
}

function reopen(records) {
  return {
    async begin(operation, input) {
      const key = operation.toString();
      if (!records.has(key)) records.set(key, structuredClone({intent: input, request: null}));
      return structuredClone(records.get(key));
    },
    async issued(operation, request) {
      const row = records.get(operation.toString());
      assert.equal(row.request, null);
      row.request = request.slice();
    },
  };
}

test('App dispatch after a lost reply and restart cannot mint a second request or change its intent', async () => {
  const records = new Map(), receipts = new Map(), asks = [];
  const operation = bytes16(11), request = bytes16(22), input = intent('one');
  const operator = async ({tag, values}) => {
    asks.push(tag);
    const saved = records.get(operation.toString());
    assert.deepEqual(saved.intent, input);
    if (tag === 'AppIssueAsk') {
      assert.deepEqual(values, [session, operation, input.selection, input.args]);
      return {tag: 'AppRequestAnswer', value: request};
    }
    assert.deepEqual(saved.request, request);
    assert.deepEqual(values, [session, input.selection, request, input.args]);
    const id = values[2].toString();
    if (!receipts.has(id)) {
      receipts.set(id, Uint8Array.of(82));
      throw new Error('lost dispatch reply');
    }
    return {tag: 'AppResultAnswer', value: receipts.get(id)};
  };
  await assert.rejects(callApp(reopen(records), operator, operation, input), /lost dispatch reply/);
  for (const change of [
    i => i.grant.grant.fill(10), i => i.grant.session.fill(10), i => i.selection.scope.install_id.fill(10),
    i => i.selection.scope.birth++, i => i.selection.scope.digest.fill(10), i => i.selection.key = 'two',
    i => i.selection.interface = 'other', i => i.selection.identity.fill(0), i => i.args.fill(0),
  ]) {
    const changed = structuredClone(input);
    change(changed);
    await assert.rejects(callApp(reopen(records), operator, operation, changed), ConflictClass);
  }
  assert.deepEqual(await callApp(reopen(records), operator, operation, input), Uint8Array.of(82));
  assert.deepEqual(asks, ['AppIssueAsk', 'AppDispatchAsk', 'AppDispatchAsk']);
  assert.deepEqual([...receipts.keys()], [request.toString()]);
});

test('App lost issuance recovers the first request and cannot dispatch on conflict, malformed ID or failed commit', async () => {
  const records = new Map(), op = bytes16(13), input = intent('one');
  const issued = new Map(), sent = [];
  const operator = async ({tag, values}) => {
    const saved = records.get(op.toString());
    assert.deepEqual(saved.intent, input);
    sent.push(tag);
    if (tag === 'AppDispatchAsk') {
      const request = issued.get(op.toString());
      assert.deepEqual(saved.request, request);
      assert.deepEqual(values, [session, input.selection, request, input.args]);
      return {tag: 'AppResultAnswer', value: Uint8Array.of(5)};
    }
    assert.deepEqual(values, [session, op, input.selection, input.args]);
    const operation = values[1].toString();
    if (!issued.has(operation)) {
      issued.set(operation, bytes16(14 + issued.size));
      throw new Error('lost issue reply');
    }
    const id = issued.get(operation);
    return {tag: 'AppRequestAnswer', value: sent.length === 2 ? id.slice(1) : id};
  };
  await assert.rejects(callApp(reopen(records), operator, op, input), /lost issue reply/);
  assert.equal(records.get(op.toString()).request, null);
  await assert.rejects(callApp(reopen(records), operator, op, {...input, args: Uint8Array.of(6)}), ConflictClass);
  await assert.rejects(callApp(reopen(records), operator, op, input), /InvalidAppId/);
  const broken = {...reopen(records), async issued() { throw new Error('disk full'); }};
  await assert.rejects(callApp(broken, operator, op, input), /disk full/);
  assert.equal(records.get(op.toString()).request, null);
  const journal = reopen(records);
  const result = await callApp({...journal, async issued(operation, request) {
    await Promise.resolve();
    await journal.issued(operation, request);
  }}, operator, op, input);
  assert.deepEqual(result, Uint8Array.of(5));
  assert.deepEqual(issued, new Map([[op.toString(), bytes16(14)]]));
  assert.deepEqual(sent, [...Array(4).fill('AppIssueAsk'), 'AppDispatchAsk']);
});

test('App keys sharing a callable cannot inherit sibling consent or authority claimed by the payload', async () => {
  const records = new Map(), effects = [], allowed = new Set(['one', 'two']);
  const operator = async ({tag, values}) => {
    assert.deepEqual(values[0], session);
    const choice = values[tag === 'AppIssueAsk' ? 2 : 1];
    if (!allowed.has(choice.key) || choice.scope.member !== 'api') throw new Error('Denied');
    if (tag === 'AppIssueAsk') return {tag: 'AppRequestAnswer', value: bytes16(values[1][0] + 20)};
    const row = selectOffer('api', offers, choice);
    effects.push([choice.key, values[2][0]]);
    return {tag: 'AppResultAnswer', value: Uint8Array.of(row.limit)};
  };
  const invoke = (n, input) => callApp(reopen(records), operator, bytes16(n), input);
  assert.deepEqual(await invoke(1, intent('one')), Uint8Array.of(1));
  assert.deepEqual(await invoke(2, intent('two')), Uint8Array.of(2));
  allowed.delete('one');
  await assert.rejects(invoke(1, intent('one')), /Denied/);
  const added = intent('two');
  added.selection.scope.member = 'worker';
  await assert.rejects(invoke(3, added), /Denied/);
  assert.deepEqual(await invoke(4, intent('two')), Uint8Array.of(2));
  assert.deepEqual(effects, [['one', 21], ['two', 22], ['two', 24]]);
});

test('an App offer list is refused unless it follows encoded identity order without duplicates', () => {
  // Identity lengths order by their encoded bytes, so 255 (ff 01) follows 1024 (80 08).
  const rows = [['z', 'z', 127, 3], ['z', 'z', 128, 3], ['z', 'z', 256, 3], ['z', 'z', 256, 4], ['z', 'z', 1024, 3],
    ['z', 'z', 255, 3], ['z', 'aa', 256, 3], ['aa', 'z', 256, 3]].map(([key, iface, length, byte], limit) => ({
    key, interface: iface, member: 'api', identity: new Uint8Array(length).fill(byte), limit,
  }));
  for (const row of rows) assert.equal(selectOffer('api', rows, structuredClone(row)), row);
  for (let i = 1; i < rows.length; i++) {
    const swapped = rows.with(i - 1, rows[i]).with(i, rows[i - 1]);
    assert.throws(() => selectOffer('api', swapped, rows[0]), /UnorderedBinding/);
  }
  assert.throws(() => selectOffer('api', [...rows, {...rows.at(-1), limit: 99}], rows[0]), /DuplicateBinding/);
  assert.throws(() => selectOffer('other', rows, rows[0]), /WrongMember/);
  assert.throws(() => selectOffer('api', rows, {...rows[0], key: 'new'}), /MissingBinding/);
});

test('a named payload writes its fields in declared order and refuses missing, extra or positional ones', async () => {
  const {makeCodec} = await import(join(sdk.dir, 'protocol/codec.js'));
  const payment = fields => makeCodec([19, 0], [{kind: 1, body: [{name: 'Pay', fields}]}]);
  const source = {name: 'source', type: [5]}, destination = {name: 'destination', type: [5]};
  const pay = payment([source, destination]);
  const value = {destination: 91, source: 17}, bytes = Uint8Array.of(0, 0, 0, 0, 17, 0, 0, 0, 91, 0, 0, 0);
  assert.deepEqual(pay.encode({tag: 'Pay', value}), bytes);
  assert.deepEqual(pay.decode(bytes), {tag: 'Pay', value});
  for (const bad of [[17, 91], {source: 17}, {...value, extra: 4}]) assert.throws(() => pay.encode({tag: 'Pay', value: bad}));
  assert.throws(() => pay.encode({tag: 'Pay', value, values: [91, 17]}));
  assert.throws(() => payment([source, source]));
  assert.throws(() => payment([source, [5]]));
});

test('a getter that encodes another frame leaves the outer frame intact', () => {
  let inner;
  const outer = Frame.encode({tag: 'Ping', get value() {
    inner = Frame.encode({tag: 'Pong', value: 99n});
    return 42n;
  }});
  assert.throws(() => Frame.encode({tag: 'Ping', get value() { throw Error('stop'); }}), /stop/);
  Frame.encode({tag: 'Ping', value: 0n});
  assert.equal(Buffer.from(outer).toString('hex'), '110000002a00000000000000');
  assert.equal(Buffer.from(inner).toString('hex'), '120000006300000000000000');
});
