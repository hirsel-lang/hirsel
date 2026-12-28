import assert from 'node:assert/strict';
import {createHash, webcrypto} from 'node:crypto';
import {readFile, writeFile} from 'node:fs/promises';
import {load} from './sdk/index.js';
import {makeCodec} from './sdk/codec.js';
import {digest} from './sdk/artifact.js';
import {digest as renamedDigest} from './renamed/artifact.js';
import {digest as nextDigest} from './next/artifact.js';
import {digest as mapDigest} from './map-free/artifact.js';
import {load as mapFree} from './map-free/index.js';
const bytes = await readFile(new URL('./sdk/compute.wasm', import.meta.url));
const changed = await readFile(new URL('./renamed/compute.wasm', import.meta.url));
const supplied = Uint8Array.from(bytes);
const loading = load(supplied, {digest, crypto: webcrypto});
supplied.fill(0);
const binding = await loading;
const other = await load(changed, {digest: renamedDigest, crypto: webcrypto});
const descriptor = bytes => JSON.parse(new TextDecoder().decode(
    WebAssembly.Module.customSections(new WebAssembly.Module(bytes), 'hirsel.compute.v2')[0])).descriptor;
const limits = {bytes: 1_000_000n, steps: 10_000_000n};
const withoutMap = await readFile(new URL('./map-free/compute.wasm', import.meta.url));
assert.equal(descriptor(withoutMap).mapKey, false);
assert.equal(descriptor(bytes).mapKey, true);
assert.equal(descriptor(bytes).wireBytes, 1048576);
assert.equal(descriptor(bytes).maxNodes, 1048576);
const sha = data => createHash('sha256').update(data).digest('hex');
const nextBytes = await readFile(new URL('./next/compute.wasm', import.meta.url));
assert.equal(digest, sha(bytes));
assert.equal(nextDigest, sha(nextBytes));
assert.notEqual(digest, nextDigest);
const next = await load(new Response(nextBytes), {digest: nextDigest, crypto: webcrypto});
for (const [sdk, binary, answer, helper] of [[binding, bytes, 41, 'first'], [next, nextBytes, 42, 'second']]) {
    const {leaf, ratio} = sdk.call.modules.labels.modules.apply.entries;
    assert.deepEqual(leaf(limits), {tag: 'Returned', value: answer});
    const {causes: [cause]} = ratio(0, limits);
    assert.equal(cause.kind, 'Division');
    assert.equal(cause.definition, 'app.example/compute_dx@1/labels/apply/' + helper);
    assert.equal(cause.offset, descriptor(binary).sites[cause.site - 1][1]);
    const {batch} = sdk.call.modules.ledger.entries;
    for (const [limit, kind] of [['steps', 'OutOfTime'], ['bytes', 'Capacity']]) {
        const failed = batch([Uint8Array.of(7)], {...limits, [limit]: 0n});
        assert.equal(failed.tag, 'Failed');
        assert.equal(failed.causes[0].kind, kind);
    }
}
const {instantiate} = WebAssembly;
let instances = 0;
WebAssembly.instantiate = (...args) => { instances++; return instantiate(...args); };
try {
    const options = {digest, crypto: webcrypto};
    await assert.rejects(load(bytes), /compute digest required/);
    const flipped = Buffer.from(bytes);
    flipped[0] ^= 1;
    await assert.rejects(load(flipped, options), /artifact digest mismatch/);
    await assert.rejects(load(nextBytes, options), /artifact digest mismatch/);
    for (const name of ['result-type', 'entry-path', 'wire-limit', 'map-free']) {
        const {digest} = await import('./' + name + '/artifact.js');
        const binary = await readFile(new URL('./' + name + '/compute.wasm', import.meta.url));
        assert.equal(digest, sha(binary));
        await assert.rejects(load(binary, {digest, crypto: webcrypto}), /interface digest mismatch/);
    }
    const empty = bytes.subarray(0, 8);
    const imported = Buffer.concat([empty, Buffer.from([2,8,1,1,109,1,110,2,0,1])]);
    const repeated = Buffer.concat([bytes, Buffer.from('\x00\x12\x11hirsel.compute.v2')]);
    const wrongExport = Buffer.from(bytes);
    wrongExport.write('hc_bad', bytes.indexOf('hc_run'));
    const wrongSignature = Buffer.from(bytes);
    const index = name => bytes.indexOf(name) + name.length + 1;
    const at = index('hc_control'), end = index('hc_detail');
    // Exchange export indices without changing either function's body.
    assert.ok(bytes[at] < 128 && bytes[end] < 128);
    [wrongSignature[at], wrongSignature[end]] = [bytes[end], bytes[at]];
    for (const [binary, reason] of [[imported, /imports forbidden/], [empty, /missing compute descriptor/],
        [repeated, /repeated compute descriptor/], [wrongExport, /invalid compute ABI exports/],
        [wrongSignature, /invalid compute ABI exports/]]) {
        await assert.rejects(load(binary, {digest: sha(binary), crypto: webcrypto}), reason);
    }
    assert.equal(instances, 0);
} finally {
    WebAssembly.instantiate = instantiate;
}
let keyDraws = 0;
const crypto = {
    subtle: webcrypto.subtle,
    getRandomValues(key) {
        keyDraws += 1;
        return webcrypto.getRandomValues(key);
    },
};
const keyless = await mapFree(withoutMap, {digest: mapDigest, crypto});
const keyed = await load(bytes, {digest, crypto});
const revision = new Uint8Array(8);
for (let i = 0; i < 2; i++) {
    assert.equal(keyless.rawInto.modules.ledger.entries.map_revision(revision, new Uint8Array(0), limits), 8);
    assert.equal(new DataView(revision.buffer).getBigUint64(0, true), 32n);
}
assert.equal(keyDraws, 0);
assert.equal(keyed.call.modules.ledger.entries.expected(limits).tag, 'Returned');
assert.equal(keyDraws, 1);
// Copy an encoded call's result out of a reused destination for comparison.
const dest = new Uint8Array(4096);
const into = (f, frame) => {
    const n = f(dest, frame, limits);
    return typeof n === 'number' ? {tag: 'Returned', value: dest.slice(0, n)} : n;
};
for (const [name, args, message] of [
    ['abort_missing', [], 'NotFound("missing")'],
    ['abort_depth', [], 'Deep(A(B(C(D(...)))))'],
    ['abort_long', ['é'.repeat(300)], 'NotFound("' + 'é'.repeat(121) + '...'],
    ['abort_private', [], 'Private(<AbortPrivate>)'],
]) {
    const outcome = binding.call.modules.ledger.entries[name](...args, limits);
    assert.equal(outcome.tag, 'Failed');
    assert.deepEqual(outcome.causes.map(({kind, message}) => [kind, message]), [['Unwrap', message]]);
}
const value = {
    postings: [{tag: 'Debit', values: [0x01020304, 9n]}, {tag: 'Credit', values: [2, 10n]}],
    nested: [[7]], payload: Uint8Array.of(120), token: 17n,
    scalars: [undefined, true, 'é', 1, 2, 3, 4n, -5, -6, -7, -8n, -0.5, 1.25, 'é'],
    status: {tag: 'Error', value: 'closed'}, optional: {tag: 'Some', value: ['open', 31]},
    named: new Map([[3, 'mapped']]), descending: 19, guaranteed: {tag: 'Ok', value: 23},
};
const expected = binding.call.modules.ledger.entries.expected(limits);
assert.equal(expected.tag, 'Returned');
const echo = descriptor(bytes).entries.find(({path}) => path.join('.') === 'ledger.echo');
const {root, definitions} = echo.parameters[0];
assert.deepEqual(makeCodec(root, definitions).encode(value), expected.value);
assert.deepEqual(into(binding.rawInto.modules.ledger.entries.echo, expected.value), expected);
// A destination one byte short is refused with the needed length and left untouched.
const short = new Uint8Array(expected.value.length - 1).fill(0xee);
assert.deepEqual(binding.rawInto.modules.ledger.entries.echo(short, expected.value, limits),
    {tag: 'Refused', error: {kind: 'Destination', required: expected.value.length}});
