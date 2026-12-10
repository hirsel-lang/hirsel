/**
 * @import {Codec} from './protocol/codec.js'
 */
/**
 * @import {Done} from './protocol/frame.js'
 */
import { Frame } from './protocol/frame.js';
/**
 * @typedef {{attempt: number; data: unknown[]; bytes: bigint; drain(): Promise<void>}} Incoming
 */
/**
 * @typedef {Extract<Frame, {tag: 'Batch'}>} Batch
 */
/**
 * @typedef {{ schedule: (drain: () => Promise<void>) => void; frame: (frame: Frame) => Promise<void>; settle: (frames: readonly Batch[]) => Promise<void>; invalid: () => Promise<void>; capacity: (bytes: bigint) => void }} Receive
 */
/**
 * @param {Uint8Array} bytes
 * @returns {Batch | undefined}
 */
function decodeReplyBatch(bytes) {
    // Batch with no subscription groups, all stored replies Returned, and no local replies.
    if (bytes.byteLength < 40 || bytes[0] !== 6)
        return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const by = view.getUint32(12, true);
    if (view.getUint32(0, true) !== 6 || by > 1 || view.getUint32(24, true) !== 0)
        return;
    const count = view.getUint32(28, true), end = bytes.byteLength - 8;
    if (!count || count > (end - 32) / 32 || view.getUint32(end, true) !== 0 || view.getUint32(end + 4, true) !== 0)
        return;
    /**
     * @type {Done[]}
     */
    const done = [];
    let at = 32;
    for (let i = 0; i < count; i++) {
        if (at > end - 32 || view.getUint32(at + 24, true) !== 0)
            return;
        const length = view.getUint32(at + 28, true), next = at + 32 + length;
        if (next > end)
            return;
        const stream = { t: view.getBigUint64(at, true), n: view.getBigUint64(at + 8, true) };
        // A user-supplied result decoder can inspect or transfer its entire backing buffer.
        // Parse in place, then isolate only the payload that crosses that boundary.
        const value = new Uint8Array(length);
        value.set(bytes.subarray(at + 32, next));
        done.push({ stream, p: view.getBigUint64(at + 16, true),
            outcome: { tag: 'Returned', value } });
        at = next;
    }
    if (at === end)
        return { tag: 'Batch', values: [view.getBigUint64(4, true),
                { tag: by === 0 ? 'Holder' : 'Reader' }, view.getBigUint64(16, true), [], done, [], []] };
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
            const batch = { attempt, data, bytes: 0n, drain: async () => {
                    if (this.tail === batch)
                        this.seal();
                    try {
                        if (this.endedAttempt !== attempt)
                            await this.drain(data, adjacent, codec, receive);
                    }
                    finally {
                        this.buffered -= batch.bytes;
                        data.length = adjacent.length = 0;
                        spare = batch;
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
     * @returns {Promise<void>}
     */
    async drain(messages, adjacent, codec, receive) {
        for (let i = 0; i < messages.length; i++) {
            const message = messages[i];
            /**
             * @type {Frame}
             */
            let frame;
            try {
                if (!(message instanceof ArrayBuffer) && !(message instanceof Uint8Array))
                    throw new Error('binary Frame required');
                const bytes = message instanceof Uint8Array ? message : new Uint8Array(message);
                frame = (codec === Frame ? decodeReplyBatch(bytes) : undefined) ?? codec.decode(bytes);
            }
            catch {
                if (adjacent.length)
                    await receive.settle(adjacent);
                await receive.invalid();
                return;
            }
            const ordered = frame.tag === 'Batch' && frame.values[6].length > 0;
            if (frame.tag === 'Batch' && !frame.values[3].length && !frame.values[5].length && (ordered
                ? !frame.values[4].length && frame.values[6].every(({ result }) => result.tag === 'Decided' &&
                    (result.value.tag === 'Returned' || result.value.tag === 'Failed'))
                : frame.values[4].length > 0 && frame.values[4].every(({ outcome }) => outcome.tag === 'Returned' || outcome.tag === 'Failed'))) {
                if (adjacent.length && ordered !== (adjacent[0].values[6].length > 0)) {
                    await receive.settle(adjacent);
                    adjacent.length = 0;
                }
                adjacent.push(frame);
            }
            else {
                if (adjacent.length) {
                    await receive.settle(adjacent);
                    adjacent.length = 0;
                }
                await receive.frame(frame);
            }
        }
        if (adjacent.length)
            await receive.settle(adjacent);
    }
}
