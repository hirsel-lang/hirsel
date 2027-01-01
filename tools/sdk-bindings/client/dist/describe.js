/**
 * @import {Codec} from './protocol/codec.js'
 */
// The binary layout, including nested schema and result frames, follows the launcher's
// Describe::read. Each frame has its own end, even when the next field is also a blob.
import { Malformed, makeCodec, stableSpan } from './protocol/codec.js';
/**
 * @import {Want} from './protocol/frame.js'
 */
/**
 * @import {EntryKind, Identity} from './client-api.js'
 */
/**
 * @import {SlotDescriptor} from './local-domain.js'
 */
import { key as hex } from './image.js';
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
/**
 * @param {string} what
 * @returns {never}
 */
function malformed(what) { throw new Malformed('Describe: ' + what); }
/**
 * @param {Uint8Array} bytes
 * @returns {string}
 */
function text(bytes) {
    try {
        return utf8.decode(bytes);
    }
    catch {
        return malformed('invalid UTF-8');
    }
}
class Reader {
    bytes;
    at = 0;
    /**
     * @type {DataView}
     */
    view;
    /**
     * @param {Uint8Array} bytes
     */
    constructor(bytes) {
        this.bytes = bytes;
        this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    }
    /**
     * @param {number} n
     * @returns {number}
     */
    take(n) {
        if (n > this.bytes.length - this.at)
            malformed('truncated');
        const start = this.at;
        this.at += n;
        return start;
    }
    byte() { return this.view.getUint8(this.take(1)); }
    half() { return this.view.getUint16(this.take(2), true); }
    count() { return this.view.getUint32(this.take(4), true); }
    word() { return this.view.getBigUint64(this.take(8), true); }
    blob() {
        const start = this.take(this.count());
        return this.bytes.subarray(start, this.at);
    }
    name() { return text(this.blob()); }
    /**
     * @template {string} T
     * @param {string} what
     * @param {readonly T[]} tags
     * @returns {T}
     */
    tag(what, tags, index = this.count()) {
        return tags[index] ?? malformed(what);
    }
    /**
     * @param {string} what
     * @returns {boolean}
     */
    flag(what) {
        const flag = this.byte();
        if (flag > 1)
            malformed(what);
        return flag === 1;
    }
    /**
     * @template T
     * @param {(index: number) => T} read
     * @returns {T[]}
     */
    list(read, n = this.count()) {
        // Every item consumes at least a byte. Never preallocate from a wire count.
        if (n > this.bytes.length - this.at)
            malformed('count');
        /**
         * @type {T[]}
         */
        const items = [];
        for (let i = 0; i < n; i++)
            items.push(read(i));
        return items;
    }
    remaining() { return this.bytes.length - this.at; }
    done() { if (this.at !== this.bytes.length)
        malformed('trailing bytes'); }
}
/**
 * @typedef {Codec<unknown> & { readonly root: unknown[]; readonly definitions: unknown[]; readonly key: boolean }} DescribeSchema
 */
/**
 * @param {Uint8Array} bytes
 * @returns {DescribeSchema}
 */
function schema(bytes, key = false) {
    const r = new Reader(bytes);
    if (r.byte() !== (key ? 4 : 3))
        malformed('schema version or role');
    const count = r.count();
    /**
     * @returns {unknown[]}
     */
    function type(depth = 0) {
        if (depth > 512)
            malformed('schema nesting');
        const op = r.byte();
        if (op <= 13 || op === 20 || (op >= 22 && op <= 25))
            return [op];
        if (op === 14 || op === 16 || (key && op === 21))
            return [op, type(depth + 1)];
        if (op === 15 || op === 17)
            return [op, type(depth + 1), type(depth + 1)];
        if (op === 18)
            return [op, r.list(() => type(depth + 1))];
        if (op === 19) {
            const index = r.count();
            if (index >= count)
                malformed('schema reference');
            return [op, index];
        }
        return malformed('schema opcode');
    }
    const member = () => ({ removed: r.flag('schema tombstone'), name: r.name() });
    const definitions = r.list(() => {
        const name = r.name(), args = r.list(() => type()), kind = r.byte();
        const body = kind === 0 ? r.list(() => ({ ...member(), type: type() }))
            : kind === 1 ? r.list(() => ({ ...member(), fields: r.list(() => type()) }))
                : kind === 2 ? type() : malformed('schema definition kind');
        return { name, arguments: args, kind, body };
    }, count);
    const root = type();
    r.done();
    return { root, definitions, key, ...makeCodec(root, definitions, key) };
}
// std.codec.fingerprint_of (reflected CRC-64-AVRO).
/**
 * @param {Uint8Array} bytes
 * @returns {bigint}
 */
