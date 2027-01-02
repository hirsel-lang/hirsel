// @ts-nocheck
// Shared by generated browser and Node bindings. Descriptors follow std.codec.
export class Malformed extends Error {
  constructor(message = 'Malformed') { super(message); this.name = 'Malformed'; }
}
const utf8 = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});
const text = new TextEncoder();
const bad = m => { throw new TypeError(m); }, oor = m => { throw new RangeError(m); }, mf = m => { throw new Malformed(m); };
const op21 = t => t[1] === undefined ? bad('missing operand for codec opcode 21') : t[1];
function writeString(v, w, key) {
  if (typeof v !== 'string') bad('expected String');
  if (!v.isWellFormed()) bad('unpaired surrogate');
  w.fit?.(v.length + 4);
  if (!key && v.length <= 64 && !/[^\x00-\x7f]/.test(v)) {
    w.u32(v.length);
    const at = w.reserve(v.length);
    for (let i = 0; i < v.length; i++) w.bytes[at + i] = v.charCodeAt(i);
    return;
  }
  writeBytes(text.encode(v), w, key);
}
class Reader {
  reset(bytes) {
    if (!(bytes instanceof Uint8Array)) bad('expected Uint8Array');
    const len = byteLength.call(bytes);
    this.bytes = bytes; this.length = len; this.at = 0; this.inverted = false;
    if (!len) this.scalarView = new DataView(byteBuffer.call(bytes), byteOffset.call(bytes), 0);
  }
  get view() { return this.scalarView ??= new DataView(byteBuffer.call(this.bytes), byteOffset.call(this.bytes), this.length); }
  take(n) { if (n > this.length - this.at) mf('truncated'); const at = this.at; this.at += n; return at; }
  count() { const at = this.take(4), b = this.bytes; return (b[at] | b[at + 1] << 8 | b[at + 2] << 16 | b[at + 3] << 24) >>> 0; }
  byte() { return this.bytes[this.take(1)] ^ (this.inverted ? 255 : 0); }
  done() { if (this.at !== this.length) mf('trailing bytes'); }
}
const empty = new Uint8Array();
class Writer {
  constructor() { this.bytes = empty; this.view = null; this.size = 0; this.inverted = false; }
  reserve(n) {
    const at = this.size, end = at + n;
    if (end > this.bytes.length) {
      const b = new Uint8Array(Math.max(64, end, this.bytes.length * 2));
      b.set(this.bytes.subarray(0, at));
      this.bytes = b; this.view = new DataView(b.buffer);
    }
    this.size = end; return at;
  }
  put(b) { const at = this.reserve(byteLength.call(b)); this.bytes.set(b, at); }
  count(n) { checkCount(n); this.u32(n); }
  u32(n) { const at = this.reserve(4), b = this.bytes, v = this.inverted ? ~n : n; b[at] = v; b[at + 1] = v >>> 8; b[at + 2] = v >>> 16; b[at + 3] = v >>> 24; }
  u64(v) { const at = this.reserve(8); this.view.setBigUint64(at, v, true); }
  scalar(w, set, v, le) { const at = this.reserve(w); set.call(this.view, at, v, le); }
  identity(s) { return keyString(this.bytes.subarray(s, this.size)); }
  byte(n) { this.scalar(1, dataView.setUint8, this.inverted ? ~n : n); }
}
function checkCount(n) { if (!Number.isInteger(n) || n < 0 || n > 0xffffffff) oor('u32 count'); }

const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
const typedGet = name => Object.getOwnPropertyDescriptor(typedArray, name).get;
const byteBuffer = typedGet('buffer'), byteOffset = typedGet('byteOffset'), byteLength = typedGet('byteLength');
const arrayBufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get;

export function ownedLength(bytes, message) {
  if (message) {
    if (!(bytes instanceof Uint8Array)) bad(message);
    arrayBufferLength.call(byteBuffer.call(bytes));
  }
  return byteLength.call(bytes);
}

export function snapshot(source) {
  if (source instanceof Uint8Array) return new Uint8Array(stableSpan(source));
  arrayBufferLength.call(source);
  return new Uint8Array(new Uint8Array(source));
}

export function stableSpan(bytes) {
  const buffer = byteBuffer.call(bytes);
  // The intrinsic getter accepts normal ArrayBuffers from any realm and
  // refuses SharedArrayBuffer. The span can then be read synchronously.
  arrayBufferLength.call(buffer);
  return new Uint8Array(buffer, byteOffset.call(bytes), byteLength.call(bytes));
}

// A compute call's arguments, held whole before the guest is asked for room.
export class BoundedWriter extends Writer {
  constructor({maxBytes, maxNodes, maxDepth}) {
    super();
    if (![maxBytes, maxNodes, maxDepth].every(n => Number.isSafeInteger(n) && n >= 0))
      oor('invalid compute codec limit');
    this.remaining = this.depth = 0;
    this.maxBytes = maxBytes; this.maxNodes = maxNodes; this.maxDepth = maxDepth;
  }
  trim() {
    const keep = this.bytes.length <= 65536;
    this.bytes = keep ? this.bytes : empty;
    this.view = keep ? this.view : null;
  }
  fit(n) { if (n > this.maxBytes - this.size) oor('compute wire size limit'); }
  reserve(n) { this.fit(n); return super.reserve(n); }
  put(b) { super.put(stableSpan(b)); }
}

