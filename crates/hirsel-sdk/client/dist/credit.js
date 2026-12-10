/**
 * @import {CallCredit, CallItem, Frame, LocalItem, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Clock} from './browser.js'
 */
import { afterTurn } from './browser.js';
export const callsMax = 256;
const pipelineBatch = 8;
export const callHeader = 12;
export const callItemBytes = (/**
 * @param {Uint8Array} arg
 */
(arg) => 40 + arg.byteLength);
export const localItemBytes = (/**
 * @param {Uint8Array} arg
 */
(arg) => 24 + arg.byteLength);
/**
 * @param {readonly CallItem[]} calls
 * @param {readonly LocalItem[]} local
 * @returns {number}
 */
export function callBytes(calls, local) {
    let bytes = 0;
    for (const item of calls)
        bytes += callItemBytes(item.arg) + (item.trace.tag === 'Some' ? 25 : 0);
    for (const item of local)
        bytes += localItemBytes(item.arg) + (item.trace.tag === 'Some' ? 25 : 0);
    return bytes;
}
// The Call envelope has two counted lists, each with a fixed prefix per item.
export class CallWriter {
    bytes = new Uint8Array(0);
    view = new DataView(this.bytes.buffer);
    /**
     * @param {number} at
     * @param {CallItem['trace']} trace
     * @returns {number}
     */
    putTrace(at, trace) {
        this.view.setUint32(at, trace.tag === 'None' ? 0 : 1, true);
        if (trace.tag === 'None')
            return at + 4;
        if (trace.value.length !== 25)
            throw new RangeError('Call trace must contain 25 bytes');
        this.bytes.set(trace.value, at + 4);
        return at + 29;
    }
    /**
     * @param {readonly CallItem[]} calls
     * @param {readonly LocalItem[]} local
     * @returns {Uint8Array}
     */
    encode(calls, local) {
        const size = callHeader + callBytes(calls, local);
        if (this.bytes.length < size) {
            this.bytes = new Uint8Array(size);
            this.view = new DataView(this.bytes.buffer);
        }
        const { bytes, view } = this;
        view.setUint32(0, 1, true);
        view.setUint32(4, calls.length, true);
        let at = 8;
        for (const { stream, p, slot, deadline_ms, arg, trace } of calls) {
            view.setBigUint64(at, stream.t, true);
            view.setBigUint64(at + 8, stream.n, true);
            view.setBigUint64(at + 16, p, true);
            view.setUint32(at + 24, slot, true);
            view.setUint32(at + 28, deadline_ms, true);
            view.setUint32(at + 32, arg.byteLength, true);
            bytes.set(arg, at + 36);
            at = this.putTrace(at + 36 + arg.byteLength, trace);
        }
        view.setUint32(at, local.length, true);
        at += 4;
        for (const { id, slot, deadline_ms, arg, trace } of local) {
            view.setBigUint64(at, id, true);
            view.setUint32(at + 8, slot, true);
            view.setUint32(at + 12, deadline_ms, true);
            view.setUint32(at + 16, arg.byteLength, true);
            bytes.set(arg, at + 20);
            at = this.putTrace(at + 20 + arg.byteLength, trace);
        }
        return size === bytes.length ? bytes : bytes.subarray(0, size);
    }
}
export class SendWindow {
    epoch;
    grant;
    frameMax;
    want;
    smallCallFrame = false;
    spentCalls = 0n;
    spentBytes = 0n;
    /**
     * @param {bigint} epoch
     * @param {CallCredit} grant
     * @param {number} frameMax
     * @param {WindowWant | undefined} want
     */
    constructor(epoch, grant, frameMax, want) {
        this.epoch = epoch;
        this.grant = grant;
        this.frameMax = frameMax;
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
        this.grant = grant;
        // A grant for calls already sent only replenishes the idle floor. A
        // newly eligible queue head schedules its own pump on admission or settlement.
        return this.want?.head_bytes !== 0 || grant.calls - this.spentCalls > BigInt(grant.share_calls) ||
            grant.byte_count - this.spentBytes > grant.share_bytes;
    }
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
     * @param {number} calls
     * @param {number} bytes
     * @returns {void}
     */
    spend(calls, bytes) {
        const room = this.available();
        if (BigInt(calls) > room.calls || BigInt(bytes) > room.bytes || bytes + callHeader > this.frameMax)
            throw new RangeError('Call credit exceeded');
        this.smallCallFrame = calls < pipelineBatch;
        this.spentCalls += BigInt(calls);
        this.spentBytes += BigInt(bytes);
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
     * @returns {Extract<Frame, {tag: 'Window'}> | undefined}
     */
    request(want) {
        const changed = want.calls !== this.want?.calls || want.byte_count !== this.want?.byte_count || want.head_bytes !== this.want?.head_bytes;
        const room = this.available();
        // Keep the advertised idle floor and any partial grant for the waiting head.
        const keepCalls = BigInt(Math.max(want.head_bytes ? 1 : 0, this.grant.share_calls));
        const head = BigInt(want.head_bytes);
        const keepBytes = head > this.grant.share_bytes ? head : this.grant.share_bytes;
        const calls = room.calls > keepCalls ? room.calls - keepCalls : 0n;
        const bytes = room.bytes > keepBytes ? room.bytes - keepBytes : 0n;
        if (!changed && calls === 0n && bytes === 0n)
            return;
        this.spentCalls += calls;
        this.spentBytes += bytes;
        this.want = want;
        return { tag: 'Window', values: [this.epoch, want, this.spentCalls, this.spentBytes] };
    }
}