function fingerprint(bytes) {
    const polynomial = 0xc15d213aa4d7a795n;
    let hash = polynomial;
    for (const byte of bytes) {
        hash ^= BigInt(byte);
        for (let i = 0; i < 8; i++)
            hash = (hash >> 1n) ^ ((hash & 1n) ? polynomial : 0n);
    }
    return hash;
}
/**
 * @param {Uint8Array} identity
 */
function exportKey(identity) {
    if (identity[0] !== 3)
        malformed('entry identity version');
    const signature = text(identity.subarray(1));
    const end = signature.search(/[\[(]/);
    if (end < 0)
        malformed('entry signature');
    const [pkg, ...parts] = signature.slice(0, end).split('/');
    if (!pkg || parts.length < 2 || parts.includes(''))
        malformed('export key');
    const module = parts.map(part => {
        try {
            return decodeURIComponent(part);
        }
        catch {
            return malformed('export key escape');
        }
    });
    const name = (/**
     * @type {string}
     */
    (module.pop()));
    const escape = (/**
     * @param {string} part
     */
    (part) => part.replaceAll('%', '%25').replaceAll('.', '%2E').replaceAll('/', '%2F'));
    return { module, name, key: module.map(escape).join('.') + '/' + escape(name) };
}
/**
 * @typedef {SlotDescriptor & { readonly key: DescribeSchema; readonly keyJson: DescribeSchema; readonly row: DescribeSchema }} DescribeSlot
 */
/**
 * @param {Reader} r
 * @returns {DescribeSlot[]}
 */
function slots(r) {
    return r.list(() => {
        const name = r.name(), kind = r.tag('slot kind', ['table', 'cell', 'log', 'groups', 'seqtable']);
        const bytes = r.blob();
        if (kind === 'cell' && bytes.length)
            malformed('cell key');
        const key = schema(kind === 'cell' ? Uint8Array.of(4, 0, 0, 0, 0, 0) : bytes, true);
        const keyJson = schema(r.blob()), row = schema(r.blob());
        return { name, kind, key, keyJson, row, disclosed: r.flag('slot disclosure') };
    });
}
/**
 * @typedef {| {readonly tag: 'Volatile'}
  | {readonly tag: 'Cached'}
  | {readonly tag: 'Pinnable'; readonly maxBytes: bigint}} DescribeRetention
 */
/**
 * @param {Reader} r
 * @returns {DescribeRetention}
 */
function retention(r) {
    if (r.remaining() === 0)
        return { tag: 'Cached' };
    const tag = r.count();
    if (tag === 0)
        return { tag: 'Volatile' };
    if (tag === 2) {
        const maxBytes = r.word();
        if (maxBytes === 0n)
            malformed('retention max_bytes');
        return { tag: 'Pinnable', maxBytes };
    }
    return malformed('retention tag');
}
/**
 * @typedef {{ readonly slots: readonly DescribeSlot[]; readonly retention: DescribeRetention }} Query
 */
/**
 * @typedef {| {readonly kind: 'compute' | 'granted' | 'transact'}
  | Query & {readonly kind: 'query'; readonly reads: {tag: 'Primary'} | {tag: 'Follower'; value: bigint}}
  | Query & {readonly kind: 'event'; readonly payload: DescribeSchema}
  | Query & {readonly kind: 'room'; readonly room: {
      state: DescribeSchema; message: DescribeSchema; peers: number; spokes: number; stateMax: number; messageMax: number;
    }}} Binding
 */
/**
 * @typedef {Binding & {
  readonly index: number;
  readonly module: readonly string[];
  readonly name: string;
  readonly key: string;
  readonly want: Want;
  readonly replyMax: bigint;
  readonly revision: Uint8Array;
  readonly args: DescribeSchema;
  readonly result: DescribeSchema;
}} DescribeEntry
 */
/**
 * @param {Reader} r
 * @param {number} index
 * @returns {DescribeEntry}
 */
function entry(r, index) {
    const kind = r.tag('entry kind', ['compute', 'transact', 'query', 'granted', 'room', 'event']);
    const identity = r.blob(), args = r.blob(), result = r.blob();
    if (r.count() !== Number(kind === 'transact'))
        malformed('recovery option');
    /**
     * @type {Want['recovery']}
     */
    const recovery = kind === 'transact'
        ? { tag: 'Some', value: { tag: r.tag('recovery', ['Recovered', 'Unrecovered', 'Participating']) } }
        : { tag: 'None' };
    const replyMax = r.word();
    if (r.count() !== Number(kind === 'query'))
        malformed('reads option');
    const reads = kind === 'query' && r.tag('reads', ['Primary', 'Follower']) === 'Follower'
        ? (/**
         * @type {const}
         */
        ({ tag: 'Follower', value: r.word() })) : (/**
     * @type {const}
     */
    ({ tag: 'Primary' }));
    const want = { identity, recovery, args_fp: r.word(), result_fp: r.word() };
    const common = { index, ...exportKey(identity), want, replyMax, revision: r.blob(), args: schema(args) };
    if (kind === 'compute' || kind === 'granted' || kind === 'transact')
        return { ...common, kind, result: schema(result) };
    const nested = new Reader(result);
    if (kind === 'event') {
        if (want.args_fp !== fingerprint(args) || want.result_fp !== fingerprint(result))
            malformed('event fingerprint');
        if (nested.name() !== 'hirsel.event.v1')
            malformed('event domain');
    }
    const value = schema(nested.blob());
    const rows = kind === 'room' ? new Reader(nested.blob()) : nested;
    const listed = slots(rows);
    if (kind === 'room')
        rows.done();
    /**
     * @type {DescribeRetention}
     */
    const policy = kind === 'query' ? retention(nested) : { tag: 'Cached' };
    const query = { ...common, result: value, slots: listed, retention: policy };
    /**
     * @type {DescribeEntry}
     */
    const binding = kind === 'query' ? { ...query, kind, reads }
        : kind === 'event' ? { ...query, kind, payload: schema(nested.blob()) }
            : { ...query, kind, room: { state: schema(nested.blob()), message: schema(nested.blob()),
                    peers: nested.count(), spokes: nested.count(), stateMax: nested.count(), messageMax: nested.count() } };
    nested.done();
    return binding;
}
/**
 * @typedef {{ readonly op: string; readonly method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'; readonly path: string; readonly entry: Uint8Array; readonly fields: readonly {name: string; source: 'path' | 'query' | 'body' | 'form'}[]; readonly mode: 'read' | 'subscribe' | 'stream' | 'keyed'; readonly okStatus: number; readonly errorStatus: number; readonly bodyMax: bigint; readonly argMax: bigint; readonly deadlineMs: bigint; readonly steps: bigint; readonly defaults: readonly {definition: bigint; field: string; payload: Uint8Array}[] }} DescribeHttpBinding
 */
/**
 * @param {Reader} r
 * @returns {DescribeHttpBinding}
 */
function httpBinding(r) {
    return {
        op: r.name(), method: r.tag('HTTP method', ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']),
        path: r.name(), entry: r.blob(),
        fields: r.list(() => ({ name: r.name(), source: r.tag('HTTP source', ['path', 'query', 'body', 'form']) })),
        mode: r.tag('HTTP mode', ['read', 'subscribe', 'stream', 'keyed']),
        okStatus: r.half(), errorStatus: r.half(), bodyMax: r.word(), argMax: r.word(), deadlineMs: r.word(), steps: r.word(),
        defaults: r.list(() => ({ definition: r.word(), field: r.name(), payload: r.blob() })),
    };
}
/**
 * @typedef {{ readonly role: 'connect' | 'disconnect'; readonly identity: Uint8Array; readonly revision: Uint8Array; readonly byteLimit: bigint; readonly stepLimit: bigint }} DescribeHook
 */
/**
 * @param {Reader} r
 * @returns {DescribeHook[]}
 */
function hooks(r) {
    const n = r.count();
    if (n > 2)
        malformed('hook count');
    return r.list(i => {
        const role = r.tag('hook role', ['connect', 'disconnect']);
        const identity = r.blob(), revision = r.blob(), byteLimit = r.word(), stepLimit = r.word();
        if ((n === 2 && role !== (i === 0 ? 'connect' : 'disconnect')) || !identity.length || !byteLimit || !stepLimit)
            malformed('session hook');
        return { role, identity, revision, byteLimit, stepLimit };
    }, n);
}
/**
 * @typedef {{ readonly name: string; readonly key: Uint8Array; readonly args: Uint8Array; readonly result: Uint8Array; readonly bytesMax: bigint; readonly steps: bigint; readonly replyMax: bigint; readonly revision: Uint8Array }} DescribeHostEntry
 */
/**
 * @param {Reader} r
 * @returns {DescribeHostEntry}
 */
function hostEntry(r) {
    const name = r.name(), key = r.blob(), args = r.blob(), result = r.blob();
    const bytesMax = r.word(), steps = r.word(), replyMax = r.word();
    if (!/^[a-z][a-z0-9_]{0,63}$/.test(name) || key.length <= 17 || key.at(-1) !== 0 ||
        !bytesMax || !steps || replyMax > 65536n)
        malformed('Place entry');
    const suffix = new Reader(key.subarray(-17));
    if (suffix.word() !== fingerprint(args) || suffix.word() !== fingerprint(result))
        malformed('Place entry fingerprint');
    return { name, key, args, result, bytesMax, steps, replyMax, revision: r.blob() };
}
/**
 * @param {Want} arg0
 * @returns {string}
 */
function placementKey({ identity, args_fp, result_fp }) {
    // A Place entry key always ends in recovery byte zero, so only non-transacts can collide.
    const suffix = new DataView(new ArrayBuffer(17));
    suffix.setBigUint64(0, args_fp, true);
    suffix.setBigUint64(8, result_fp, true);
    return hex(identity) + hex(new Uint8Array(suffix.buffer));
}
/**
 * @typedef {{ readonly identity: Identity; readonly revision: Uint8Array; readonly wants: Want[]; readonly kinds: readonly EntryKind[]; readonly stubs: readonly DescribeEntry[]; readonly tables: readonly {name: string; id: number; owner: number;
    kind: 'table' | 'index' | 'cell' | 'log' | 'blobs' | 'seqtable'}[]; readonly bindings: readonly DescribeHttpBinding[]; readonly hooks: readonly DescribeHook[]; readonly hostEntries: readonly DescribeHostEntry[]; readonly sizing?: Uint8Array }} Describe
 */
/** Decode one complete Describe v14. The returned identity, wants, kinds and stubs fit Client.open. */
/**
 * @param {Uint8Array} bytes
 * @returns {Describe}
 */
export function decodeDescribe(bytes) {
    if (!(bytes instanceof Uint8Array))
        throw new TypeError('expected Uint8Array');
    const r = new Reader(stableSpan(bytes).slice());
    if (r.count() !== 0xffffffff || r.count() !== 14)
        malformed('version');
    const identity = { digest: r.blob(), target: r.name(), n_place: r.word() };
    const revision = r.blob(), stubs = r.list(i => entry(r, i));
    if (new Set(stubs.map(e => e.key)).size !== stubs.length)
        malformed('duplicate export key');
    const tables = r.list(() => ({ name: r.name(), id: r.count(), owner: r.count(),
        kind: r.tag('collection kind', ['table', 'index', 'cell', 'log', 'blobs', 'seqtable'], r.byte() - 1) }));
    const bindings = r.list(() => httpBinding(r)), session = hooks(r), hostEntries = r.list(() => hostEntry(r));
    const wants = stubs.map(e => e.want), kinds = stubs.map(e => e.kind);
    if (hostEntries.length) {
        const names = (/**
         * @type {Set<string>}
         */
        (new Set())), keys = new Set(wants.filter(w => w.recovery.tag === 'None').map(placementKey));
        for (const host of hostEntries) {
            const key = hex(host.key);
            if (names.has(host.name) || keys.has(key))
                malformed('duplicate Place entry');
            names.add(host.name);
            keys.add(key);
        }
    }
    /**
     * @type {Uint8Array | undefined}
     */
    let sizing;
    if (r.tag('sizing option', ['None', 'Some']) === 'Some') {
        sizing = r.blob();
        if (sizing.length > 1 << 20 || new Reader(sizing).count() !== 1)
            malformed('sizing declaration');
    }
    r.done();
    return { identity, revision, wants, kinds, stubs, tables, bindings, hooks: session, hostEntries, sizing };
}
