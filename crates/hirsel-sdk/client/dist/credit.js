/**
 * @import {CallCredit, CallStart, Frame, SettledCursor, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Clock} from './browser.js'
 */
import { afterTurn } from './browser.js';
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
    const pieces = Math.ceil(Math.max(0, length - capacity) / (frameMax - pieceHeader));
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
// The socket snapshots each frame before this writer reuses the buffer.
export class CallWriter {
    bytes = new Uint8Array(0);
    view = new DataView(this.bytes.buffer);
    /**
     * @param {readonly CallStart[]} starts
     * @param {readonly SettledCursor[]} cursors
     * @returns {Uint8Array}
     */
    encode(starts, cursors) {
        const size = starts.reduce((n, start) => n + startHeader(start) + start.values[1].arg.length, callHeader + 24 * cursors.length);
        if (this.bytes.length < size) {
            this.bytes = new Uint8Array(size);
            this.view = new DataView(this.bytes.buffer);
        }
        const { bytes, view } = this;
        view.setUint32(0, 1, true);
        view.setUint32(4, starts.length, true);
        let at = 8;
        for (const start of starts) {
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
        for (const cursor of cursors) {
            view.setBigUint64(at, cursor.handle, true);
            view.setBigUint64(at + 8, cursor.epoch, true);
            view.setBigUint64(at + 16, cursor.through, true);
            at += 24;
        }
        return size === bytes.length ? bytes : bytes.subarray(0, size);
    }
}
export class SendWindow {
    epoch;
    grant;
    frameMax;
    itemMax;
    argumentMax;
    want;
    smallCallFrame = false;
    spentCalls = 0n;
    spentBytes = 0n;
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
        this.grant = grant;
        this.frameMax = frameMax;
        this.itemMax = itemMax;
        this.argumentMax = argumentMax;
        this.want = want;
    }
    /**
     * @param {bigint} epoch
     * @param {CallCredit} grant
     * @returns {boolean}
     */
    apply(epoch, grant) {
        if (epoch !== this.epoch || grant.calls < this.grant.calls || grant.byte_count < this.grant.byte_count)
            return false;
        const grew = grant.calls > this.grant.calls || grant.byte_count > this.grant.byte_count;
        this.grant = grant;
        const calls = grant.calls - this.spentCalls, bytes = grant.byte_count - this.spentBytes;
        const head = this.want?.head_bytes ?? 0;
        // Both dimensions need room before the pump can spend a new grant. A
        // smaller item on another queue can fit before the reported head does.
        // A share withdrawal may still require a forfeit without grant growth.
        return (grew && head > 0 && calls > 0n && bytes >= 32n) ||
            calls > Math.max(grant.share_calls, head ? 1 : 0) || (bytes > grant.share_bytes && bytes > head);
    }
    /**
     * @returns {bigint}
     */
    get nextSend() { return this.spentCalls; }
    /**
     * @returns {void}
     */
    refused() { this.want = undefined; }
    /**
     * @returns {{calls: bigint; bytes: bigint}}
     */
    available() {
        return { calls: this.grant.calls - this.spentCalls, bytes: this.grant.byte_count - this.spentBytes };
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
        const room = this.available();
        if (BigInt(starts.length) > room.calls || BigInt(cost) > room.bytes ||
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
     * @param {(reporting: boolean) => SettledCursor[]} cursors
     * @returns {Extract<Frame, {tag: 'Window'}> | undefined}
     */
    request(want, cursors) {
        const changed = want.calls !== this.want?.calls || want.byte_count !== this.want?.byte_count || want.head_bytes !== this.want?.head_bytes;
        const room = this.available();
        // Keep the advertised idle floor and any partial grant for the waiting head.
        const keepCalls = BigInt(Math.max(want.head_bytes ? 1 : 0, this.grant.share_calls));
        const head = BigInt(want.head_bytes);
        const keepBytes = head > this.grant.share_bytes ? head : this.grant.share_bytes;
        const calls = room.calls > keepCalls ? room.calls - keepCalls : 0n;
        const bytes = room.bytes > keepBytes ? room.bytes - keepBytes : 0n;
        const reporting = changed || calls !== 0n || bytes !== 0n;
        const settled = cursors(reporting);
        if (!reporting && !settled.length)
            return;
        this.spentCalls += calls;
        this.spentBytes += bytes;
        this.want = want;
        return { tag: 'Window', values: [this.epoch, want, this.spentCalls, this.spentBytes, settled] };
    }
}
