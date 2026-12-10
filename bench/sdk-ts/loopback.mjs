// One Node process, the generated packed-consumer bindings, and an in-process Wire peer.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {PerformanceObserver, performance} from 'node:perf_hooks';
import {pathToFileURL} from 'node:url';
import {getHeapStatistics} from 'node:v8';

const [directory, workload] = process.argv.slice(2);
const kit = pathToFileURL(directory + '/');
const load = name => import(new URL(name, kit));
const {Client} = await load('client/live.js');
const {MemoryStorage} = await load('client/memory.js');
const {Frame} = await load('client/protocol/frame.js');
const {bind, identity, kind, want} = await load('generated/entries.js');
const payload = await readFile(new URL('payload.bin', kit));
const split = 4 + payload.readUInt32LE(0);
const replies = [payload.subarray(4, split), payload.subarray(split + 4, split + 4 + payload.readUInt32LE(split))];
const transact = workload === 'transact';
assert.ok(transact || workload === 'compute');
const slot = transact ? 3 : 0;
const depth = 32;
let answered = 0;
function socket() {
  const grant = {calls: 0n, byte_count: 0n, share_calls: depth, share_bytes: 262144n};
  function emit(frame) {
    const data = Frame.encode(frame);
    queueMicrotask(() => peer.onmessage({data}));
  }
  const peer = {
    close() {},
    send(bytes) {
      const frame = Frame.decode(bytes);
      if (frame.tag === 'Hello') {
        emit({tag: 'Welcome', values: [{issuer: 2, subject: new Uint8Array(16)}, 1n, grant, 262144,
          262144n, identity.digest, identity.target, identity.n_place, 14000000n, 5184000000n, {hi: 0n, lo: 0n}, 0]});
        for (let i = 0; i < want.length; ++i) emit({tag: 'Placed', value: {tag: 'Ready', value: i}});
      } else if (frame.tag === 'Window') {
        const [epoch, demand, spent, used] = frame.values;
        const calls = spent + BigInt(demand.calls), size = used + demand.byte_count;
        if (calls > grant.calls || size > grant.byte_count) {
          if (calls > grant.calls) grant.calls = calls;
          if (size > grant.byte_count) grant.byte_count = size;
          emit({tag: 'Credit', values: [epoch, grant]});
        }
      } else if (frame.tag === 'Ping') {
        emit({tag: 'Pong', value: frame.value});
      } else {
        assert.equal(frame.tag, 'Call');
        const [calls, local] = frame.values;
        assert.equal(local.length, 0);
        const done = calls.map(item => {
          assert.equal(item.slot, slot);
          answered++;
          return {stream: item.stream, p: item.p, outcome: {tag: 'Returned', value: replies[Number(transact)]}};
        });
        emit({tag: 'Batch', values: [1n, {tag: 'Holder'}, 0n, [], done, []]});
      }
    },
  };
  queueMicrotask(() => peer.onopen());
  return peer;
}
const client = await Client.open({url: 'ws://loopback', wants: want, kinds: kind, identity,
  storage: new MemoryStorage(), credential: async () => new Uint8Array(16), socket});
const turn = () => new Promise(resolve => setImmediate(resolve));
try {
  await client.whenReady();
  const api = bind(client).call.modules.packed_consumer.entries;
  const entry = transact ? api.packed_recovered : api.packed_reply;
  async function cohort(count) {
    let next = 0;
    async function worker() {
      while (next++ < count) {
        const result = await entry(undefined);
        const reply = transact ? result.value.value : result.value;
        if (result.tag !== 'Returned' || (transact && result.value.tag !== 'Ok') || reply.tag !== 'Value' ||
            reply.values[0].tag !== 'Some' || reply.values[0].value.tag !== 'None' ||
            reply.values[1] !== 9007199254740993n) throw Error('incorrect Wire reply');
      }
    }
    await Promise.all(Array.from({length: depth}, worker));
  }
  await cohort(4096);
  await turn();
  const collections = [];
  const observer = new PerformanceObserver(list => collections.push(...list.getEntries()));
  observer.observe({entryTypes: ['gc']});
  const allocated = () => getHeapStatistics().total_allocated_bytes;
  const before = allocated();
  assert.ok(Number.isFinite(before), 'Node must expose V8 total_allocated_bytes (use Node 25.2.1)');
  const startUs = Number(process.hrtime.bigint() / 1000n);
  const cpu = process.cpuUsage(), start = performance.now(), calls = 16384;
  await cohort(calls);
  const endUs = Number(process.hrtime.bigint() / 1000n);
  const end = performance.now(), used = process.cpuUsage(cpu), after = allocated();
  await turn();
  collections.push(...observer.takeRecords());
  observer.disconnect();
  assert.equal(answered, calls + 4096);
  const gc = collections.filter(e => e.startTime >= start && e.startTime < end);
  console.log(JSON.stringify({workload, depth, calls, start_us: startUs, end_us: endUs, cpu_us_per_call: (used.user + used.system) / calls,
    allocated_heap_bytes_per_call: (after - before) / calls, gc_per_call: gc.length / calls,
    gc_us_per_call: gc.reduce((sum, e) => sum + e.duration, 0) * 1000 / calls,
    calls_per_second: calls * 1000 / (end - start)}));
} finally {
  await client.close();
}
