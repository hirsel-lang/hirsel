/**
 * @import {Codec} from './protocol/codec.js'
 */
/**
 * @import {Done, QueueReply} from './protocol/frame.js'
 */
import { Frame } from './protocol/frame.js';
/**
 * @typedef {{attempt: number; data: unknown[]; bytes: bigint; drain(): void | Promise<void>}} Incoming
 */
/**
 * @typedef {Extract<Frame, {tag: 'Batch'}>} Batch
 */
/**
 * @typedef {{ schedule: (drain: () => void | Promise<void>) => void; frame: (frame: Frame) => void | Promise<void>; settle: (frames: readonly Batch[]) => void | Promise<void>; invalid: () => void | Promise<void>; capacity: (bytes: bigint) => void }} Receive
 */
/**
 * @param {Uint8Array} bytes
 * @returns {Batch | undefined}
 */
function decodeReplyBatch(bytes) {
    // Batch with only Returned replies from one kind of stored call.
    if (bytes.byteLength < 44 || bytes[0] !== 6)
        return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const by = view.getUint32(12, true);
    if (view.getUint32(0, true) !== 6 || by > 1 || view.getUint32(24, true) !== 0)
        return;
    const legacy = view.getUint32(28, true);
    if (!legacy && view.getUint32(32, true) !== 0)
        return;
    const limit = bytes.byteLength - (legacy ? 12 : 4);
    const count = legacy || view.getUint32(36, true), header = legacy ? 32 : 44;
    /**
     * @type {Done[]}
     */
    const done = [];
    /**
     * @type {QueueReply[]}
     */
    const ordered = [];
    let at = legacy ? 32 : 40;
    if (!count || count > (limit - at) / header)
        return;
    for (let i = 0; i < count; i++) {
        if (at > limit - header || view.getUint32(at + header - 8, true) !== 0)
            return;
        if (!legacy && view.getUint32(at + 32, true) !== 0)
            return;
        const length = view.getUint32(at + header - 4, true), next = at + header + length;
        if (next > limit)
            return;
        // A user-supplied result decoder can inspect or transfer its entire backing buffer.
        // Parse in place, then isolate only the payload that crosses that boundary.
        const outcome = { tag: (/**
             * @type {const}
             */
            ('Returned')), value: new Uint8Array(length) };
        outcome.value.set(bytes.subarray(at + header, next));
        if (legacy)
            done.push({ stream: { t: view.getBigUint64(at, true), n: view.getBigUint64(at + 8, true) },
                p: view.getBigUint64(at + 16, true), outcome });
        else
            ordered.push({ send_id: view.getBigUint64(at, true), handle: view.getBigUint64(at + 8, true),
                epoch: view.getBigUint64(at + 16, true), position: view.getBigUint64(at + 24, true),
                result: { tag: 'Decided', value: outcome } });
        at = next;
    }
    if (legacy) {
        if (view.getUint32(at, true) !== 0 || view.getUint32(at + 4, true) !== 0)
            return;
        at += 8;
    }
    const creditTag = view.getUint32(at, true);
    /**
     * @type {Batch['values'][7]}
     */
    let credit;
    if (creditTag === 0 && at + 4 === bytes.byteLength)
        credit = { tag: 'None' };
    else if (creditTag === 1 && at + 32 === bytes.byteLength)
        credit = { tag: 'Some', value: {
                calls: view.getBigUint64(at + 4, true), byte_count: view.getBigUint64(at + 12, true),
                share_calls: view.getUint32(at + 20, true), share_bytes: view.getBigUint64(at + 24, true),
            } };
    else
        return;
    return { tag: 'Batch', values: [view.getBigUint64(4, true),
            { tag: by === 0 ? 'Holder' : 'Reader' }, view.getBigUint64(16, true), [], done, [], ordered, credit] };
}
/**
 * @param {Uint8Array} bytes
 * @returns {Extract<Frame, {tag: 'Credit'}> | undefined}
 */
