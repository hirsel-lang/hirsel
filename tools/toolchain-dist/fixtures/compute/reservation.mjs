import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {PerformanceObserver, performance} from 'node:perf_hooks';
import v8 from 'node:v8';
import vm from 'node:vm';
import {load} from './reservation-sdk/index.js';
import {digest} from './reservation-sdk/artifact.js';
import {load as loadOracle} from './reservation-oracle/index.js';
import {digest as oracleDigest} from './reservation-oracle/artifact.js';
import {makeCodec} from './reservation-sdk/codec.js';
const wasm = await readFile(new URL('./reservation.wasm', import.meta.url));
const module = new WebAssembly.Module(wasm);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const binding = await load(wasm, {digest});
const oracle = await loadOracle(await readFile(new URL('./reservation-oracle/compute.wasm', import.meta.url)), {digest: oracleDigest});
const limits = {bytes: 1_000_000n, steps: 10_000_000n};
const octets = text => new TextEncoder().encode(text);
const terms = {
    id: {coordinator: octets('coordinator'), order_id: 1n, leg: 0},
    participant: octets('participant'), resource_key: octets('resource'), unit: octets('usd'),
    side: {tag: 'Credit'}, amount: 7n, expires_at: 10n,
};
const expected = oracle.call.modules.client.entries.expected(limits);
assert.equal(expected.tag, 'Returned');
const {descriptor} = JSON.parse(new TextDecoder().decode(WebAssembly.Module.customSections(module, 'hirsel.compute.v2')[0]));
const [entry] = descriptor.entries;
assert.deepEqual(entry.path, ['client', 'amount']);
const {root, definitions} = entry.parameters[0];
const codec = makeCodec(root, definitions);
assert.deepEqual(codec.encode(terms), expected.value);
const amount = Uint8Array.of(7, 0, 0, 0, 0, 0, 0, 0);
const dest = new Uint8Array(4096);
const into = (f, frame) => {
    const n = f(dest, frame, limits);
    return typeof n === 'number' ? {tag: 'Returned', value: dest.slice(0, n)} : n;
};
assert.deepEqual(into(binding.rawInto.modules.client.entries.amount, expected.value), {tag: 'Returned', value: amount});
// After warm-up, steady-state encoded calls allocate nothing on the JS heap: a
// per-call object of even 16 bytes would fill new space and force scavenges.
assert.ok(!descriptor.mapKey, 'the allocation law needs an artifact without a Map key');
const out = new Uint8Array(8);
const step = () => binding.rawInto.modules.client.entries.amount(out, expected.value, limits);
for (let i = 0; i < 20_000; i++) step();
const youngBytes = () => v8.getHeapSpaceStatistics().find(space => space.space_name === 'new_space').space_used_size;
// Empty the young generation so warm-up garbage cannot force a collection
// inside the measured loop, then count only collections that start in it.
v8.setFlagsFromString('--expose-gc');
vm.runInNewContext('gc')();
const starts = [];
const observer = new PerformanceObserver(list => { for (const entry of list.getEntries()) starts.push(entry.startTime); });
observer.observe({entryTypes: ['gc']});
const calls = 1_000_000;
const before = youngBytes();
const opened = performance.now();
let written = 0;
for (let i = 0; i < calls; i++) written += step();
const closed = performance.now();
const grown = youngBytes() - before;
await new Promise(resolve => setTimeout(resolve, 10));
observer.disconnect();
const collections = starts.filter(at => at >= opened && at <= closed).length;
assert.equal(written, amount.length * calls);
assert.deepEqual(out, amount);
assert.ok(collections === 0 && grown < calls,
    `${calls} steady rawInto calls caused ${collections} collections and ${grown} young bytes`);
console.log(`dist: ${calls} steady rawInto calls allocated ${grown} young bytes with ${collections} collections`);
assert.deepEqual(binding.call.modules.client.entries.amount(terms, limits), {tag: 'Returned', value: 7n});
assert.deepEqual(into(oracle.rawInto.modules.client.entries.echo, expected.value), expected);
assert.deepEqual(oracle.call.modules.client.entries.echo(terms, limits), {tag: 'Returned', value: terms});
await writeFile(new URL('./reservation-parity.json', import.meta.url), JSON.stringify(['amount', 'echo'].map(name => ({
    export: entry.definition.replace(/amount$/, name), input: Buffer.from(expected.value).toString('hex'),
}))));
