/**
 * @import {Codec} from './protocol/codec.js'
 */
/**
 * @import {CallCredit, Done, QueueReply} from './protocol/frame.js'
 */
import { Frame } from './protocol/frame.js';
import { empty } from './fifo.js';
/**
 * @typedef {Extract<Frame, {tag: 'Batch'}>} Batch
 */
/**
 * @typedef {Extract<Frame, {tag: 'Credit'}>} CreditFrame
 */
/**
 * @typedef {{tag: 'Returned'; value: Uint8Array}} ReturnedOutcome
 */
/**
 * @typedef {'Decided' | 'OnceDecided'} DecidedTag
 */
/**
 * @typedef {{send_id: bigint; handle: bigint; epoch: bigint; position: bigint; result: {tag: DecidedTag; value: ReturnedOutcome}}} PooledQueueReply
 */
/**
 * @typedef {{stream: {t: bigint; n: bigint}; p: bigint; outcome: ReturnedOutcome}} PooledDone
 */
/**
 * @typedef {{tag: 'Some'; value: CallCredit}} PooledCreditOption
 */
/**
 * @typedef {{ readonly frame: Batch; readonly credit: PooledCreditOption; bytes: number }} BatchSlot
 */
const replySlots = (/**
 * @type {WeakMap<{ tag: "Batch"; values: [bigint, import("./protocol/codec.js").Server, bigint, Array<import("./protocol/codec.js").Group>, Array<Done>, Array<import("./protocol/codec.js").LocalDone>, Array<QueueReply>, import("./protocol/codec.js").Option<CallCredit>, import("./protocol/codec.js").Option<import("./protocol/codec.js").Round>]; }, BatchSlot>}
 */
(new WeakMap()));
/**
 * @param {Batch} frame
 * @returns {number | undefined}
 */