function checkInt(v, min, max) { if (!Number.isInteger(v)) bad('expected integer'); if (v < min || v > max) oor('integer out of range'); }
function checkBig(v, min, max) { if (typeof v !== 'bigint') bad('expected bigint'); if (v < min || v > max) oor('integer out of range'); }
function numberInteger(width, min, max, get, set) {
  const signed = min < 0, mask = signed ? -1 : max;
  return {
    reader(key) {
      if (!key && width === 4) return signed ? r => r.count() | 0 : r => r.count();
      if (!key && width === 1) return signed ? r => r.byte() << 24 >> 24 : r => r.byte();
      if (!key) return r => get.call(r.view, r.take(width), true);
      return r => { const v = get.call(r.view, r.take(width), false) ^ min ^ (r.inverted ? mask : 0); return signed ? v : v >>> 0; };
    },
    writer(key) {
      if (!key && width === 1) return (v, w) => { checkInt(v, min, max); w.byte(v); };
      if (!key && width === 4) return (v, w) => { checkInt(v, min, max); w.u32(v); };
      return (v, w) => {
        checkInt(v, min, max);
        const raw = key ? v ^ min : v;
        if (width === 1) w.byte(raw);
        else w.scalar(width, set, w.inverted ? ~raw : raw, !key);
      };
    }
  };
}
function bigInteger(min, max, get) {
  const mask = min < 0n ? -1n : max;
  return {
    reader(key) {
      if (!key) return r => {
        const lo = r.count(), hi = r.count();
        return hi === 0 ? BigInt(lo) : BigInt(min < 0n ? hi | 0 : hi) << 32n | BigInt(lo);
      };
      return r => get.call(r.view, r.take(8), false) ^ min ^ (r.inverted ? mask : 0n);
    },
    writer(key) {
      if (!key) return (v, w) => { checkBig(v, min, max); w.u64(v); };
      return (v, w) => { checkBig(v, min, max); w.scalar(8, dataView.setBigUint64, w.inverted ? ~(v ^ min) : v ^ min, false); };
    }
  };
}
const dataView = DataView.prototype;
const integers = {
  3: numberInteger(1, 0, 0xff, dataView.getUint8),
  4: numberInteger(2, 0, 0xffff, dataView.getUint16, dataView.setUint16),
  5: numberInteger(4, 0, 0xffffffff, dataView.getUint32, dataView.setUint32),
  6: bigInteger(0n, 0xffffffffffffffffn, dataView.getBigUint64),
  7: numberInteger(1, -0x80, 0x7f, dataView.getInt8),
  8: numberInteger(2, -0x8000, 0x7fff, dataView.getInt16, dataView.setUint16),
  9: numberInteger(4, -0x80000000, 0x7fffffff, dataView.getInt32, dataView.setUint32),
  10: bigInteger(-0x8000000000000000n, 0x7fffffffffffffffn, dataView.getBigInt64)
};
function copySmall(b, at, n) {
  const out = new Uint8Array(n);
  for (let i = 0; i < n; i++) out[i] = b[at + i];
  return out;
}
function readSpan(r) {
  const at = r.take(r.count());
  return r.bytes.subarray(at, r.at);
}
function readBytes(r) {
  if (r.borrow) return readSpan(r);
  const n = r.count(), at = r.take(n);
  return n <= 64 ? copySmall(r.bytes, at, n) : new Uint8Array(r.bytes.subarray(at, r.at));
}
let keyBuf = new Uint8Array(64);
function readKey(r) {
  let len = 0;
  for (;;) {
    let x = r.byte();
    if (x === 0) {
      const n = r.byte();
      if (n === 0) return len <= 64 ? copySmall(keyBuf, 0, len) : keyBuf.slice(0, len);
      if (n !== 255) mf('key escape');
    }
    if (len === keyBuf.length) { const b = new Uint8Array(len * 2); b.set(keyBuf); keyBuf = b; }
    keyBuf[len++] = x;
  }
}
function writeBytes(bytes, w, key) {
  if (!(bytes instanceof Uint8Array)) bad('expected Uint8Array');
  if (!key) { w.count(byteLength.call(bytes)); w.put(bytes); return; }
  for (const b of bytes) { w.byte(b); if (b === 0) w.byte(255); } w.byte(0); w.byte(0);
}
function decodeString(b) { try { return utf8.decode(b); } catch { mf('invalid UTF-8'); } }
const hexLut = Array.from({length: 256}, (_, i) => i.toString(16).padStart(2, '0'));
function keyString(b) { let k = ''; for (let i = 0; i < b.length; i++) k += hexLut[b[i]]; return k; }
function readBool(r) { const b = r.byte(); if (b > 1) mf('bool'); return b === 1; }
function readChar(r) { const c = r.count(); if (c > 0x10ffff || c >= 0xd800 && c <= 0xdfff) mf('char'); return String.fromCodePoint(c); }
// Value opcodes 22..25. Magnitudes above the last finite word are
// either the two infinities (where supported) or the unique canonical NaN.
const narrowFormats = [
  [2, 10, 15, 0x7bff, 0x7e00],
  [2, 7, 127, 0x7f7f, 0x7fc0],
  [1, 3, 7, 0x7e, 0x7f],
  [1, 2, 15, 0x7b, 0x7e],
];
function narrowReader([size, fraction, bias, max, nan]) {
  const sign = 1 << (size * 8 - 1), one = 1 << fraction;
  return r => {
    const bits = size === 1 ? r.view.getUint8(r.take(1)) : r.view.getUint16(r.take(2), true);
    const mag = bits & (sign - 1), exp = mag >> fraction;
    if (bits === nan) return NaN;
    if (mag > max && (mag !== max + 1 || mag === nan)) mf('noncanonical NaN');
    const x = mag > max ? Infinity : ((mag & (one - 1)) + (exp ? one : 0)) * 2 ** (Math.max(1, exp) - bias - fraction);
    return bits & sign ? -x : x;
  };
}
function readF32(r) { const at = r.take(4), v = r.view.getFloat32(at, true); if (Number.isNaN(v) && r.view.getUint32(at, true) !== 0x7fc00000) mf('noncanonical NaN'); return v; }
function readF64(r) { const at = r.take(8), v = r.view.getFloat64(at, true); if (Number.isNaN(v) && r.view.getBigUint64(at, true) !== 0x7ff8000000000000n) mf('noncanonical NaN'); return v; }
function readParts(ps, r) { const vs = new Array(ps.length); for (let i = 0; i < ps.length; i++) vs[i] = ps[i](r); return vs; }
function namedPayload(fields) {
  if (fields.every(Array.isArray)) return false;
  const names = new Set();
  for (const f of fields) {
    if (!f || typeof f.name !== 'string' || !f.name || names.has(f.name) || !Array.isArray(f.type))
      bad('invalid variant field');
    names.add(f.name);
  }
  return true;
}
function compileReader(root, defs, key, bounded = false) {
  const rs = [];
  function record(fields) {
    const n = fields.length;
    if (!n) return () => ({});
    const names = fields.map(f => f.name), fns = fields.map(f => compile(f.type));
    if (n === 1) { const [k0] = names, [r0] = fns; return r => ({[k0]: r0(r)}); }
    if (n === 2) { const [k0, k1] = names, [r0, r1] = fns; return r => ({[k0]: r0(r), [k1]: r1(r)}); }
    if (n === 3) { const [k0, k1, k2] = names, [r0, r1, r2] = fns; return r => ({[k0]: r0(r), [k1]: r1(r), [k2]: r2(r)}); }
    if (n === 4) { const [k0, k1, k2, k3] = names, [r0, r1, r2, r3] = fns; return r => ({[k0]: r0(r), [k1]: r1(r), [k2]: r2(r), [k3]: r3(r)}); }
    return r => { const o = {}; for (let j = 0; j < n; j++) o[names[j]] = fns[j](r); return o; };
  }
  function def(i) {
    if (rs[i]) return rs[i];
    const d = defs[i]; let read; rs[i] = r => read(r);
    if (d.kind === 2) read = compile(d.body);
    else if (d.kind === 0) {
      read = record(d.body.filter(f => !f.removed));
    } else {
      const vs = d.body.map(v => {
        if (v.removed) return undefined;
        const tag = v.name, ps = namedPayload(v.fields) ? [record(v.fields)] : v.fields.map(compile);
        return !ps.length ? () => ({tag}) : ps.length === 1 ? r => ({tag, value: ps[0](r)}) : r => ({tag, values: readParts(ps, r)});
      });
      read = r => { const v = vs[r.count()]; if (!v) mf('variant'); return v(r); };
    }
    return rs[i] = read;
  }
  function compile(t) {
    const read = node(t);
    return bounded ? r => {
      if (--r.remaining < 0 || ++r.depth > r.maxDepth) mf('compute codec traversal limit');
      const v = read(r); r.depth--; return v;
    } : read;
  }
  function node(t) {
    const op = t[0]; if (integers[op]) return integers[op].reader(key);
    switch (op) {
      case 0: return () => undefined;
      case 1: return readBool;
      case 2: return readChar;
      case 22: case 23: case 24: case 25: return narrowReader(narrowFormats[op-22]);
      case 11: return readF32;
      case 12: return readF64;
      case 13: return r => decodeString(key ? readKey(r) : readSpan(r));
      case 14: {
        if (t[1][0] === 3) return key ? readKey : readBytes;
        const it = compile(t[1]);
        return r => { const n = r.count(), o = []; for (let j = 0; j < n; j++) o.push(it(r)); return o; };
      }
      case 15: {
        const rk = compile(t[1]), rv = compile(t[2]);
        return r => {
          const n = r.count(), o = new Map(), seen = new Set();
          for (let j = 0; j < n; j++) {
            const s = r.at, k = rk(r), id = keyString(r.bytes.subarray(s, r.at));
            if (seen.has(id)) mf('duplicate map key'); seen.add(id); o.set(k, rv(r));
          }
          return o;
        };
      }
      case 16: { const some = compile(t[1]); return r => { const tg = r.count(); if (tg > 1) mf('tag'); return tg ? {tag: 'Some', value: some(r)} : {tag: 'None'}; }; }
      case 17: { const ok = compile(t[1]), err = compile(t[2]); return r => { const tg = r.count(); if (tg > 1) mf('tag'); return tg ? {tag: 'Error', value: err(r)} : {tag: 'Ok', value: ok(r)}; }; }
      case 18: { const ps = t[1].map(compile); return r => readParts(ps, r); }
      case 20: return () => mf('Never');
      case 21: { const u = op21(t); if (!key) return def(u); const i = compile(u); return r => { r.inverted = !r.inverted; try { return {value: i(r)}; } finally { r.inverted = !r.inverted; } }; }
      default: return def(t[1]);
    }
  }
  return compile(root);
}
function writeUnit(v) { if (v !== undefined) bad('expected unit'); }
function writeBool(v, w) { if (typeof v !== 'boolean') bad('expected bool'); w.byte(v ? 1 : 0); }
function writeChar(v, w) {
  if (typeof v !== 'string') bad('expected char');
  const c = v.codePointAt(0);
  if (v.length !== (c > 0xffff ? 2 : 1) || (c >= 0xd800 && c < 0xe000)) bad('expected char');
  w.count(c);
}
function narrowWriter([size, fraction, bias, max, nan]) {
  const one = 1 << fraction, exponent = new DataView(new ArrayBuffer(8));
  return (v, w) => {
    if (typeof v !== 'number') bad('expected float');
    let bits = nan;
    if (!Number.isNaN(v)) {
      const x = Math.abs(v), sign = v < 0 || Object.is(v, -0) ? 1 << (size * 8 - 1) : 0;
      exponent.setFloat64(0, x);
      const e = Math.max(1 - bias, (exponent.getUint16(0) >> 4) - 1023);
      const scaled = x * 2 ** (fraction - e);
      const int = Math.floor(scaled), rest = scaled - int;
      const rounded = int + (rest > 0.5 || (rest === 0.5 && (int & 1)) ? 1 : 0);
      const mag = (e + bias - 1) * one + rounded;
      if (mag <= max) bits = sign | mag;
      else if (nan !== max + 1) bits = sign | (max + 1);
    }
    w.scalar(size, size === 1 ? dataView.setUint8 : dataView.setUint16, bits, true);
  };
}
function writeF32(v, w) { if (typeof v !== 'number') bad('expected float'); Number.isNaN(v) ? w.scalar(4, dataView.setUint32, 0x7fc00000, true) : w.scalar(4, dataView.setFloat32, v, true); }
function writeF64(v, w) { if (typeof v !== 'number') bad('expected float'); Number.isNaN(v) ? w.scalar(8, dataView.setBigUint64, 0x7ff8000000000000n, true) : w.scalar(8, dataView.setFloat64, v, true); }
function writeNever() { bad('Never has no values'); }
function compileWriter(root, defs, key, bounded = false) {
  const ws = [];
  function record(fields, exact) {
    const fs = fields.map(f => [f.name, compile(f.type)]);
    return (v, w) => {
      if (exact && (!v || typeof v !== 'object' || Array.isArray(v) || Object.keys(v).length !== fs.length))
        bad('expected variant field object');
      for (let j = 0; j < fs.length; j++) {
        const [name, write] = fs[j];
        if (exact && !Object.hasOwn(v, name)) bad('missing variant field');
        write(v[name], w);
      }
    };
  }
  function def(i) {
    if (ws[i]) return ws[i];
    const d = defs[i]; let fn; ws[i] = (v, w) => fn(v, w);
    if (d.kind === 2) fn = compile(d.body);
    else if (d.kind === 0) {
      fn = record(d.body.filter(f => !f.removed), false);
    } else {
      const vs = new Map();
      for (let t = 0; t < d.body.length; t++) {
        const vr = d.body[t]; if (vr.removed) continue;
        if (namedPayload(vr.fields)) {
          const write = record(vr.fields, true);
          vs.set(vr.name, (v, w) => {
            if (!Object.hasOwn(v, 'value') || Object.hasOwn(v, 'values')) bad('expected named variant');
            w.count(t); write(v.value, w);
          });
          continue;
        }
        const ps = vr.fields.map(compile), n = ps.length;
        vs.set(vr.name, !n ? (_, w) => w.count(t) : n === 1 ? (v, w) => { w.count(t); ps[0](v.value, w); }
          : (v, w) => { w.count(t); const xs = v.values; if (!Array.isArray(xs) || xs.length !== n) bad('variant arity'); for (let j = 0; j < n; j++) ps[j](xs[j], w); });
      }
      fn = (v, w) => { const f = vs.get(v?.tag); if (!f) bad('unknown variant'); f(v, w); };
    }
    return ws[i] = fn;
  }
  function compile(t) {
    const fn = node(t);
    return bounded ? (v, w) => {
      if (--w.remaining < 0 || ++w.depth > w.maxDepth) oor('compute codec traversal limit');
      fn(v, w); w.depth--;
    } : fn;
  }
  function node(t) {
    const op = t[0]; if (integers[op]) return integers[op].writer(key);
    switch (op) {
      case 0: return writeUnit;
      case 1: return writeBool;
      case 2: return writeChar;
      case 22: case 23: case 24: case 25: return narrowWriter(narrowFormats[op-22]);
      case 11: return writeF32;
      case 12: return writeF64;
      case 13: return (v, w) => writeString(v, w, key);
      case 14: {
        if (t[1][0] === 3) return (v, w) => writeBytes(v, w, key);
        const it = compile(t[1]);
        return (v, w) => { if (!Array.isArray(v)) bad('expected List'); const n = v.length; w.count(n); for (let j = 0; j < n; j++) it(v[j], w); };
      }
      case 15: {
        const wk = compile(t[1]), wv = compile(t[2]);
        return (v, w) => {
          if (!(v instanceof Map)) bad('expected Map');
          const seen = new Set(), n = v.size; w.count(n);
          for (const [k, val] of v) {
            if (seen.size >= n) bad('map changed during encoding');
            const s = w.size; wk(k, w); const id = w.identity(s);
            if (seen.has(id)) bad('duplicate map key'); seen.add(id); wv(val, w);
          }
          if (seen.size !== n) bad('map changed during encoding');
        };
      }
      case 16: { const some = compile(t[1]); return (v, w) => { const tg = v?.tag === 'None' ? 0 : v?.tag === 'Some' ? 1 : -1; if (tg < 0) bad('unknown tag'); w.count(tg); if (tg) some(v.value, w); }; }
      case 17: { const ok = compile(t[1]), err = compile(t[2]); return (v, w) => { const tg = v?.tag === 'Ok' ? 0 : v?.tag === 'Error' ? 1 : -1; if (tg < 0) bad('unknown tag'); w.count(tg); (tg ? err : ok)(v.value, w); }; }
      case 18: {
        const ps = t[1].map(compile), n = ps.length, [a, b, c] = ps;
        return (v, w) => {
          if (!Array.isArray(v) || v.length !== n) bad('tuple arity');
          if (n === 2 || n === 3) { a(v[0], w); b(v[1], w); if (n === 3) c(v[2], w); }
          else for (let j = 0; j < n; j++) ps[j](v[j], w);
        };
      }
      case 20: return writeNever;
      case 21: { const u = op21(t); if (!key) return def(u); const i = compile(u); return (v, w) => { w.inverted = !w.inverted; try { i(v.value, w); } finally { w.inverted = !w.inverted; } }; }
      default: return def(t[1]);
    }
  }
  return compile(root);
}
// One scratch writer per emitted module. A getter can reenter any codec, so a
// writer belongs exclusively to the outer encode until it returns or throws.
let spareWriter;
function encodeValue(writeFn, value) {
  const w = spareWriter ?? new Writer();
  spareWriter = undefined;
  try {
    writeFn(value, w);
    return w.size <= 64 ? copySmall(w.bytes, 0, w.size) : w.bytes.slice(0, w.size);
  } finally {
    w.size = 0;
    w.inverted = false;
    if (w.bytes.length <= 65536) spareWriter = w;
  }
}
let spareReader;
function decodeValue(bytes, read, remaining, maxDepth, borrow) {
  const r = spareReader ?? new Reader();
  spareReader = undefined;
  try {
    r.reset(bytes);
    r.borrow = borrow; r.remaining = remaining; r.maxDepth = maxDepth; r.depth = 0;
    const value = read(r); r.done(); return value;
  } finally {
    r.bytes = r.scalarView = undefined;
    spareReader = r;
  }
}
export function makeCodec(root, definitions = [], key = false) {
  const read = compileReader(root, definitions, key);
  const writeFn = compileWriter(root, definitions, key);
  return Object.freeze({
    encode(value) { return encodeValue(writeFn, value); },
    decode(bytes) { return decodeValue(bytes, read); }
  });
}
export function boundedDecoder({root, definitions}, {maxNodes, maxDepth}) {
  const read = compileReader(root, definitions, false, true);
  return (bytes, borrow) => decodeValue(bytes, read, maxNodes, maxDepth, borrow);
}
export function planValue(root, definitions, value, limits) {
  const w = new BoundedWriter(limits);
  prepareArguments([{root, definitions}])([value], w);
  return Object.freeze({size: w.size, writeInto(b) {
    if (!(b instanceof Uint8Array) || b.byteLength !== w.size) bad('expected the measured frame destination');
    b.set(w.bytes.subarray(0, w.size));
  }});
}
export function prepareArguments(parameters) {
  const n = parameters.length;
  const writers = parameters.map(({root, definitions}) => compileWriter(root, definitions, false, true));
  return (values, w) => {
    if (n !== values.length) bad('compute argument count');
    w.size = w.depth = 0;
    w.remaining = w.maxNodes;
    for (let i = 0; i < n; i++) writers[i](values[i], w);
  };
}
function lazyCodec(root, definitions = [], key = false) {
  let read, writeFn;
  return Object.freeze({
    encode(value) { return encodeValue(writeFn ??= compileWriter(root, definitions, key), value); },
    decode(bytes) { return decodeValue(bytes, read ??= compileReader(root, definitions, key)); }
  });
}
function scalars(key) {
  const result = {};
  'unit bool char u8 u16 u32 u64 i8 i16 i32 i64 f32 f64 string'.split(' ').forEach((name, op) => {
    if (!key || op === 1 || integers[op] || op === 13) result[name] = lazyCodec([op], [], key);
  });
  if (!key) ['f16', 'bf16', 'f8e4m3', 'f8e5m2'].forEach((name, i) => { result[name] = lazyCodec([22 + i]); });
  result.bytes = lazyCodec([14,[3]], [], key);
  return Object.freeze(result);
}
export const values = scalars(false);
export const keys = scalars(true);
export const frameDefinitions = [{"arguments":[],"body":[{"fields":[[14,[19,1]],[19,3],[16,[19,4]],[5]],"name":"Hello","removed":false},{"fields":[[14,[19,6]],[14,[19,12]]],"name":"Call","removed":false},{"fields":[[5],[5],[14,[3]],[16,[14,[3]]],[16,[19,13]],[16,[19,9]]],"name":"Subscribe","removed":false},{"fields":[[5]],"name":"Unsubscribe","removed":false},{"fields":[[19,14],[6],[19,15],[5],[6],[14,[3]],[13],[6],[6],[6],[19,5],[5],[19,16]],"name":"Welcome","removed":false},{"fields":[[19,17]],"name":"Placed","removed":false},{"fields":[[6],[19,18],[6],[14,[19,19]],[14,[19,25]],[14,[19,32]],[14,[19,33]],[16,[19,15]],[16,[19,35]]],"name":"Batch","removed":false},{"fields":[[5],[19,26]],"name":"Ended","removed":false},{"fields":[[6],[19,18],[6],[14,[19,25]],[14,[19,32]],[14,[19,33]]],"name":"Reset","removed":false},{"fields":[[5],[16,[14,[3]]]],"name":"Set","removed":false},{"fields":[[5],[16,[5]],[14,[3]]],"name":"Send","removed":false},{"fields":[[14,[19,36]]],"name":"Live","removed":false},{"fields":[[6],[19,3],[6],[6],[14,[19,12]]],"name":"Window","removed":false},{"fields":[[6],[19,15]],"name":"Credit","removed":false},{"fields":[[6],[5],[5]],"name":"WindowRefused","removed":false},{"fields":[[6],[6]],"name":"SubjectTooLong","removed":false},{"fields":[[6]],"name":"SendCredit","removed":false},{"fields":[[6]],"name":"Ping","removed":false},{"fields":[[6]],"name":"Pong","removed":false},{"fields":[[19,8]],"name":"Latest","removed":false},{"fields":[[19,8],[16,[18,[[6],[14,[3]]]]]],"name":"LatestPosition","removed":false},{"fields":[[19,30]],"name":"RefusedOpen","removed":false},{"fields":[[19,39]],"name":"QueueResume","removed":false},{"fields":[[19,8],[6],[19,42]],"name":"QueueReady","removed":false},{"fields":[[6],[5],[14,[3]]],"name":"CallPiece","removed":false},{"fields":[[6]],"name":"Revoked","removed":false},{"fields":[[6],[5],[5],[14,[3]]],"name":"Piece","removed":false}],"kind":1,"name":"runner.runner.Frame"},{"arguments":[],"body":[{"name":"identity","removed":false,"type":[14,[3]]},{"name":"args_fp","removed":false,"type":[6]},{"name":"result_fp","removed":false,"type":[6]},{"name":"recovery","removed":false,"type":[16,[19,2]]}],"kind":0,"name":"runner.runner.Want"},{"arguments":[],"body":[{"fields":[],"name":"Recovered","removed":false},{"fields":[],"name":"Unrecovered","removed":false},{"fields":[],"name":"Participating","removed":false}],"kind":1,"name":"runner.runner.Recovery"},{"arguments":[],"body":[{"name":"calls","removed":false,"type":[5]},{"name":"byte_count","removed":false,"type":[6]},{"name":"head_bytes","removed":false,"type":[5]}],"kind":0,"name":"runner.runner.WindowWant"},{"arguments":[],"body":[{"name":"store","removed":false,"type":[19,5]},{"name":"branch","removed":false,"type":[5]},{"name":"version","removed":false,"type":[6]}],"kind":0,"name":"store.store.Position"},{"arguments":[],"body":[{"name":"hi","removed":false,"type":[6]},{"name":"lo","removed":false,"type":[6]}],"kind":0,"name":"store.store.StoreId"},{"arguments":[],"body":[{"fields":[[5],[19,7]],"name":"StreamStart","removed":false},{"fields":[[5],[19,10]],"name":"LocalStart","removed":false},{"fields":[[5],[19,11]],"name":"NumberedStart","removed":false},{"fields":[[5],[19,11]],"name":"OnceStart","removed":false}],"kind":1,"name":"runner.runner.CallStart"},{"arguments":[],"body":[{"name":"stream","removed":false,"type":[19,8]},{"name":"p","removed":false,"type":[6]},{"name":"slot","removed":false,"type":[5]},{"name":"deadline_ms","removed":false,"type":[5]},{"name":"arg","removed":false,"type":[14,[3]]},{"name":"trace","removed":false,"type":[16,[19,9]]}],"kind":0,"name":"runner.runner.CallItem"},{"arguments":[],"body":[{"name":"t","removed":false,"type":[6]},{"name":"n","removed":false,"type":[6]}],"kind":0,"name":"store.store.StreamId"},{"arguments":[],"body":[18,[[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3]]],"kind":2,"name":"std.telemetry.Context"},{"arguments":[],"body":[{"name":"id","removed":false,"type":[6]},{"name":"slot","removed":false,"type":[5]},{"name":"deadline_ms","removed":false,"type":[5]},{"name":"arg","removed":false,"type":[14,[3]]},{"name":"trace","removed":false,"type":[16,[19,9]]}],"kind":0,"name":"runner.runner.LocalItem"},{"arguments":[],"body":[{"name":"handle","removed":false,"type":[6]},{"name":"epoch","removed":false,"type":[6]},{"name":"key","removed":false,"type":[14,[3]]},{"name":"position","removed":false,"type":[6]},{"name":"slot","removed":false,"type":[5]},{"name":"deadline_ms","removed":false,"type":[5]},{"name":"arg","removed":false,"type":[14,[3]]},{"name":"trace","removed":false,"type":[16,[19,9]]}],"kind":0,"name":"runner.runner.QueueCallItem"},{"arguments":[],"body":[{"name":"handle","removed":false,"type":[6]},{"name":"epoch","removed":false,"type":[6]},{"name":"through","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.SettledCursor"},{"arguments":[],"body":[{"fields":[],"name":"Primary","removed":false},{"fields":[[19,4]],"name":"AtLeast","removed":false},{"fields":[[6]],"name":"BoundedStale","removed":false}],"kind":1,"name":"runner.runner.Freshness"},{"arguments":[],"body":[{"name":"issuer","removed":false,"type":[3]},{"name":"subject","removed":false,"type":[14,[3]]}],"kind":0,"name":"store.store.Caller"},{"arguments":[],"body":[{"name":"calls","removed":false,"type":[6]},{"name":"byte_count","removed":false,"type":[6]},{"name":"share_calls","removed":false,"type":[5]},{"name":"share_bytes","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.CallCredit"},{"arguments":[],"body":[{"name":"item_bytes","removed":false,"type":[5]},{"name":"positions","removed":false,"type":[5]},{"name":"retained_bytes","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.QueueLimits"},{"arguments":[],"body":[{"fields":[[5]],"name":"Ready","removed":false},{"fields":[[5],[14,[3]]],"name":"Resolve","removed":false},{"fields":[],"name":"Gone","removed":false}],"kind":1,"name":"runner.runner.Entry"},{"arguments":[],"body":[{"fields":[],"name":"Holder","removed":false},{"fields":[],"name":"Reader","removed":false}],"kind":1,"name":"runner.runner.Server"},{"arguments":[],"body":[{"fields":[[5],[14,[3]],[14,[19,20]],[14,[19,21]]],"name":"Complete","removed":false},{"fields":[[5],[16,[14,[3]]],[14,[19,20]],[14,[19,24]],[14,[19,21]]],"name":"Delta","removed":false}],"kind":1,"name":"runner.runner.Group"},{"arguments":[],"body":[{"name":"slot","removed":false,"type":[4]},{"name":"key","removed":false,"type":[14,[3]]},{"name":"value","removed":false,"type":[16,[14,[3]]]}],"kind":0,"name":"runner.runner.Row"},{"arguments":[],"body":[{"name":"slot","removed":false,"type":[4]},{"name":"cover","removed":false,"type":[19,22]}],"kind":0,"name":"runner.runner.SlotCover"},{"arguments":[],"body":[{"fields":[],"name":"Opaque","removed":false},{"fields":[[14,[19,23]],[16,[6]]],"name":"Covered","removed":false}],"kind":1,"name":"runner.runner.Coverage"},{"arguments":[],"body":[{"name":"lo","removed":false,"type":[16,[14,[3]]]},{"name":"hi","removed":false,"type":[16,[14,[3]]]}],"kind":0,"name":"runner.runner.KeySpan"},{"arguments":[],"body":[{"name":"order","removed":false,"type":[5]},{"name":"payload","removed":false,"type":[14,[3]]}],"kind":0,"name":"runner.runner.GroupEvent"},{"arguments":[],"body":[{"name":"stream","removed":false,"type":[19,8]},{"name":"p","removed":false,"type":[6]},{"name":"outcome","removed":false,"type":[19,26]}],"kind":0,"name":"runner.runner.Done"},{"arguments":[],"body":[{"fields":[[14,[3]]],"name":"Returned","removed":false},{"fields":[[19,27]],"name":"Failed","removed":false},{"fields":[[19,30]],"name":"Refused","removed":false},{"fields":[],"name":"Abandoned","removed":false},{"fields":[],"name":"InDoubt","removed":false}],"kind":1,"name":"runner.runner.Outcome"},{"arguments":[],"body":[{"fields":[[5]],"name":"Raised","removed":false},{"fields":[[19,28]],"name":"OutOfBytes","removed":false},{"fields":[[6]],"name":"OutOfTime","removed":false},{"fields":[],"name":"Gone","removed":false},{"fields":[[13]],"name":"Conflict","removed":false},{"fields":[[19,29]],"name":"ReplyMax","removed":false}],"kind":1,"name":"runner.runner.Fault"},{"arguments":[],"body":[{"name":"requested","removed":false,"type":[6]},{"name":"available","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.Room"},{"arguments":[],"body":[{"name":"reply_max","removed":false,"type":[6]},{"name":"size","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.ReplyOver"},{"arguments":[],"body":[{"fields":[],"name":"NoEntry","removed":false},{"fields":[[19,31]],"name":"Malformed","removed":false},{"fields":[],"name":"Overloaded","removed":false},{"fields":[],"name":"Deadline","removed":false},{"fields":[[19,28]],"name":"Budget","removed":false},{"fields":[],"name":"NotAllowed","removed":false},{"fields":[],"name":"RequestMismatch","removed":false},{"fields":[],"name":"HistoryUnavailable","removed":false},{"fields":[[6]],"name":"StreamFuture","removed":false},{"fields":[[19,4]],"name":"Behind","removed":false},{"fields":[{"name":"limit","type":[5]}],"name":"RoomMembershipQuota","removed":false}],"kind":1,"name":"runner.runner.Refusal"},{"arguments":[],"body":[{"name":"kind","removed":false,"type":[5]},{"name":"at","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.Bad"},{"arguments":[],"body":[{"name":"id","removed":false,"type":[6]},{"name":"outcome","removed":false,"type":[19,26]}],"kind":0,"name":"runner.runner.LocalDone"},{"arguments":[],"body":[{"name":"send_id","removed":false,"type":[6]},{"name":"handle","removed":false,"type":[6]},{"name":"epoch","removed":false,"type":[6]},{"name":"position","removed":false,"type":[6]},{"name":"result","removed":false,"type":[19,34]}],"kind":0,"name":"runner.runner.QueueReply"},{"arguments":[],"body":[{"fields":[[19,26]],"name":"Decided","removed":false},{"fields":[[19,26]],"name":"OnceDecided","removed":false},{"fields":[[19,26]],"name":"RetryNumbered","removed":false},{"fields":[[19,26]],"name":"RetryOnce","removed":false},{"fields":[[6]],"name":"Settled","removed":false}],"kind":1,"name":"runner.runner.QueueResult"},{"arguments":[],"body":[{"name":"advances","removed":false,"type":[14,[18,[[6],[16,[6]]]]]},{"name":"due","removed":false,"type":[14,[5]]}],"kind":0,"name":"runner.runner.Round"},{"arguments":[],"body":[{"fields":[[5],[19,37]],"name":"Waiting","removed":false},{"fields":[[5],[16,[5]],[19,38]],"name":"Complete","removed":false},{"fields":[[5],[19,38]],"name":"Delta","removed":false}],"kind":1,"name":"runner.runner.Part"},{"arguments":[],"body":[{"fields":[],"name":"RoomSeats","removed":false},{"fields":[],"name":"RosterBytes","removed":false},{"fields":[],"name":"PeerIds","removed":false},{"fields":[],"name":"AdmissionIds","removed":false}],"kind":1,"name":"runner.runner.RoomFullReason"},{"arguments":[],"body":[{"name":"incarnation","removed":false,"type":[18,[[6],[6]]]},{"name":"revision","removed":false,"type":[6]},{"name":"snapshot","removed":false,"type":[1]},{"name":"joined","removed":false,"type":[14,[18,[[5],[19,14]]]]},{"name":"states","removed":false,"type":[14,[18,[[5],[16,[14,[3]]]]]]},{"name":"msgs","removed":false,"type":[14,[18,[[5],[1],[14,[3]]]]]},{"name":"left","removed":false,"type":[14,[5]]},{"name":"gap","removed":false,"type":[5]},{"name":"lost","removed":false,"type":[5]}],"kind":0,"name":"runner.runner.RoomUpdate"},{"arguments":[],"body":[{"name":"history","removed":false,"type":[19,5]},{"name":"branch","removed":false,"type":[5]},{"name":"stream","removed":false,"type":[19,8]},{"name":"binding","removed":false,"type":[19,40]},{"name":"epoch","removed":false,"type":[6]},{"name":"settled","removed":false,"type":[16,[6]]},{"name":"allocated","removed":false,"type":[16,[6]]},{"name":"genesis","removed":false,"type":[1]},{"name":"pending","removed":false,"type":[14,[19,41]]}],"kind":0,"name":"runner.runner.ResumeQueue"},{"arguments":[],"body":[{"name":"generation","removed":false,"type":[18,[[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3]]]},{"name":"token","removed":false,"type":[18,[[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3],[3]]]}],"kind":0,"name":"store.store.QueueBinding"},{"arguments":[],"body":[{"name":"slot","removed":false,"type":[5]},{"name":"argument_bytes","removed":false,"type":[5]},{"name":"request_bytes","removed":false,"type":[6]}],"kind":0,"name":"runner.runner.QueuePendingSize"},{"arguments":[],"body":[{"fields":[[6],[16,[6]],[16,[6]]],"name":"Owned","removed":false},{"fields":[],"name":"OwnershipLost","removed":false},{"fields":[],"name":"HistoryMissing","removed":false},{"fields":[],"name":"InvalidCursor","removed":false},{"fields":[],"name":"QueueFull","removed":false},{"fields":[[6]],"name":"TooEarly","removed":false},{"fields":[[6],[6],[6]],"name":"QueueCapacity","removed":false}],"kind":1,"name":"runner.runner.QueuePlacementStatus"}];
export const Frame = lazyCodec([19,0], frameDefinitions);
export const Want = lazyCodec([19,1], frameDefinitions);
export const Recovery = lazyCodec([19,2], frameDefinitions);
export const WindowWant = lazyCodec([19,3], frameDefinitions);
export const StorePosition = lazyCodec([19,4], frameDefinitions);
export const StoreId = lazyCodec([19,5], frameDefinitions);
export const CallStart = lazyCodec([19,6], frameDefinitions);
export const CallItem = lazyCodec([19,7], frameDefinitions);
export const StreamId = lazyCodec([19,8], frameDefinitions);
export const Context = lazyCodec([19,9], frameDefinitions);
export const LocalItem = lazyCodec([19,10], frameDefinitions);
export const QueueCallItem = lazyCodec([19,11], frameDefinitions);
export const SettledCursor = lazyCodec([19,12], frameDefinitions);
export const Freshness = lazyCodec([19,13], frameDefinitions);
export const Caller = lazyCodec([19,14], frameDefinitions);
export const CallCredit = lazyCodec([19,15], frameDefinitions);
export const QueueLimits = lazyCodec([19,16], frameDefinitions);
export const Entry = lazyCodec([19,17], frameDefinitions);
export const Server = lazyCodec([19,18], frameDefinitions);
export const Group = lazyCodec([19,19], frameDefinitions);
export const Row = lazyCodec([19,20], frameDefinitions);
export const SlotCover = lazyCodec([19,21], frameDefinitions);
export const Coverage = lazyCodec([19,22], frameDefinitions);
export const KeySpan = lazyCodec([19,23], frameDefinitions);
export const GroupEvent = lazyCodec([19,24], frameDefinitions);
export const Done = lazyCodec([19,25], frameDefinitions);
export const Outcome = lazyCodec([19,26], frameDefinitions);
export const Fault = lazyCodec([19,27], frameDefinitions);
export const Room = lazyCodec([19,28], frameDefinitions);
export const ReplyOver = lazyCodec([19,29], frameDefinitions);
export const Refusal = lazyCodec([19,30], frameDefinitions);
export const Bad = lazyCodec([19,31], frameDefinitions);
export const LocalDone = lazyCodec([19,32], frameDefinitions);
export const QueueReply = lazyCodec([19,33], frameDefinitions);
export const QueueResult = lazyCodec([19,34], frameDefinitions);
export const Round = lazyCodec([19,35], frameDefinitions);
export const Part = lazyCodec([19,36], frameDefinitions);
export const RoomFullReason = lazyCodec([19,37], frameDefinitions);
export const RoomUpdate = lazyCodec([19,38], frameDefinitions);
export const ResumeQueue = lazyCodec([19,39], frameDefinitions);
export const QueueBinding = lazyCodec([19,40], frameDefinitions);
export const QueuePendingSize = lazyCodec([19,41], frameDefinitions);
export const QueuePlacementStatus = lazyCodec([19,42], frameDefinitions);