assert.ok(short.every(byte => byte === 0xee));
assert.deepEqual(into(binding.rawInto.modules.ledger.entries.echo, expected.value), expected);
assert.deepEqual(binding.call.modules.ledger.entries.echo(value, limits), {tag: 'Returned', value});
assert.deepEqual(binding.call.modules.ledger.entries.selected(limits), {tag: 'Returned', value: 37n});
const link = 0xfffffff0n;
assert.deepEqual(binding.call.modules.ledger.entries.released_link(link, limits), {tag: 'Returned', value: link});
const packets = [Uint8Array.of(71, 31), new Uint8Array(), Uint8Array.of(9, 0, 62)];
const batch = binding.call.modules.ledger.entries.batch(packets, limits);
assert.deepEqual(batch, {tag: 'Returned', value: packets});
assert.deepEqual(binding.call.modules.ledger.entries.batch([Uint8Array.of(255, 255)], limits),
    {tag: 'Returned', value: [Uint8Array.of(255, 255)]});
assert.deepEqual(other.call.modules.ledger.entries.batch([Uint8Array.of(12)], limits),
    {tag: 'Returned', value: [Uint8Array.of(12)]});
const transferred = await new Promise(resolve => {
    const {port1, port2} = new MessageChannel();
    port1.onmessage = ({data}) => { port1.close(); port2.close(); resolve(data); };
    port2.postMessage(batch.value, batch.value.map(packet => packet.buffer));
});
assert.deepEqual(transferred, packets);
assert.deepEqual(binding.call.modules.ledger.entries.batch(packets, limits), {tag: 'Returned', value: packets});