export function replyBytes(frame) {
    return replySlots.get(frame)?.bytes;
}
// Reusable wire-frame shells strictly bounded to a single Incoming drain turn.
// Every reply payload (`Uint8Array`) and `Returned` outcome is freshly allocated and owned.
class FramePool {
    /**
     * @type {BatchSlot[]}
     */
    batches = [];
    batchUsed = 0;
    /**
     * @type {PooledQueueReply[]}
     */
    ordered = [];
    orderedUsed = 0;
    /**
     * @type {PooledDone[]}
     */
    done = [];
    doneUsed = 0;
    /**
     * @type {CreditFrame[]}
     */
    credits = [];
    creditUsed = 0;
    /**
     * @param {number} bytes
     * @returns {BatchSlot}
     */
    takeBatch(bytes) {
        if (this.batchUsed < this.batches.length) {
            const slot = this.batches[this.batchUsed++];
            slot.bytes = bytes;
            return slot;
        }
        /**
         * @type {PooledCreditOption}
         */
        const credit = { tag: 'Some', value: { calls: 0n, byte_count: 0n, share_calls: 0, share_bytes: 0n } };
        /**
         * @type {Batch}
         */
        const frame = { tag: 'Batch', values: [0n, holderServer, 0n, emptyList, [], emptyList, [], noCredit, noCredit] };
        /**
         * @type {BatchSlot}
         */
        const slot = { frame, credit, bytes };
        replySlots.set(frame, slot);
        this.batches.push(slot);
        this.batchUsed++;
        return slot;
    }
    /**
     * @param {bigint} sendId
     * @param {bigint} handle
     * @param {bigint} epoch
     * @param {bigint} position
     * @param {DecidedTag} tag
     * @param {ReturnedOutcome} outcome
     * @returns {QueueReply}
     */
    takeOrdered(sendId, handle, epoch, position, tag, outcome) {
        if (this.orderedUsed < this.ordered.length) {
            const row = this.ordered[this.orderedUsed++];
            row.send_id = sendId;
            row.handle = handle;
            row.epoch = epoch;
            row.position = position;
            row.result.tag = tag;
            row.result.value = outcome;
            return row;
        }
        /**
         * @type {PooledQueueReply}
         */
        const row = { send_id: sendId, handle, epoch, position, result: { tag, value: outcome } };
        this.ordered.push(row);
        this.orderedUsed++;
        return row;
    }
    /**
     * @param {bigint} t
     * @param {bigint} n
     * @param {bigint} p
     * @param {ReturnedOutcome} outcome
     * @returns {Done}
     */
    takeDone(t, n, p, outcome) {
        if (this.doneUsed < this.done.length) {
            const row = this.done[this.doneUsed++];
            row.stream.t = t;
            row.stream.n = n;
            row.p = p;
            row.outcome = outcome;
            return row;
        }
        /**
         * @type {PooledDone}
         */
        const row = { stream: { t, n }, p, outcome };
        this.done.push(row);
        this.doneUsed++;
        return row;
    }
    /**
     * @param {bigint} epoch
     * @param {bigint} calls
     * @param {bigint} byteCount
     * @param {number} shareCalls
     * @param {bigint} shareBytes
     * @returns {CreditFrame}
     */
    takeCredit(epoch, calls, byteCount, shareCalls, shareBytes) {
        if (this.creditUsed < this.credits.length) {
            const frame = this.credits[this.creditUsed++];
            frame.values[0] = epoch;
            const grant = frame.values[1];
            grant.calls = calls;
            grant.byte_count = byteCount;
            grant.share_calls = shareCalls;
            grant.share_bytes = shareBytes;
            return frame;
        }
        /**
         * @type {CreditFrame}
         */
        const frame = { tag: 'Credit', values: [epoch, { calls, byte_count: byteCount, share_calls: shareCalls, share_bytes: shareBytes }] };
        this.credits.push(frame);
        this.creditUsed++;
        return frame;
    }
    /**
     * @returns {void}
     */
    release() {
        for (let i = 0; i < this.batchUsed; i++) {
            const { values } = this.batches[i].frame;
            empty(values[4]);
            empty(values[6]);
        }
        for (let i = 0; i < this.orderedUsed; i++)
            this.ordered[i].result.value = emptyOutcome;
        for (let i = 0; i < this.doneUsed; i++)
            this.done[i].outcome = emptyOutcome;
        this.batchUsed = this.orderedUsed = this.doneUsed = this.creditUsed = 0;
    }
}
/**
 * @typedef {{ attempt: number; data: unknown[]; bytes: bigint; bytesNum: number; pool: FramePool; adjacent: Batch[]; codec: Codec<Frame>; receive: Receive; drain(): void | Promise<void> }} Incoming
 */
/**
 * @typedef {{ schedule: (drain: () => void | Promise<void>) => void; frame: (frame: Frame) => void | Promise<void>; credit?: (epoch: bigint, calls: bigint, byteCount: bigint, shareCalls: number, shareBytes: bigint) => boolean; settle: (frames: readonly Batch[]) => void | Promise<void>; invalid: () => void | Promise<void>; capacity: (bytes: bigint) => void }} Receive
 */
const holderServer = { tag: (/**
     * @type {const}
     */
    ('Holder')) };
const readerServer = { tag: (/**
     * @type {const}
     */
    ('Reader')) };
const noCredit = { tag: (/**
     * @type {const}
     */
    ('None')) };
/**
 * @type {never[]}
 */
const emptyList = [];
/**
 * @type {ReturnedOutcome}
 */
const emptyOutcome = { tag: 'Returned', value: new Uint8Array(0) };
/**
 * @type {readonly DecidedTag[]}
 */
const decidedTags = ['Decided', 'OnceDecided'];
/**
 * @param {Uint8Array} b
 * @param {number} at
 * @returns {number}
 */
