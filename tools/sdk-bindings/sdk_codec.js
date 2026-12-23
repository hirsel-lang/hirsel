// @ts-nocheck
// Shared by generated browser and Node bindings. Descriptors follow std.codec.
export class Malformed extends Error {
  constructor(message = 'Malformed') { super(message); this.name = 'Malformed'; }
}
const utf8 = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});
const text = new TextEncoder();
const bad = m => { throw new TypeError(m); }, oor = m => { throw new RangeError(m); }, mf = m => { throw new Malformed(m); };
function stringBytes(value) {
  if (typeof value !== 'string') bad('expected String');
  const bytes = text.encode(value);
  if (utf8.decode(bytes) !== value) bad('unpaired surrogate');
  return bytes;
}
class Reader {
  reset(bytes) {
    if (!(bytes instanceof Uint8Array)) bad('expected Uint8Array');
    this.bytes = bytes; this.at = 0; this.inverted = false;
    if (!byteLength.call(bytes)) this.scalarView = new DataView(byteBuffer.call(bytes), byteOffset.call(bytes), 0);
  }
  get view() { return this.scalarView ??= new DataView(byteBuffer.call(this.bytes), byteOffset.call(this.bytes), byteLength.call(this.bytes)); }
  take(n) { if (n > byteLength.call(this.bytes) - this.at) mf('truncated'); const at = this.at; this.at += n; return at; }
  count() { const at = this.take(4), b = this.bytes; return (b[at] | b[at + 1] << 8 | b[at + 2] << 16 | b[at + 3] << 24) >>> 0; }
  byte() { return this.bytes[this.take(1)] ^ (this.inverted ? 255 : 0); }
  done() { if (this.at !== byteLength.call(this.bytes)) mf('trailing bytes'); }
}
class Writer {
  constructor() { this.bytes = new Uint8Array(64); this.view = new DataView(this.bytes.buffer); this.size = 0; this.inverted = false; }
  reserve(n) {
    const at = this.size, end = at + n;
    if (end > this.bytes.length) {
      const b = new Uint8Array(Math.max(end, this.bytes.length * 2));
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
  string(v, key) { writeBytes(stringBytes(v), this, key); }
  identity(s) { return keyString(this.bytes.subarray(s, this.size)); }
  byte(n) { this.scalar(1, dataView.setUint8, this.inverted ? ~n : n); }
}
function checkCount(n) { if (!Number.isInteger(n) || n < 0 || n > 0xffffffff) oor('u32 count'); }

const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
const typedGet = name => Object.getOwnPropertyDescriptor(typedArray, name).get;
const byteBuffer = typedGet('buffer'), byteOffset = typedGet('byteOffset'), byteLength = typedGet('byteLength');
const arrayBufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get;

export function stableSpan(bytes) {
  const buffer = byteBuffer.call(bytes);
  // The intrinsic getter accepts normal ArrayBuffers from any realm and
  // refuses SharedArrayBuffer. The span can then be read synchronously.
  arrayBufferLength.call(buffer);
  return new Uint8Array(buffer, byteOffset.call(bytes), byteLength.call(bytes));
}

class FixedPlan {
  constructor(maxBytes, maxNodes, maxDepth) {
    this.maxBytes = maxBytes; this.remaining = maxNodes; this.maxDepth = maxDepth;
    this.depth = 0; this.size = 0; this.inverted = false; this.writes = [];
  }
  enter() { if (--this.remaining < 0 || ++this.depth > this.maxDepth) oor('compute codec traversal limit'); }
  leave() { this.depth--; }
  reserve(w) { if (w > this.maxBytes - this.size) oor('compute wire size limit'); const at = this.size; this.size += w; return at; }
  scalar(width, set, value, little) { this.writes.push({at: this.reserve(width), width, set, value, little}); }
  byte(n) { this.scalar(1, dataView.setUint8, this.inverted ? n ^ 255 : n, true); }
  count(n) { checkCount(n); this.u32(n); }
  u32(n) { this.scalar(4, dataView.setUint32, this.inverted ? ~n : n, true); }
  u64(v) { this.scalar(8, dataView.setBigUint64, this.inverted ? ~v : v, true); }
  put(bytes) {
    const v = stableSpan(bytes), width = v.length, at = this.reserve(width);
    if (width) this.writes.push({at, width, value: new Uint8Array(v), inverted: this.inverted});
  }
  string(v) {
    if (typeof v !== 'string') bad('expected String');
    let width = 0; const room = this.maxBytes - this.size - 4;
    if (v.length > room) oor('compute wire size limit');
    for (let i = 0; i < v.length; i++) {
      const u = v.charCodeAt(i);
      if (u < 0x80) width++;
      else if (u < 0x800) width += 2;
      else if (u < 0xd800 || u >= 0xe000) width += 3;
      else { const l = v.charCodeAt(++i); if (u >= 0xdc00 || !(l >= 0xdc00 && l < 0xe000)) bad('unpaired surrogate'); width += 4; }
      if (width > room) oor('compute wire size limit');
    }
    this.count(width); const at = this.reserve(width);
    if (width) this.writes.push({at, width, value: v});
  }
  identity(start) {
    const key = new Uint8Array(this.size - start), view = new DataView(key.buffer);
    for (let i = this.writes.length - 1; i >= 0; i--) {
      const r = this.writes[i]; if (r.at < start) break; this.writeRow(r, key, view, r.at - start);
    }
    return keyString(key);
  }
  writeRow(r, b, view, at) {
    if (r.set) r.set.call(view, at, r.value, r.little);
    else if (typeof r.value === 'string') text.encodeInto(r.value, b.subarray(at, at + r.width));
    else if (!r.inverted) b.set(r.value, at);
    else for (let i = 0; i < r.width; i++) b[at + i] = r.value[i] ^ 255;
  }
  writeInto(b) {
    if (!(b instanceof Uint8Array) || b.byteLength !== this.size) bad('expected the measured frame destination');
    const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
    for (const r of this.writes) this.writeRow(r, b, view, r.at);
  }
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
function readBytes(r, key, borrow = false) {
  if (!key) {
    const n = r.count(), at = r.take(n);
    if (!borrow && n <= 64) return copySmall(r.bytes, at, n);
    const b = r.bytes.subarray(at, r.at);
    return borrow ? b : new Uint8Array(b);
  }
  const b = [];
  for (;;) {
    const x = r.byte();
    if (x !== 0) b.push(x);
    else { const n = r.byte(); if (n === 0) return Uint8Array.from(b); if (n !== 255) mf('key escape'); b.push(0); }
  }
}
function writeBytes(bytes, w, key) {
  if (!(bytes instanceof Uint8Array)) bad('expected Uint8Array');
  if (!key) { w.count(byteLength.call(bytes)); w.put(bytes); return; }
  for (const b of bytes) { w.byte(b); if (b === 0) w.byte(255); } w.byte(0); w.byte(0);
}
function decodeString(b) { try { return utf8.decode(b); } catch { mf('invalid UTF-8'); } }
function keyString(b) { let k = ''; for (const x of b) k += x.toString(16).padStart(2, '0'); return k; }
function readBool(r) { const b = r.byte(); if (b > 1) mf('bool'); return b === 1; }
function readChar(r) { const c = r.count(); if (c > 0x10ffff || c >= 0xd800 && c <= 0xdfff) mf('char'); return String.fromCodePoint(c); }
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
function compileReader(root, defs, key, bounded = false, borrow = false) {
  const rs = [];
  function record(fields) {
    const fs = fields.map(f => [f.name, compile(f.type)]);
    const shape = Object.fromEntries(fs.map(([n]) => [n, undefined]));
    return r => { const o = {...shape}; for (let j = 0; j < fs.length; j++) o[fs[j][0]] = fs[j][1](r); return o; };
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
    return bounded ? r => { if (--r.remaining < 0 || ++r.depth > r.maxDepth) mf('compute codec traversal limit'); try { return read(r); } finally { r.depth--; } } : read;
  }
  function node(t) {
    const op = t[0]; if (integers[op]) return integers[op].reader(key);
    switch (op) {
      case 0: return () => undefined;
      case 1: return readBool;
      case 2: return readChar;
      case 11: return readF32;
      case 12: return readF64;
      case 13: return r => decodeString(readBytes(r, key, true));
      case 14: {
        if (t[1][0] === 3) return r => readBytes(r, key, borrow);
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
      case 21: { if (!key) return def(t[1]); const inner = compile(t[1]); return r => { r.inverted = !r.inverted; try { return {value: inner(r)}; } finally { r.inverted = !r.inverted; } }; }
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
  function compile(t) { const fn = node(t); return bounded ? (v, w) => { w.enter(); try { fn(v, w); } finally { w.leave(); } } : fn; }
  function node(t) {
    const op = t[0]; if (integers[op]) return integers[op].writer(key);
    switch (op) {
      case 0: return writeUnit;
      case 1: return writeBool;
      case 2: return writeChar;
      case 11: return writeF32;
      case 12: return writeF64;
      case 13: return (v, w) => w.string(v, key);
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
      case 21: { if (!key) return def(t[1]); const inner = compile(t[1]); return (v, w) => { w.inverted = !w.inverted; try { inner(v.value, w); } finally { w.inverted = !w.inverted; } }; }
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
function decodeValue(bytes, read, remaining, maxDepth) {
  const r = spareReader ?? new Reader();
  spareReader = undefined;
  try {
    r.reset(bytes);
    r.remaining = remaining; r.maxDepth = maxDepth; r.depth = 0;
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
// A borrowing decoder returns byte fields as views into its input.
export function boundedDecoder({root, definitions}, {maxNodes, maxDepth}, borrow = false) {
  const read = compileReader(root, definitions, false, true, borrow);
  return bytes => decodeValue(bytes, read, maxNodes, maxDepth);
}
export function planValue(root, definitions, value, limits) {
  return planArguments([{root, definitions}], [value], limits);
}
export function planArguments(parameters, values, {maxBytes, maxNodes, maxDepth}) {
  if (parameters.length !== values.length) throw new TypeError('compute argument count');
  if (![maxBytes, maxNodes, maxDepth].every(n => Number.isSafeInteger(n) && n >= 0)) {
    throw new RangeError('invalid compute codec limit');
  }
  const plan = new FixedPlan(maxBytes, maxNodes, maxDepth);
  parameters.forEach(({root, definitions}, i) => compileWriter(root, definitions, false, true)(values[i], plan));
  return Object.freeze({size: plan.size, writeInto: bytes => plan.writeInto(bytes)});
}
export const values = Object.freeze(Object.fromEntries(['unit','bool','char','u8','u16','u32','u64','i8','i16','i32','i64','f32','f64','string'].map((name,op) => [name,makeCodec([op])]).concat([['bytes',makeCodec([14,[3]])]])));
export const keys = Object.freeze(Object.fromEntries(['bool','u8','u16','u32','u64','i8','i16','i32','i64','string'].map(name => [name,makeCodec([{bool:1,u8:3,u16:4,u32:5,u64:6,i8:7,i16:8,i32:9,i64:10,string:13}[name]],[],true)]).concat([['bytes',makeCodec([14,[3]],[],true)]])));
