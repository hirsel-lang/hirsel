import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import {Bad, Caller, Done, Entry, Frame, Group, Row, Want, subprotocol} from '../protocol/frame.js';
import {Malformed, values} from '../protocol/codec.js';
import * as protocol from '../protocol/frame.js';

const schemaUrl = new URL('../../../../core/programs/runner/frame-schema.bin', import.meta.url);
const vectorsUrl = new URL('../../../../core/programs/runner/frame-vectors.json', import.meta.url);
const schema = new Uint8Array(readFileSync(schemaUrl));
const {contract, vectors} = JSON.parse(readFileSync(vectorsUrl, 'utf8'));
const codecs = {Bad, Caller, Done, Entry, Frame, Group, Row, Want};
const WRONG_TAG = 0xffffffff;

function u32(bytes, at) {
  return (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;
}

function schemaContract(bytes) {
  if (bytes[0] !== 3) throw new Error('schema version');
  if (u32(bytes, 1) !== 43) throw new Error('schema definition count');
  const length = u32(bytes, 5);
  const name = new TextDecoder().decode(bytes.subarray(9, 9 + length));
  if (name !== 'runner.runner.Frame') throw new Error('schema magic');
  return name;
}

function hexBytes(hex) {
  return Uint8Array.from(Buffer.from(hex, 'hex'));
}

function withTag(bytes, tag) {
  const copy = bytes.slice();
  new DataView(copy.buffer, copy.byteOffset, copy.byteLength).setUint32(0, tag, true);
  return copy;
}

function assertMalformed(codec, bytes) {
  assert.throws(() => codec.decode(bytes), Malformed);
}

test('Runner frame schema and every committed vector round-trip through the SDK codec', () => {
  assert.equal(subprotocol, 'hirsel.17');
  assert.ok(contract.endsWith(subprotocol));
  assert.equal(schema.length, 4817);
  assert.equal(schemaContract(schema), 'runner.runner.Frame');
  assert.equal(vectors.length, 94);
  for (const vector of vectors) {
    const codec = codecs[vector.type] ?? protocol[vector.type];
    assert.ok(codec, `${vector.name}: missing ${vector.type} codec`);
    const expected = hexBytes(vector.hex);
    const decoded = codec.decode(expected);
    assert.deepEqual(codec.encode(decoded), expected, vector.name);
  }
});

test('Runner frame schema and wire mutations fail closed', () => {
  const badVersion = schema.slice();
  badVersion[0] = 2;
  assert.throws(() => schemaContract(badVersion), /schema version/);
  const badMagic = schema.slice();
  badMagic[9] ^= 0x20;
  assert.throws(() => schemaContract(badMagic), /schema magic/);

  for (const vector of vectors) {
    const codec = codecs[vector.type] ?? protocol[vector.type];
    const expected = hexBytes(vector.hex);
    assertMalformed(codec, expected.slice(0, -1));
    assertMalformed(codec, Uint8Array.from([...expected, 0]));
    if (vector.type === 'Frame') assertMalformed(codec, withTag(expected, WRONG_TAG));
  }

  const hello = hexBytes(vectors.find(vector => vector.name === 'hello_empty').hex);
  assertMalformed(Frame, withTag(hello, 1));
});

test('narrow value codecs round trip every canonical encoding and reject the other NaNs', () => {
  for (const [codec, sign, last, nan] of [
    [values.f16, 0x8000, 0x7c00, 0x7e00],
    [values.bf16, 0x8000, 0x7f80, 0x7fc0],
    [values.f8e4m3, 0x80, 0x7e, 0x7f],
    [values.f8e5m2, 0x80, 0x7c, 0x7e],
  ]) {
    for (let word = 0; word < 2 * sign; ++word) {
      const bytes = sign === 128 ? Uint8Array.of(word) : Uint8Array.of(word, word >> 8);
      if ((word & (sign - 1)) > last && word !== nan) {
        assert.throws(() => codec.decode(bytes), Malformed);
      } else {
        const value = codec.decode(bytes);
        assert.deepEqual(codec.encode(value), bytes);
        if (word === sign) assert(Object.is(value, -0));
      }
    }
  }
  assert.equal(values.f8e4m3.encode(464)[0], 0x7e);
  assert.equal(values.f8e4m3.encode(-Infinity)[0], 0x7f);
  assert.equal(values.f8e5m2.encode(61440)[0], 0x7c);
  assert.deepEqual(values.bf16.encode(1 + 2 ** -8 + 2 ** -52), Uint8Array.of(0x81, 0x3f));
});