function readU32(b, at) {
    return (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;
}
const smallBigInts = [0n, 1n, 2n, 3n, 4n, 5n, 6n, 7n];
/**
 * @param {Uint8Array} b
 * @param {number} at
 * @returns {bigint}
 */
function readU64(b, at) {
    const lo = (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;
    const hi = (b[at + 4] | (b[at + 5] << 8) | (b[at + 6] << 16) | (b[at + 7] << 24)) >>> 0;
    return hi === 0 ? (lo < 8 ? smallBigInts[lo] : BigInt(lo)) : (BigInt(hi) << 32n) | BigInt(lo);
}
/**
 * @param {Uint8Array} bytes
 * @param {number} start
 * @param {number} length
 * @returns {Uint8Array}
 */
function copyPayload(bytes, start, length) {
    const out = new Uint8Array(length);
    // A byte loop costs about what a copy through a subarray view does up to here, without the view.
    if (length <= 64) {
        for (let i = 0; i < length; i++)
            out[i] = bytes[start + i];
    }
    else {
        out.set(bytes.subarray(start, start + length));
    }
    return out;
}
/**
 * @param {Uint8Array} bytes
 * @param {FramePool} pool
 * @returns {Batch | undefined}
 */
function decodeReplyBatch(bytes, pool) {
    // Batch with only Returned replies, each Decided or OnceDecided.
    if (bytes.byteLength < 48 || bytes[0] !== 6)
        return;
    const by = readU32(bytes, 12);
    if (readU32(bytes, 0) !== 6 || by > 1 || readU32(bytes, 24) !== 0)
        return;
    const legacy = readU32(bytes, 28);
    if (!legacy && readU32(bytes, 32) !== 0)
        return;
    const limit = bytes.byteLength - (legacy ? 16 : 8);
    const count = legacy || readU32(bytes, 36), header = legacy ? 32 : 44;
    let at = legacy ? 32 : 40;
    if (!count || count > (limit - at) / header)
        return;
    /**
     * @type {number}
     */
    let scan;
    if (count === 1 && !legacy) {
        const result = readU32(bytes, 72);
        if (result > 1 || readU32(bytes, 76) !== 0)
            return;
        const length = readU32(bytes, 80);
        scan = 84 + length;
        if (scan > limit)
            return;
        const creditTag = readU32(bytes, scan);
        const roundAt = creditTag === 0 ? scan + 4 : scan + 32;
        if (creditTag > 1 || roundAt + 4 !== bytes.byteLength || readU32(bytes, roundAt) !== 0)
            return;
        const slot = pool.takeBatch(bytes.byteLength), { values } = slot.frame;
        /**
         * @type {ReturnedOutcome}
         */
        const outcome = { tag: 'Returned', value: copyPayload(bytes, 84, length) };
        values[6].push(pool.takeOrdered(readU64(bytes, 40), readU64(bytes, 48), readU64(bytes, 56), readU64(bytes, 64), decidedTags[result], outcome));
        values[0] = readU64(bytes, 4);
        values[1] = by === 0 ? holderServer : readerServer;
        values[2] = readU64(bytes, 16);
        if (creditTag === 0)
            values[7] = noCredit;
        else {
            const grant = slot.credit.value;
            grant.calls = readU64(bytes, scan + 4);
            grant.byte_count = readU64(bytes, scan + 12);
            grant.share_calls = readU32(bytes, scan + 20);
            grant.share_bytes = readU64(bytes, scan + 24);
            values[7] = slot.credit;
        }
        return slot.frame;
    }
    // Validate the full reply span before acquiring pooled shells or copying payloads.
    scan = at;
    for (let i = 0; i < count; i++) {
        if (scan > limit - header || readU32(bytes, scan + header - 8) !== 0)
            return;
        if (!legacy && readU32(bytes, scan + 32) > 1)
            return;
        const length = readU32(bytes, scan + header - 4), next = scan + header + length;
        if (next > limit)
            return;
        scan = next;
    }
    if (legacy) {
        if (readU32(bytes, scan) !== 0 || readU32(bytes, scan + 4) !== 0)
            return;
        scan += 8;
    }
    const creditTag = readU32(bytes, scan);
    const roundAt = creditTag === 0 ? scan + 4 : scan + 32;
    if (creditTag > 1 || roundAt + 4 !== bytes.byteLength || readU32(bytes, roundAt) !== 0)
        return;
    const slot = pool.takeBatch(bytes.byteLength);
    const { values } = slot.frame;
    const done = values[4], ordered = values[6];
    for (let i = 0; i < count; i++) {
        const length = readU32(bytes, at + header - 4);
        // A user-supplied result decoder can inspect or transfer its entire backing buffer.
        // Parse in place, then isolate only the payload that crosses that boundary.
        /**
         * @type {ReturnedOutcome}
         */
        const outcome = { tag: 'Returned', value: copyPayload(bytes, at + header, length) };
        if (legacy)
            done.push(pool.takeDone(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), outcome));
        else
            ordered.push(pool.takeOrdered(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), readU64(bytes, at + 24), decidedTags[readU32(bytes, at + 32)], outcome));
        at += header + length;
    }
    values[0] = readU64(bytes, 4);
    values[1] = by === 0 ? holderServer : readerServer;
    values[2] = readU64(bytes, 16);
    if (creditTag === 0)
        values[7] = noCredit;
    else {
        const grant = slot.credit.value;
        grant.calls = readU64(bytes, scan + 4);
        grant.byte_count = readU64(bytes, scan + 12);
        grant.share_calls = readU32(bytes, scan + 20);
        grant.share_bytes = readU64(bytes, scan + 24);
        values[7] = slot.credit;
    }
    return slot.frame;
}
/**
 * @param {Uint8Array} bytes
 * @param {FramePool} pool
 * @returns {CreditFrame | undefined}
 */
