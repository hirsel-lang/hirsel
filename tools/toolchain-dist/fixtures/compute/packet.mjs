import assert from 'node:assert/strict';
import {createCipheriv, createHmac, webcrypto as crypto} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {load} from './packet-sdk/index.js';
import {digest} from './packet-sdk/artifact.js';
const wasm = await readFile(new URL('./packet-sdk/compute.wasm', import.meta.url));
const binding = await load(wasm, {digest, crypto});
const limits = {bytes: 1_000_000n, steps: 10_000_000n};
const empty = new Uint8Array();
const c2s = Uint8Array.from({length:32}, (_, i) => i);
const s2c = Uint8Array.from({length:32}, (_, i) => i + 32);
const actions = tree => tree.modules.packet_game.entries;
const open = (seat, plan = 0n) => actions(seat.open).open(plan, limits);
const refusal = kind => ({tag:'Refused',error:{kind}});
assert.equal(actions(binding.open).open, undefined);
const plain = actions(binding.open).idle(limits);
assert.equal(plain.tag, 'Returned');
plain.value.close();

// An authenticated test issuer binds the grant to the SDK's recipient seed.
// AES-GCM is also exercised when the authenticated envelope is invalid.
let deliveries = 0, lastPair, borrowed;
function issuer(send, receive, {gate, signal, edit = () => {}} = {}) {
    return async seed => {
        borrowed = seed;
        const recipient = Buffer.from(await crypto.subtle.digest('SHA-256', seed)).toString('hex');
        const iv = crypto.getRandomValues(new Uint8Array(12));
        const key = await crypto.subtle.importKey('raw', seed, 'AES-GCM', false, ['encrypt']);
        const plain = Uint8Array.from([...send, ...receive]);
        const sealed = new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM', iv}, key, plain));
        plain.fill(0);
        const grant = {
            recipient, expiresAt: Date.now() + 60_000, signal,
            async unwrap(seed) {
                deliveries++;
                const key = await crypto.subtle.importKey('raw', seed, 'AES-GCM', false, ['decrypt']);
                const bytes = new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM', iv}, key, sealed));
                if (gate) await gate;
                lastPair = {send:bytes.subarray(0,32), receive:bytes.subarray(32)};
                return lastPair;
            },
        };
        edit(grant, sealed);
        return grant;
    };
}
const reserve = (mint, carrier = new AbortController().signal) => binding.reservePacketSeat(carrier, mint);
let release;
const gate = new Promise(resolve => { release = resolve; });
const first = await reserve(issuer(c2s, s2c, {gate}));
assert.deepEqual(borrowed, new Uint8Array(32));
const pending = open(first);
assert.deepEqual(await open(first), refusal('Spent'));
assert.equal(deliveries, 1);
release();
const left = (await pending).value.value;
assert.ok(lastPair.send.every(byte => byte === 0) && lastPair.receive.every(byte => byte === 0));
const second = await reserve(issuer(s2c, c2s));
const right = (await open(second)).value.value;
const seal = (machine, seq = 1n, text = new TextEncoder().encode('netcode')) => actions(machine.step).seal(seq, text, empty, limits).value;
const receive = (machine, bytes, seq = 1n) => actions(machine.view).receive(seq, bytes, empty, limits).value;
const leftWire = seal(left), rightWire = seal(right);
assert.equal(Buffer.from(leftWire).toString('hex'), '453412010000003b984a7cc2064cca20c2275af14959796dcb33459b3cde');
assert.equal(Buffer.from(rightWire).toString('hex'), '4534120100000087c1460314b760869b70a1f6cbe13b025a7006470e82d1');
const changed = rightWire.slice();
changed[0] ^= 1;
assert.deepEqual(receive(left, changed), empty);
assert.deepEqual(receive(left, leftWire), empty);
assert.deepEqual(receive(left, rightWire), new TextEncoder().encode('netcode'));
assert.deepEqual(receive(right, leftWire), new TextEncoder().encode('netcode'));
// Every length around the cipher's four-block batches agrees with another implementation.
const derive = (name, length) => createHmac('sha256', c2s)
    .update(Buffer.from([0, length, 6 + name.length, ...Buffer.from(`tls13 ${name}`), 0, 1])).digest().subarray(0, length);