function decodeCredit(bytes) {
    if (bytes.byteLength !== 40 || bytes[0] !== 13)
        return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (view.getUint32(0, true) !== 13)
        return;
    return { tag: 'Credit', values: [view.getBigUint64(4, true), {
                calls: view.getBigUint64(12, true), byte_count: view.getBigUint64(20, true),
                share_calls: view.getUint32(28, true), share_bytes: view.getBigUint64(32, true),
            }] };
}
// A host command seals the current read-ahead group.
export class Inbox {
    /**
     * @type {(Incoming) | undefined}
     */
    tail;
    buffered = 0n;
    /**
     * @type {(number) | undefined}
     */
    endedAttempt;
    /**
     * @returns {void}
     */
    seal() { this.tail = undefined; }
    /**
     * @param {number} attempt
     * @param {Codec<Frame>} codec
     * @param {bigint} limit
     * @param {Receive} receive
     * @returns {({data}: {data: unknown}) => void}
     */
    receiver(attempt, codec, limit, receive) {
        /**
         * @type {Incoming | undefined}
         */
        let spare;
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
            /**
             * @type {Incoming}
             */
            const batch = { attempt, data, bytes: 0n, drain: () => {
                    if (this.tail === batch)
                        this.seal();
                    const finish = () => {
                        this.buffered -= batch.bytes;
                        data.length = adjacent.length = 0;
                        spare = batch;
                    };
                    if (this.endedAttempt === attempt) {
                        finish();
                        return;
                    }
                    try {
                        const drained = this.drain(data, adjacent, codec, receive);
                        if (drained instanceof Promise)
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
            const length = data instanceof ArrayBuffer || data instanceof Uint8Array ? data.byteLength : 0;
            const bytes = BigInt(Math.max(1, length));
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
     * @param {unknown[]} messages
     * @param {Batch[]} adjacent
     * @param {Codec<Frame>} codec
     * @param {Receive} receive
     * @returns {void | Promise<void>}
     */
    drain(messages, adjacent, codec, receive, start = 0) {
        for (let i = start; i < messages.length; i++) {
            const message = messages[i];
            /**
             * @type {Frame}
             */
            let frame;
            try {
                if (!(message instanceof ArrayBuffer) && !(message instanceof Uint8Array))
                    throw new Error('binary Frame required');
                const bytes = message instanceof Uint8Array ? message : new Uint8Array(message);
                frame = (codec === Frame ? decodeReplyBatch(bytes) ?? decodeCredit(bytes) : undefined) ?? codec.decode(bytes);
            }
            catch {
                if (adjacent.length) {
                    const settled = receive.settle(adjacent);
                    if (settled instanceof Promise)
                        return settled.then(() => receive.invalid());
                }
                return receive.invalid();
            }
            const ordered = frame.tag === 'Batch' && frame.values[6].length > 0;
            if (frame.tag === 'Batch' && !frame.values[3].length && !frame.values[5].length && (ordered
                ? !frame.values[4].length && frame.values[6].every(({ result }) => result.tag === 'Decided' &&
                    (result.value.tag === 'Returned' || result.value.tag === 'Failed'))
                : frame.values[4].length > 0 && frame.values[4].every(({ outcome }) => outcome.tag === 'Returned' || outcome.tag === 'Failed'))) {
                if (adjacent.length && ordered !== (adjacent[0].values[6].length > 0)) {
                    const settled = receive.settle(adjacent);
                    if (settled instanceof Promise) {
                        return settled.then(() => {
                            adjacent.length = 0;
                            adjacent.push(frame);
                            return this.drain(messages, adjacent, codec, receive, i + 1);
                        });
                    }
                    adjacent.length = 0;
                }
                adjacent.push(frame);
            }
            else {
                if (adjacent.length) {
                    const settled = receive.settle(adjacent);
                    if (settled instanceof Promise) {
                        return settled.then(() => {
                            adjacent.length = 0;
                            const handled = receive.frame(frame);
                            return handled instanceof Promise
                                ? handled.then(() => this.drain(messages, adjacent, codec, receive, i + 1))
                                : this.drain(messages, adjacent, codec, receive, i + 1);
                        });
                    }
                    adjacent.length = 0;
                }
                const handled = receive.frame(frame);
                if (handled instanceof Promise)
                    return handled.then(() => this.drain(messages, adjacent, codec, receive, i + 1));
            }
        }
        if (adjacent.length)
            return receive.settle(adjacent);
    }
}
