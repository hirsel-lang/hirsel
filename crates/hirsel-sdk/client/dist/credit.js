/**
 * @import {CallCredit, CallStart, Frame, SettledCursor, Want, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Clock} from './browser.js'
 */
import { afterTurn } from './browser.js';
// Runner entry keys join identity and both fingerprints with one recovery byte.
/**
 * @param {Want} want
 * @returns {Uint8Array}
 */
export function entryKey(want) {
    const end = want.identity.length, key = new Uint8Array(end + 17);
    key.set(want.identity);
    const view = new DataView(key.buffer);
    view.setBigUint64(end, want.args_fp, true);
    view.setBigUint64(end + 8, want.result_fp, true);
    key[end + 16] = want.recovery.tag === 'None' ? 0 :
        want.recovery.value.tag === 'Recovered' ? 1 : want.recovery.value.tag === 'Unrecovered' ? 2 : 3;
    return key;
}
export const callsMax = 256;
const pipelineBatch = 8;
export const callHeader = 12;
const pieceHeader = 20;
export const defaultFrameMax = 262144;
/**
 * @param {number} length
 * @param {number} header
 * @param {number} frameMax
 * @returns {number}
 */
export function startCost(length, header, frameMax) {
    const capacity = frameMax - callHeader - header;
    if (capacity < 0)
        return Infinity;
    if (length <= capacity)
        return header + length;
    const pieces = Math.ceil((length - capacity) / (frameMax - pieceHeader));
    return header + length + pieces * pieceHeader;
}
export const callItemBytes = (/**
 * @param {Uint8Array} arg
 */
(arg, frameMax = defaultFrameMax) => startCost(arg.byteLength, 48, frameMax));
export const localItemBytes = (/**
 * @param {Uint8Array} arg
 */
(arg, frameMax = defaultFrameMax) => startCost(arg.byteLength, 32, frameMax));
/**
 * @param {CallStart} start
 * @returns {number}
 */