const invalid = expected.value.slice();
const at = invalid.length - 8;
invalid[at] = 1;
assert.deepEqual(into(binding.rawInto.modules.ledger.entries.echo, invalid), {tag: 'Refused', error: {kind: 'Invalid', offset: BigInt(at)}});
await writeFile(new URL('./ledger-parity.json', import.meta.url), JSON.stringify(
    [expected.value, invalid].map(input => ({export: echo.definition, input: Buffer.from(input).toString('hex')}))));
assert.equal(binding.call.modules.ledger.entries.unselected, undefined);
const words = Uint8Array.of(3, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0, 13, 0, 0, 0);
const labels = [3, 5, 7, 11, 13, limits];
const expectedLabel = {tag: 'Returned', value: Uint8Array.of(180, 0, 0, 0)};
for (const sdk of [binding, other]) {
    assert.deepEqual(sdk.call.modules.labels.entries.apply(...labels), {tag: 'Returned', value: 180});
    assert.deepEqual(into(sdk.rawInto.modules.labels.entries.apply, words), expectedLabel);
    const child = sdk.call.modules.labels.modules.apply;
    assert.equal(Object.getPrototypeOf(child.entries), null);
    assert.deepEqual(child.entries.leaf(limits), {tag: 'Returned', value: 41});
    assert.deepEqual(into(sdk.rawInto.modules.labels.modules.apply.entries.leaf, new Uint8Array()),
        {tag: 'Returned', value: Uint8Array.of(41, 0, 0, 0)});
}
const signatures = bytes => descriptor(bytes).entries.map(({id, path, argumentsFingerprint, resultFingerprint}) =>
    ({id, path, argumentsFingerprint, resultFingerprint}));
assert.deepEqual(signatures(bytes), signatures(changed));
assert.deepEqual(descriptor(bytes).entries.slice(0, 2).map(({id, definition, path}) => [id, definition, path]), [
    [0, 'app.example/compute_dx@1/labels/apply', ['labels', 'apply']],
    [1, 'app.example/compute_dx@1/labels/apply/leaf', ['labels', 'apply', 'leaf']],
]);
const declarations = await readFile(new URL('./sdk/index.d.ts', import.meta.url), 'utf8');
assert.match(declarations, /\[shard: Arg\d+_0, debit: Arg\d+_1, credit: Arg\d+_2, \$limits: Arg\d+_3, \$class: Arg\d+_4, limits: Limits\]/);
const renamedDeclarations = await readFile(new URL('./renamed/index.d.ts', import.meta.url), 'utf8');
assert.match(renamedDeclarations, /lane_: Arg/);
console.log('Compute binding returned 41 and 42. Argument renaming, revision sites, caps and pre-instantiation refusals passed.');