function decodeCredit(bytes, pool) {
    if (bytes.byteLength !== 40 || bytes[0] !== 13)
        return;
    if (readU32(bytes, 0) !== 13)
        return;
    return pool.takeCredit(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), readU32(bytes, 28), readU64(bytes, 32));
}
/**
 * @param {Batch} frame
 * @returns {boolean}
 */
function isAdjacentBatch(frame) {
    const values = frame.values;
    if (values[3].length !== 0 || values[5].length !== 0 || values[8].tag !== 'None')
        return false;
    const ordered = values[6];
    if (ordered.length > 0) {
        if (values[4].length !== 0)
            return false;
        for (let i = 0; i < ordered.length; i++) {
            const result = ordered[i].result;
            if ((result.tag !== 'Decided' && result.tag !== 'OnceDecided') || (result.value.tag !== 'Returned' && result.value.tag !== 'Failed'))
                return false;
        }
        return true;
    }
    const done = values[4];
    if (done.length === 0)
        return false;
    for (let i = 0; i < done.length; i++) {
        const tag = done[i].outcome.tag;
        if (tag !== 'Returned' && tag !== 'Failed')
            return false;
    }
    return true;
}
const maxSafeLimit = BigInt(Number.MAX_SAFE_INTEGER);
/**
 * @typedef {{attempt: number; transfer: bigint; record: Uint8Array; at: number}} Assembling
 */
/**
 * @param {Frame} frame
 * @returns {boolean}
 */