export function startHeader(start) {
    const trace = start.values[1].trace.tag === 'Some' ? 25 : 0;
    switch (start.tag) {
        case 'StreamStart': return 48 + trace;
        case 'LocalStart': return 32 + trace;
        default: return 52 + start.values[1].key.length + trace;
    }
}
// Reusable flat scratch arrays for encoding an unchunked ordered Call frame without CallStart AST objects.
export class OrderedFrameScratch {
    /**
     * @type {bigint[]}
     */
    handles = [];
    /**
     * @type {bigint[]}
     */
    epochs = [];
    /**
     * @type {Uint8Array[]}
     */
    keys = [];
    /**
     * @type {bigint[]}
     */
    positions = [];
    /**
     * @type {number[]}
     */
    slots = [];
    /**
     * @type {number[]}
     */
    deadlines = [];
    /**
     * @type {Uint8Array[]}
     */
    args = [];
    /**
     * @type {boolean[]}
     */
    onces = [];
    /**
     * @type {SettledCursor[]}
     */
    cursors = [];
    /**
     * @returns {void}
     */
    clearRefs(count = this.keys.length) {
        const empty = emptyBytes;
        const n = count < this.keys.length ? count : this.keys.length;
        for (let i = 0; i < n; i++) {
            this.keys[i] = empty;
            this.args[i] = empty;
        }
    }
}
const emptyBytes = new Uint8Array(0);
// The socket snapshots each frame before this writer reuses the buffer.
export class CallWriter {
    bytes = new Uint8Array(0);
    view = new DataView(this.bytes.buffer);
    lastSize = -1;
    /**
     * @type {(Uint8Array) | undefined}
     */
    lastSlice;
    /**
     * @param {number} size
     * @returns {void}
     */
    ensure(size) {
        if (this.bytes.length < size) {
            const capacity = Math.max(size, this.bytes.length * 2, 256);
            this.bytes = new Uint8Array(capacity);
            this.view = new DataView(this.bytes.buffer);
            this.lastSize = -1;
            this.lastSlice = undefined;
        }
    }
    /**
     * @param {number} size
     * @returns {Uint8Array}
     */
    viewOf(size) {
        if (size === this.bytes.length)
            return this.bytes;
        if (size === this.lastSize)
            return (/**
             * @type {Uint8Array<ArrayBufferLike>}
             */
            (this.lastSlice));
        this.lastSize = size;
        return this.lastSlice = this.bytes.subarray(0, size);
    }
    /**
     * @param {readonly CallStart[]} starts
     * @param {readonly SettledCursor[]} cursors
     * @returns {Uint8Array}
     */
    encode(starts, cursors) {
        let size = callHeader + 24 * cursors.length;
        for (let i = 0; i < starts.length; i++) {
            const start = starts[i];
            size += startHeader(start) + start.values[1].arg.length;
        }
        this.ensure(size);
        const { bytes, view } = this;
        view.setUint32(0, 1, true);
        view.setUint32(4, starts.length, true);
        let at = 8;
        for (let i = 0; i < starts.length; i++) {
            const start = starts[i];
            const [length, item] = start.values;
            view.setUint32(at + 4, length, true);
            switch (start.tag) {
                case 'StreamStart': {
                    const { stream, p } = start.values[1];
                    view.setUint32(at, 0, true);
                    view.setBigUint64(at + 8, stream.t, true);
                    view.setBigUint64(at + 16, stream.n, true);
                    view.setBigUint64(at + 24, p, true);
                    at += 32;
                    break;
                }
                case 'LocalStart':
                    view.setUint32(at, 1, true);
                    view.setBigUint64(at + 8, start.values[1].id, true);
                    at += 16;
                    break;
                default: {
                    const { handle, epoch, key, position } = start.values[1];
                    view.setUint32(at, start.tag === 'NumberedStart' ? 2 : 3, true);
                    view.setBigUint64(at + 8, handle, true);
                    view.setBigUint64(at + 16, epoch, true);
                    view.setUint32(at + 24, key.length, true);
                    bytes.set(key, at + 28);
                    at += 28 + key.length;
                    view.setBigUint64(at, position, true);
                    at += 8;
                }
            }
            view.setUint32(at, item.slot, true);
            view.setUint32(at + 4, item.deadline_ms, true);
            view.setUint32(at + 8, item.arg.length, true);
            bytes.set(item.arg, at + 12);
            at += 12 + item.arg.length;
            view.setUint32(at, item.trace.tag === 'Some' ? 1 : 0, true);
            at += 4;
            if (item.trace.tag === 'Some') {
                if (item.trace.value.length !== 25)
                    throw new RangeError('Call trace must contain 25 bytes');
                bytes.set(item.trace.value, at);
                at += 25;
            }
        }
        view.setUint32(at, cursors.length, true);
        at += 4;
        for (let i = 0; i < cursors.length; i++) {
            const cursor = cursors[i];
            view.setBigUint64(at, cursor.handle, true);
            view.setBigUint64(at + 8, cursor.epoch, true);
            view.setBigUint64(at + 16, cursor.through, true);
            at += 24;
        }
        return this.viewOf(size);
    }
    /**
     * @param {bigint} handle
     * @param {bigint} epoch
     * @param {Uint8Array} key
     * @param {bigint} position
     * @param {number} slot
     * @param {number} deadline
     * @param {Uint8Array} arg
     * @param {boolean} once
     * @param {readonly SettledCursor[]} cursors
     * @param {number} cursorCount
     * @returns {Uint8Array}
     */
    encodeOrderedOne(handle, epoch, key, position, slot, deadline, arg, once, cursors, cursorCount) {
        const keyLen = key.length, argLen = arg.length;
        const size = callHeader + 52 + keyLen + argLen + 24 * cursorCount;
        this.ensure(size);
        const { bytes, view } = this;
        view.setUint32(0, 1, true);
        view.setUint32(4, 1, true);
        view.setUint32(8, once ? 3 : 2, true);
        view.setUint32(12, argLen, true);
        view.setBigUint64(16, handle, true);
        view.setBigUint64(24, epoch, true);
        view.setUint32(32, keyLen, true);
        bytes.set(key, 36);
        let at = 36 + keyLen;
        view.setBigUint64(at, position, true);
        view.setUint32(at + 8, slot, true);
        view.setUint32(at + 12, deadline, true);
        view.setUint32(at + 16, argLen, true);
        bytes.set(arg, at + 20);
        at += 20 + argLen;
        view.setUint32(at, 0, true);
        view.setUint32(at + 4, cursorCount, true);
        at += 8;
        for (let i = 0; i < cursorCount; i++) {
            const cursor = cursors[i];
            view.setBigUint64(at, cursor.handle, true);
            view.setBigUint64(at + 8, cursor.epoch, true);
            view.setBigUint64(at + 16, cursor.through, true);
            at += 24;
        }
        return this.viewOf(size);
    }
    /**
     * @param {OrderedFrameScratch} scratch
     * @param {number} count
     * @param {number} cursorCount
     * @returns {Uint8Array}
     */
    encodeOrdered(scratch, count, cursorCount) {
        const { handles, epochs, keys, positions, slots, deadlines, args, onces, cursors } = scratch;
        let size = callHeader + 24 * cursorCount;
        for (let i = 0; i < count; i++)
            size += 52 + keys[i].length + args[i].length;
        this.ensure(size);
        const { bytes, view } = this;
        view.setUint32(0, 1, true);
        view.setUint32(4, count, true);
        let at = 8;
        for (let i = 0; i < count; i++) {
            const key = keys[i], arg = args[i];
            view.setUint32(at, onces[i] ? 3 : 2, true);
            view.setUint32(at + 4, arg.length, true);
            view.setBigUint64(at + 8, handles[i], true);
            view.setBigUint64(at + 16, epochs[i], true);
            view.setUint32(at + 24, key.length, true);
            bytes.set(key, at + 28);
            at += 28 + key.length;
            view.setBigUint64(at, positions[i], true);
            view.setUint32(at + 8, slots[i], true);
            view.setUint32(at + 12, deadlines[i], true);
            view.setUint32(at + 16, arg.length, true);
            bytes.set(arg, at + 20);
            at += 20 + arg.length;
            view.setUint32(at, 0, true);
            at += 4;
        }
        view.setUint32(at, cursorCount, true);
        at += 4;
        for (let i = 0; i < cursorCount; i++) {
            const cursor = cursors[i];
            view.setBigUint64(at, cursor.handle, true);
            view.setBigUint64(at + 8, cursor.epoch, true);
            view.setBigUint64(at + 16, cursor.through, true);
            at += 24;
        }
        return this.viewOf(size);
    }
    /**
     * @param {bigint} epoch
     * @param {number} calls
     * @param {bigint} byteCount
     * @param {number} headBytes
     * @param {bigint} spentCalls
     * @param {bigint} spentBytes
     * @param {readonly SettledCursor[]} cursors
     * @returns {Uint8Array}
     */
    encodeWindow(epoch, calls, byteCount, headBytes, spentCalls, spentBytes, cursors, cursorCount = cursors.length) {
        const size = 48 + 24 * cursorCount;
        this.ensure(size);
        const { view } = this;
        view.setUint32(0, 12, true);
        view.setBigUint64(4, epoch, true);
        view.setUint32(12, calls, true);
        view.setBigUint64(16, byteCount, true);
        view.setUint32(24, headBytes, true);
        view.setBigUint64(28, spentCalls, true);
        view.setBigUint64(36, spentBytes, true);
        view.setUint32(44, cursorCount, true);
        let at = 48;
        for (let i = 0; i < cursorCount; i++) {
            const cursor = cursors[i];
            view.setBigUint64(at, cursor.handle, true);
            view.setBigUint64(at + 8, cursor.epoch, true);
            view.setBigUint64(at + 16, cursor.through, true);
            at += 24;
        }
        return this.viewOf(size);
    }
}
const maxSafeBigInt = BigInt(Number.MAX_SAFE_INTEGER);
export class SendWindow {
    epoch;
    frameMax;
    itemMax;
    argumentMax;
    smallCallFrame = false;
    spentCalls = 0n;
    spentBytes = 0n;
    /**
     * @type {bigint}
     */
    grantCalls;
    /**
     * @type {bigint}
     */
    grantBytes;
    /**
     * @type {number}
     */
    shareCalls;
    /**
     * @type {bigint}
     */
    shareBytes;
    /**
     * @type {boolean}
     */
    hasWant;
    /**
     * @type {number}
     */
    wantCalls;
    /**
     * @type {bigint}
     */
    wantBytes;
    /**
     * @type {number}
     */
    wantHead;
    /**
     * @param {bigint} epoch
     * @param {CallCredit} grant
     * @param {number} frameMax
     * @param {number} itemMax
     * @param {number} argumentMax
     * @param {WindowWant | undefined} want
     */
    constructor(epoch, grant, frameMax, itemMax, argumentMax, want) {
        this.epoch = epoch;
        this.frameMax = frameMax;
        this.itemMax = itemMax;
        this.argumentMax = argumentMax;
        this.grantCalls = grant.calls;
        this.grantBytes = grant.byte_count;
        this.shareCalls = grant.share_calls;
        this.shareBytes = grant.share_bytes;
        this.hasWant = want !== undefined;
        this.wantCalls = want?.calls ?? 0;
        this.wantBytes = want?.byte_count ?? 0n;
        this.wantHead = want?.head_bytes ?? 0;
    }
    /**
     * @param {bigint} epoch
     * @param {CallCredit} grant
     * @returns {boolean}
     */
    apply(epoch, grant) {
        return this.applyRaw(epoch, grant.calls, grant.byte_count, grant.share_calls, grant.share_bytes);
    }
    /**
     * @param {bigint} epoch
     * @param {bigint} grantCalls
     * @param {bigint} grantBytes
     * @param {number} shareCalls
     * @param {bigint} shareBytes
     * @returns {boolean}
     */
    applyRaw(epoch, grantCalls, grantBytes, shareCalls, shareBytes) {
        if (epoch !== this.epoch || grantCalls < this.grantCalls || grantBytes < this.grantBytes)
            return false;
        const grew = grantCalls > this.grantCalls || grantBytes > this.grantBytes;
        this.grantCalls = grantCalls;
        this.grantBytes = grantBytes;
        this.shareCalls = shareCalls;
        this.shareBytes = shareBytes;
        const calls = grantCalls - this.spentCalls, bytes = grantBytes - this.spentBytes;
        const head = this.hasWant ? this.wantHead : 0;
        const minCalls = BigInt(head ? (shareCalls > 1 ? shareCalls : 1) : shareCalls);
        // Both dimensions need room before the pump can spend a new grant. A
        // smaller item on another queue can fit before the reported head does.
        // A share withdrawal may still require a forfeit without grant growth.
        return (grew && head > 0 && calls > 0n && bytes >= 32n) ||
            calls > minCalls || (bytes > shareBytes && bytes > BigInt(head));
    }
    /**
     * @returns {bigint}
     */
    get nextSend() { return this.spentCalls; }
    /**
     * @returns {bigint}
     */
    get spentByteCount() { return this.spentBytes; }
    /**
     * @returns {bigint}
     */
    get availableCalls() { return this.grantCalls - this.spentCalls; }
    /**
     * @returns {bigint}
     */
    get availableBytes() { return this.grantBytes - this.spentBytes; }
    /**
     * @returns {number}
     */
    get availableCallsNum() {
        const d = this.grantCalls - this.spentCalls;
        return d > maxSafeBigInt ? Number.MAX_SAFE_INTEGER : Number(d);
    }
    /**
     * @returns {number}
     */
    get availableBytesNum() {
        const d = this.grantBytes - this.spentBytes;
        return d > maxSafeBigInt ? Number.MAX_SAFE_INTEGER : Number(d);
    }
    /**
     * @returns {void}
     */
    refused() { this.hasWant = false; }
    /**
     * @returns {{calls: bigint; bytes: bigint}}
     */
    available() {
        return { calls: this.grantCalls - this.spentCalls, bytes: this.grantBytes - this.spentBytes };
    }
    /**
     * @param {number} count
     * @param {number} cost
     * @returns {void}
     */
    spendOrdered(count, cost) {
        const countB = BigInt(count), costB = BigInt(cost);
        if (countB > this.grantCalls - this.spentCalls || costB > this.grantBytes - this.spentBytes) {
            throw new RangeError('Call credit exceeded');
        }
        this.spentCalls += countB;
        this.spentBytes += costB;
        this.smallCallFrame = count < pipelineBatch;
    }
    /**
     * @param {CallStart[]} starts
     * @param {(limit: number) => SettledCursor[]} [cursors]
     * @returns {Generator<Frame>}
     */
    *frames(starts, cursors) {
        if (!starts.length)
            return;
        let cost = 0, physical = callHeader;
        for (const start of starts) {
            const [length, item] = start.values;
            const header = startHeader(start), price = startCost(length, header, this.frameMax);
            if (length !== item.arg.length || length > this.argumentMax || price > this.itemMax || header + callHeader > this.frameMax)
                throw new RangeError('Call item exceeds the negotiated limit');
            cost += price;
            physical += header + length;
        }
        const availCalls = this.grantCalls - this.spentCalls, availBytes = this.grantBytes - this.spentBytes;
        if (BigInt(starts.length) > availCalls || BigInt(cost) > availBytes ||
            (physical > this.frameMax && starts.length !== 1))
            throw new RangeError('Call credit exceeded');
        const id = this.spentCalls;
        this.spentCalls += BigInt(starts.length);
        this.spentBytes += BigInt(cost);
        this.smallCallFrame = starts.length < pipelineBatch;
        if (physical <= this.frameMax) {
            const limit = cursors ? Math.min(64, Math.floor((this.frameMax - physical) / 24)) : 0;
            yield { tag: 'Call', values: [starts, limit > 0 ? (/**
                     * @type {(limit: number) => SettledCursor[]}
                     */
                    (cursors))(limit) : []] };
            return;
        }
        const first = starts[0], item = first.values[1], raw = item.arg;
        let at = this.frameMax - callHeader - startHeader(first);
        // Each start owns its item object. The persisted argument bytes stay intact.
        item.arg = raw.subarray(0, at);
        yield { tag: 'Call', values: [starts, []] };
        while (at < raw.length) {
            const end = Math.min(raw.length, at + this.frameMax - pieceHeader);
            yield { tag: 'CallPiece', values: [id, at, raw.subarray(at, end)] };
            at = end;
        }
    }
    /**
     * @param {number} depth
     * @param {Clock} clock
     * @param {() => void} pump
     * @returns {void}
     */
    flush(depth, clock, pump) {
        // Send a lone head now. After settlement, let the caller refill before advertising idle.
        if (depth === 1)
            pump();
        else if (this.smallCallFrame && depth >= pipelineBatch)
            clock.set(pump, 1);
        else
            afterTurn(pump);
    }
    /**
     * @param {WindowWant} want
     * @param {(reporting: boolean) => number} fillCursors
     * @returns {number}
     */
    planWindow(want, fillCursors) {
        const changed = !this.hasWant || want.calls !== this.wantCalls || want.byte_count !== this.wantBytes || want.head_bytes !== this.wantHead;
        const availCalls = this.grantCalls - this.spentCalls, availBytes = this.grantBytes - this.spentBytes;
        const keepCalls = BigInt(Math.max(want.head_bytes ? 1 : 0, this.shareCalls));
        const head = BigInt(want.head_bytes);
        const keepBytes = head > this.shareBytes ? head : this.shareBytes;
        const calls = availCalls > keepCalls ? availCalls - keepCalls : 0n;
        const bytes = availBytes > keepBytes ? availBytes - keepBytes : 0n;
        const reporting = changed || calls !== 0n || bytes !== 0n;
        const cursorCount = fillCursors(reporting);
        if (!reporting && cursorCount === 0)
            return -1;
        this.spentCalls += calls;
        this.spentBytes += bytes;
        this.hasWant = true;
        this.wantCalls = want.calls;
        this.wantBytes = want.byte_count;
        this.wantHead = want.head_bytes;
        return cursorCount;
    }
    /**
     * @param {WindowWant} want
     * @param {(reporting: boolean) => SettledCursor[]} cursors
     * @returns {Extract<Frame, {tag: 'Window'}> | undefined}
     */
    request(want, cursors) {
        const changed = !this.hasWant || want.calls !== this.wantCalls || want.byte_count !== this.wantBytes || want.head_bytes !== this.wantHead;
        const availCalls = this.grantCalls - this.spentCalls, availBytes = this.grantBytes - this.spentBytes;
        // Keep the advertised idle floor and any partial grant for the waiting head.
        const keepCalls = BigInt(Math.max(want.head_bytes ? 1 : 0, this.shareCalls));
        const head = BigInt(want.head_bytes);
        const keepBytes = head > this.shareBytes ? head : this.shareBytes;
        const calls = availCalls > keepCalls ? availCalls - keepCalls : 0n;
        const bytes = availBytes > keepBytes ? availBytes - keepBytes : 0n;
        const reporting = changed || calls !== 0n || bytes !== 0n;
        const settled = cursors(reporting);
        if (!reporting && !settled.length)
            return;
        this.spentCalls += calls;
        this.spentBytes += bytes;
        this.hasWant = true;
        this.wantCalls = want.calls;
        this.wantBytes = want.byte_count;
        this.wantHead = want.head_bytes;
        return { tag: 'Window', values: [this.epoch, { calls: want.calls, byte_count: want.byte_count, head_bytes: want.head_bytes }, this.spentCalls, this.spentBytes, settled] };
    }
}
