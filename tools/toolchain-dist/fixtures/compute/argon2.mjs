import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {load} from './argon2-sdk/index.js';
import {digest} from './argon2-sdk/artifact.js';
const guests = [];
const {instantiate} = WebAssembly;
WebAssembly.instantiate = async (...args) => {
    const made = await instantiate(...args);
    guests.push(made);
    return made;
};
const binding = await load(await readFile(new URL('./argon2.wasm', import.meta.url)), {digest});
const {tags, squeezed} = binding.call.modules.argon.entries;
const KIB = 1024n, ample = {bytes: 1n << 40n, steps: 1n << 40n};
const text = s => new TextEncoder().encode(s), of = (n, byte) => new Uint8Array(n).fill(byte);
const hex = bytes => Buffer.from(bytes).toString('hex');
const plain = {password: text('password'), salt: text('somesalt'), key: of(0, 0), data: of(0, 0), len: 32n};
const run = (costs, given = {}, limits = ample) => {
    const {password, salt, key, data, len, room = len * BigInt(costs.length)} = {...plain, ...given};
    return tags(password, salt, key, data, costs, len, room, limits);
};
const answer = (...args) => {
    const outcome = run(...args);
    assert.equal(outcome.tag, 'Returned', JSON.stringify(outcome, (_, v) => typeof v === 'bigint' ? String(v) : v));
    return {rows: outcome.value[0], out: hex(outcome.value[1])};
};
const done = [0n, 0n, 0n], refused = [1n, 0n, 0n];

// RFC 9106 section 5.3.
const rfc = {password: of(32, 1), salt: of(16, 2), key: of(8, 3), data: of(12, 4)};
const rfcTag = '0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659';
assert.deepEqual(answer([[32, 3, 4]], rfc), {rows: [done], out: '42' + rfcTag});
// The reference C implementation, version 0x13: argon2id_hash_raw(2, 35, 2, "password", "somesalt", 97).
assert.deepEqual(answer([[35, 2, 2]], {len: 97n}), {rows: [done], out: '42'
    + '7ab70420018507e241f9765c9a531aee1f4c9c6743ca9165ef57ed77b569f93d86b1cf38796d8707dc5fc31fa40d5090'
    + 'e18e854bf98090da93bdeb16075166ff133ff1849e0f412edd99835dcd2c46fa6b565d3819dd9630e36971ddd25f1a6531'});

for (const [cost, given] of [
    [[32, 3, 0]], [[0xffffffff, 1, 0x1000000]], [[31, 3, 4]], [[32, 0, 4]],
    [[32, 3, 4], {len: 3n}], [[32, 3, 4], {len: 1n << 32n, room: 8n}],
    [[32, 3, 4], {salt: of(7, 2)}], [[32, 3, 4], {data: of(33, 4)}],
]) assert.deepEqual(answer([cost], given), {rows: [refused], out: '42'}, `${cost} ${Object.keys(given ?? {})}`);
assert.deepEqual(answer([[32, 3, 4]], {room: 31n}), {rows: [[2n, 32n, 31n]], out: '42'});

// More memory than the module can ever have is an answer, even when its size wraps 32 bits.
for (const kib of [65536, 1 << 22, (1 << 22) + 32, 0xffffffff]) {
    const {rows: [[code, requested], after], out} = answer([[kib, 1, 1], [32, 3, 4]], {...rfc, room: 32n});
    assert.deepEqual([code, requested], [2n, BigInt(kib - kib % 4) * KIB]);
    assert.deepEqual([after, out], [done, '42' + rfcTag]);
}

// The least limit under which every hash of a call succeeds.
const least = (unit, costs) => {
    let low = 0n, high = 1n << 24n;
    while (low < high) {
        const mid = (low + high) / 2n, outcome = run(costs, {}, {...ample, [unit]: mid});
        if (outcome.tag === 'Returned' && outcome.value[0].every(([code]) => code === 0n)) high = mid;
        else low = mid + 1n;
    }
    return low;
};
// Each working block is charged as 1 KiB and given back before the next hash.
const once = least('bytes', [[256, 1, 1]]);
assert.equal(once - least('bytes', [[192, 1, 1]]), 64n * KIB);
assert.ok(least('bytes', Array(3).fill([256, 1, 1])) - once < KIB);
const tight = answer([[320, 1, 1], [256, 1, 1]], {room: 32n}, {...ample, bytes: once + KIB});
assert.deepEqual(tight.rows.map(([code, requested]) => [code, requested]), [[2n, 320n * KIB], [0n, 0n]]);
assert.equal(tight.out, answer([[256, 1, 1]]).out);
// Each pass takes one step for each block, and a limit one step short stops the call.
const steps = least('steps', [[256, 1, 1]]);
assert.equal(least('steps', [[256, 3, 1]]) - steps, 512n);
const stopped = run([[256, 1, 1]], {}, {...ample, steps: steps - 1n});
assert.deepEqual([stopped.tag, stopped.causes?.[0].kind], ['Failed', 'OutOfTime']);

// A hash fits exactly where a plain workspace fits. With one step less room the
// call reports Capacity and can still complete a smaller hash.
const at = (hole, held, plain = false) => {
    const outcome = squeezed(hole, held, 256, plain, ample);
    return outcome.tag === 'Returned' ? outcome.value.map(([code]) => code) : outcome.tag;
};
const full = 256n * KIB, step = 16n;
// The last multiple of step in [low, high) for which fits holds.
const most = (low, high, fits) => {
    low /= step;
    high /= step;
    while (high - low > 1n) {
        const mid = (low + high) / 2n;
        if (fits(mid * step)) low = mid; else high = mid;
    }
    return low * step;
};
const pages = BigInt(guests[0].exports.memory.buffer.byteLength);
const mostHeld = plain => most(0n, pages, held => at(0n, held, plain)[0] === 0n);
const top = mostHeld(true);
assert.equal(mostHeld(false), top);
const refusal = squeezed(0n, top + step, 256, false, ample);
assert.deepEqual(refusal.value, [[2n, full, 0n], done, [top + step, 0n, 0n]]);
// Leave only half a buffer above the held bytes when the hole is a full buffer.
const held = top - full / 2n;
const smallestHole = plain => most(full - step, full + full / 2n,
    hole => at(hole, held, plain)[0] === 2n) + step;
const hole = smallestHole(true);
assert.equal(smallestHole(false), hole);
assert.deepEqual(squeezed(hole, held, 256, true, ample).value, [[0n, full, 0n]]);
assert.deepEqual(squeezed(hole - step, held, 256, true, ample).value, [[2n, full, 0n]]);
assert.deepEqual(at(hole, held), [0n, 0n, held]);
assert.deepEqual(squeezed(hole - step, held, 256, false, ample).value, [[2n, full, 0n], done, [held, 0n, 0n]]);

// RFC 9106 section 5.3 prints these last words of the working memory. A buffer freed without
// being erased leaves them in the module.
assert.deepEqual(answer([[32, 3, 4]], rfc).out, '42' + rfcTag);
assert.ok(guests.length > 0);
for (const word of [0xd723359b485f509bn, 0xcb78824f42375111n, 0x35bc8cc6e83b1875n, 0x0b012846a40f346an]) {
    const pattern = Buffer.alloc(8);
    pattern.writeBigUInt64LE(word);
    for (const {exports} of guests) assert.equal(Buffer.from(exports.memory.buffer).indexOf(pattern), -1);
}