function carriesComplete(frame) {
    if (frame.tag !== 'Batch')
        return false;
    const groups = frame.values[3];
    for (let i = 0; i < groups.length; i++)
        if (groups[i].tag === 'Complete')
            return true;
    return false;
}
// A host command seals the current read-ahead group.
export class Inbox {
    /**
     * @type {(Incoming) | undefined}
     */
    tail;
    buffered = 0n;
    bufferedNum = 0;
    /**
     * @type {(number) | undefined}
     */
    endedAttempt;
    /**
     * @type {(Assembling) | undefined}
     */
    assembling;
    recordLimit = 0;
    /**
     * @returns {void}
     */
    seal() { this.tail = undefined; }
    /**
     * @param {number} attempt
     * @param {Codec<Frame>} codec
     * @param {bigint} limit
     * @param {number} record
     * @param {Receive} receive
     * @returns {({data}: {data: unknown}) => void}
     */
    receiver(attempt, codec, limit, record, receive) {
        /**
         * @type {Incoming | undefined}
         */
        let spare;
        this.assembling = undefined;
        this.recordLimit = record;
        const fastLimit = limit <= maxSafeLimit ? Number(limit) : -1;
        const group = (/**
         * @returns {Incoming}
         */
        () => {
            /**
             * @type {unknown[]}
             */
            const data = [];
            /**
             * @type {Batch[]}
             */
            const adjacent = [];
            const pool = new FramePool();
            const finish = () => {
                if (fastLimit >= 0)
                    this.bufferedNum -= batch.bytesNum;
                else
                    this.buffered -= batch.bytes;
                empty(data);
                empty(adjacent);
                pool.release();
                spare = batch;
            };
            /**
             * @type {Incoming}
             */
            const batch = { attempt, data, bytes: 0n, bytesNum: 0, pool, adjacent, codec, receive, drain: () => {
                    if (this.tail === batch)
                        this.seal();
                    if (this.endedAttempt === attempt) {
                        finish();
                        return;
                    }
                    try {
                        const drained = this.drain(batch, 0);
                        if (drained !== undefined && drained instanceof Promise)
                            return drained.finally(finish);
                        finish();
                    }
                    catch (error) {
                        finish();
                        throw error;
                    }
                } };
            return batch;
        });
        return ({ data }) => {
            if (this.endedAttempt === attempt)
                return;
            const length = data instanceof Uint8Array || data instanceof ArrayBuffer ? data.byteLength : 0;
            const byteCount = length > 0 ? length : 1;
            if (fastLimit >= 0) {
                const required = this.bufferedNum + byteCount;
                if (required > fastLimit) {
                    this.endedAttempt = attempt;
                    this.seal();
                    receive.capacity(BigInt(required));
                    return;
                }
                this.bufferedNum = required;
                if (this.tail?.attempt === attempt) {
                    this.tail.data.push(data);
                    this.tail.bytesNum += byteCount;
                    return;
                }
                const batch = spare ?? group();
                spare = undefined;
                batch.bytesNum = byteCount;
                batch.data.push(data);
                receive.schedule(batch.drain);
                this.tail = batch;
                return;
            }
            const bytes = BigInt(byteCount);
            const required = this.buffered + bytes;
            if (required > limit) {
                this.endedAttempt = attempt;
                this.seal();
                receive.capacity(required);
                return;
            }
            this.buffered = required;
            if (this.tail?.attempt === attempt) {
                this.tail.data.push(data);
                this.tail.bytes += bytes;
                return;
            }
            const batch = spare ?? group();
            spare = undefined;
            batch.bytes = bytes;
            batch.data.push(data);
            receive.schedule(batch.drain);
            this.tail = batch;
        };
    }
    /**
     * @param {Incoming} batch
     * @param {number} start
     * @returns {void | Promise<void>}
     */
    drain(batch, start) {
        const { data, adjacent, pool, codec, receive } = batch;
        const native = codec === Frame;
        const creditFast = native ? receive.credit : undefined;
        for (let i = start; i < data.length; i++) {
            const message = data[i];
            /**
             * @type {Uint8Array}
             */
            let bytes;
            if (message instanceof Uint8Array)
                bytes = message;
            else if (message instanceof ArrayBuffer)
                bytes = new Uint8Array(message);
            else
                return this.invalid(batch);
            /**
             * @type {Frame | undefined}
             */
            let frame = native ? decodeReplyBatch(bytes, pool) : undefined;
            if (frame === undefined) {
                if (creditFast && bytes.byteLength === 40 && readU32(bytes, 0) === 13) {
                    if (adjacent.length) {
                        const settled = receive.settle(adjacent);
                        if (settled instanceof Promise)
                            return this.resumeCredit(settled, batch, i + 1, creditFast, bytes);
                        empty(adjacent);
                    }
                    if (creditFast(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), readU32(bytes, 28), readU64(bytes, 32)))
                        continue;
                }
                try {
                    frame = (native ? decodeCredit(bytes, pool) : undefined) ?? codec.decode(bytes);
                    frame = this.assemble(frame, bytes.byteLength, codec, batch.attempt);
                }
                catch {
                    this.assembling = undefined;
                    return this.invalid(batch);
                }
                if (frame === undefined)
                    continue;
                if (frame.tag !== 'Batch' || !isAdjacentBatch(frame)) {
                    if (adjacent.length) {
                        const settled = receive.settle(adjacent);
                        if (settled instanceof Promise)
                            return this.resumeFrame(settled, batch, i + 1, frame);
                        empty(adjacent);
                    }
                    const handled = receive.frame(frame);
                    if (handled instanceof Promise)
                        return this.resume(handled, batch, i + 1);
                    continue;
                }
            }
            if (adjacent.length && (frame.values[6].length > 0) !== (adjacent[0].values[6].length > 0)) {
                const settled = receive.settle(adjacent);
                if (settled instanceof Promise)
                    return this.resume(settled, batch, i + 1, frame);
                empty(adjacent);
            }
            adjacent.push(frame);
        }
        if (adjacent.length)
            return receive.settle(adjacent);
    }
    /**
     * @param {Incoming} arg0
     * @returns {void | Promise<void>}
     */
    invalid({ adjacent, receive }) {
        if (adjacent.length) {
            const settled = receive.settle(adjacent);
            if (settled instanceof Promise)
                return settled.then(() => receive.invalid());
        }
        return receive.invalid();
    }
    /**
     * @param {Promise<void>} done
     * @param {Incoming} batch
     * @param {number} next
     * @param {Batch} [reply]
     * @returns {Promise<void>}
     */
    resume(done, batch, next, reply) {
        return done.then(() => {
            if (reply) {
                empty(batch.adjacent);
                batch.adjacent.push(reply);
            }
            return this.drain(batch, next);
        });
    }
    /**
     * @param {Promise<void>} done
     * @param {Incoming} batch
     * @param {number} next
     * @param {Frame} frame
     * @returns {Promise<void>}
     */
    resumeFrame(done, batch, next, frame) {
        return done.then(() => {
            empty(batch.adjacent);
            const handled = batch.receive.frame(frame);
            return handled instanceof Promise ? this.resume(handled, batch, next) : this.drain(batch, next);
        });
    }
    /**
     * @param {Promise<void>} done
     * @param {Incoming} batch
     * @param {number} next
     * @param {NonNullable<Receive['credit']>} credit
     * @param {Uint8Array} bytes
     * @returns {Promise<void>}
     */
    resumeCredit(done, batch, next, credit, bytes) {
        return done.then(() => {
            empty(batch.adjacent);
            if (!credit(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), readU32(bytes, 28), readU64(bytes, 32))) {
                const handled = batch.receive.frame((/**
                 * @type {{ tag: "Credit"; values: [bigint, CallCredit]; }}
                 */
                (decodeCredit(bytes, batch.pool))));
                if (handled instanceof Promise)
                    return this.resume(handled, batch, next);
            }
            return this.drain(batch, next);
        });
    }
    // A Piece joins the open record and yields its frame only when the record is whole. A Reset
    // discards an open record, and a Batch before its last Piece breaks the publisher's order. A
    // Batch carrying a Complete, whole or assembled, stays within the offer this connection made.
    /**
     * @param {Frame} frame
     * @param {number} size
     * @param {Codec<Frame>} codec
     * @param {number} attempt
     * @returns {Frame | undefined}
     */
    assemble(frame, size, codec, attempt) {
        const open = this.assembling?.attempt === attempt ? this.assembling : undefined;
        if (frame.tag !== 'Piece') {
            if (size > this.recordLimit && carriesComplete(frame))
                throw new Error('a Complete outside the record limit');
            if (open === undefined)
                return frame;
            if (frame.tag === 'Batch')
                throw new Error('a Batch interrupted a Piece transfer');
            if (frame.tag === 'Reset')
                this.assembling = undefined;
            return frame;
        }
        const [transfer, total, offset, data] = frame.values;
        if (data.byteLength === 0)
            throw new Error('an empty Piece');
        /**
         * @type {Assembling}
         */
        let record;
        if (open === undefined) {
            if (offset !== 0 || total > this.recordLimit)
                throw new Error('a Piece transfer outside the record limit');
            record = { attempt, transfer, record: new Uint8Array(total), at: 0 };
        }
        else
            record = open;
        if (record.transfer !== transfer || record.record.byteLength !== total || record.at !== offset ||
            data.byteLength > total - offset)
            throw new Error('a Piece out of order');
        record.record.set(data, offset);
        record.at += data.byteLength;
        if (record.at < total) {
            this.assembling = record;
            return undefined;
        }
        this.assembling = undefined;
        const whole = codec.decode(record.record);
        if (!carriesComplete(whole))
            throw new Error('a Piece record without a Complete');
        return whole;
    }
}