const key = derive('key', 16);
for (let length = 0; length <= 140; length++) {
    const text = Uint8Array.from({length}, (_, i) => i * 7 + length), seq = BigInt(length) * 0x1_0000_0001n + 2n;
    const iv = Buffer.from(derive('iv', 12));
    iv.writeBigUInt64BE(iv.readBigUInt64BE(4) ^ seq, 4);
    const cipher = createCipheriv('aes-128-gcm', key, iv).setAAD(leftWire.subarray(0, 7));
    const wire = new Uint8Array([...leftWire.subarray(0, 7), ...cipher.update(text), ...cipher.final(), ...cipher.getAuthTag()]);
    assert.deepEqual(seal(left, seq, text), wire);
    assert.deepEqual(receive(right, wire, seq), text);
    wire[7 + length] ^= 1;
    assert.deepEqual(receive(right, wire, seq), empty);
}
first.close();
right.close();
assert.equal(left.held, 0n);
assert.throws(() => seal(left), /not held/);

let oldGrant;
await reserve(issuer(c2s, s2c, {edit: grant => { oldGrant = grant; }})).then(seat => seat.close());
const foreign = await reserve(async () => oldGrant);
assert.deepEqual(await open(foreign), refusal('WrongBinding'));
const expired = await reserve(issuer(c2s, s2c, {edit:grant => { grant.expiresAt = Date.now(); }}));
assert.deepEqual(await open(expired), refusal('Expired'));
const invalid = await reserve(issuer(c2s, s2c, {edit:(_grant, sealed) => { sealed[0] ^= 1; }}));
assert.deepEqual(await open(invalid), refusal('InvalidGrant'));
assert.deepEqual(await open(invalid), refusal('Spent'));
const revoked = new AbortController();
const before = await reserve(issuer(c2s, s2c, {signal:revoked.signal}));
revoked.abort();
assert.deepEqual(await open(before), refusal('Revoked'));
assert.equal(deliveries, 3);

const partial = await reserve(issuer(c2s, s2c));
assert.deepEqual(await open(partial, 4n), refusal('IncompleteImport'));
assert.deepEqual(await open(partial), refusal('Spent'));
const carrier = new AbortController();
let complete, entered;
const pause = new Promise(resolve => { complete = resolve; });
const decrypting = new Promise(resolve => { entered = resolve; });
const stale = await reserve(issuer(c2s, s2c, {edit: grant => {
    const unwrap = grant.unwrap;
    grant.unwrap = async (...args) => {
        const pair = await unwrap(...args);
        entered(pair);
        await pause;
        return pair;
    };
}}), carrier.signal);
const late = open(stale);
const stalePair = await decrypting;
carrier.abort();
const newSend = c2s.map(byte => byte + 64), newReceive = s2c.map(byte => byte + 64);
const reopened = await reserve(issuer(newSend, newReceive));
const fresh = (await open(reopened)).value.value;
complete();
assert.deepEqual(await late, refusal('Revoked'));
assert.deepEqual(stalePair.send, new Uint8Array(32));
assert.deepEqual(stalePair.receive, new Uint8Array(32));
const freshWire = seal(fresh);
assert.equal(freshWire.length, leftWire.length);
assert.notDeepEqual(freshWire, leftWire);
reopened.close();

const activeGrant = new AbortController();
const active = await reserve(issuer(newSend, newReceive, {signal:activeGrant.signal}));
const held = (await open(active)).value.value;
assert.ok(held.held > 0n);
activeGrant.abort();
assert.equal(held.held, 0n);
assert.throws(() => seal(held), /not held/);
console.log('packet SDK: directional vectors, claim, revocation and partial import passed');
