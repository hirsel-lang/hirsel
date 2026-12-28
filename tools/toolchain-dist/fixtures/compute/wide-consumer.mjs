import assert from 'node:assert/strict';
import {webcrypto} from 'node:crypto';
import {readFile, writeFile} from 'node:fs/promises';
import {load} from './wide-sdk/index.js';
import {digest} from './wide-sdk/artifact.js';
const wasm = await readFile(new URL('./wide-sdk/compute.wasm', import.meta.url));
const {descriptor} = JSON.parse(new TextDecoder().decode(
    WebAssembly.Module.customSections(new WebAssembly.Module(wasm), 'hirsel.compute.v2')[0]));
assert.equal(descriptor.wireBytes, 4194304);
assert.equal(descriptor.maxNodes, 4194304);
const binding = await load(wasm, {digest, crypto: webcrypto});
const limits = {bytes: 8_000_000n, steps: 10_000_000n};
const payload = new Uint8Array(1_500_000);
for (let i = 0; i < payload.length; i++) payload[i] = (i * 31 + 7) & 0xff;
const typed = binding.call.modules.ledger.entries.batch([payload], limits);
assert.equal(typed.tag, 'Returned');
assert.equal(typed.value.length, 1);
assert.equal(typed.value[0].byteLength, payload.byteLength);
assert.deepEqual(typed.value[0], payload);
const encoded = new Uint8Array(8 + payload.length);
const dv = new DataView(encoded.buffer);
dv.setUint32(0, 1, true);
dv.setUint32(4, payload.length, true);
encoded.set(payload, 8);
const dest = new Uint8Array(encoded.length);
const written = binding.rawInto.modules.ledger.entries.batch(dest, encoded, limits);
assert.equal(written, encoded.length);
assert.deepEqual(dest, encoded);
const oversize = new Uint8Array(descriptor.wireBytes + 1);
assert.throws(() => binding.call.modules.ledger.entries.batch([oversize], limits), RangeError);
assert.deepEqual(binding.rawInto.modules.ledger.entries.batch(dest, oversize, limits),
    {tag: 'Refused', error: {kind: 'WireLimit', required: 4194305n, limit: 4194304n}});
// A result of n bytes carries a u32 length, so this one needs a byte more than the wire holds.
const over = 4194301n;
assert.deepEqual(binding.call.modules.ledger.entries.filled(over, limits),
    {tag: 'Refused', error: {kind: 'WireLimit', required: 4194305n, limit: 4194304n}});
// The value and its encoded frame are held together.
const full = binding.call.modules.ledger.entries.filled(over - 1n, {...limits, bytes: 16_777_216n});
assert.equal(full.tag, 'Returned');
assert.equal(full.value.length, 4194300);
const overFrame = Buffer.alloc(8);
overFrame.writeBigUInt64LE(over);
const parityPayload = new Uint8Array(1_100_000);
for (let i = 0; i < parityPayload.length; i++) parityPayload[i] = (i * 17 + 3) & 0xff;
const parityFrame = new Uint8Array(8 + parityPayload.length);
const pdv = new DataView(parityFrame.buffer);
pdv.setUint32(0, 1, true);
pdv.setUint32(4, parityPayload.length, true);
parityFrame.set(parityPayload, 8);
await writeFile(new URL('./wide-parity.json', import.meta.url), JSON.stringify([
    {export: 'app.example/compute_dx@1/ledger/batch', input: Buffer.from(parityFrame).toString('hex')},
    {export: 'app.example/compute_dx@1/ledger/filled', input: overFrame.toString('hex')},
]));
