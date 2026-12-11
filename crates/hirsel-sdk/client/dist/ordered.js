/**
 * @import {BatchFrame} from './image.js'
 */
import { WindowRefused } from './client-api.js';
/**
 * @import {SendWindow} from './credit.js'
 */
import { callHeader, callsMax, entryKey, OrderedFrameScratch, startCost } from './credit.js';
/**
 * @import {Binding} from './lanes.js'
 */
import { mintStream, unrecovered } from './lanes.js';
/**
 * @import {Caller, Installation, InstallationRows, MemoryIssueEntry, MemoryLedger, MemorySettleEntry, MemorySlot, OwedDelivery, QueueHeader, Stored, StreamRecord} from './persistence.js'
 */
import { emptyStream, maxU64, sameCaller, streamHex } from './persistence.js';
import { intentBytes } from './publication-driver.js';
/**
 * @import {Item, Queue, Queues} from './queues.js'
 */
/**
 * @import {CallStart, Frame, QueueBinding, QueueLimits, QueueReply, SettledCursor, StoreId, Want, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Option} from './protocol/codec.js'
 */
/**
 * @typedef {Extract<Frame, {tag: 'QueueReady'}>} Ready
 */
/**
 * @typedef {Ready | Extract<Frame, {tag: 'Revoked'}>} Incoming
 */
/**
 * @typedef {{ readonly queues: Queues; caller(): Caller | null; now(): bigint; clock(): number; deadline(): number; current(): boolean; gone(slot: number): boolean; transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>; rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>; acquireLedger(): MemoryLedger | Promise<undefined> | undefined; releaseLedger(): void; shareRequest(): boolean; save(state: Installation): Promise<void>; patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>; send(frame: Frame): void; sendOrdered?: (scratch: OrderedFrameScratch, count: number, cursorCount: number) => void; pump(): void; retry(ms: number, fn: () => void): void; fail(): Promise<void>; fence(): Promise<void>; capacity(stream: string, p: bigint, request: bigint, reply: bigint): void; recovered(items: readonly Item[]): boolean; resubscribe(): Promise<void> }} Host
 */
/**
 * @typedef {{ queue: Queue; record: StreamRecord & {ordered: QueueHeader}; handle?: bigint; blocked?: boolean; cursor?: bigint; reported?: bigint; retired?: boolean; dispatched?: Item }} Claim
 */
/**
 * @typedef {{ claim: Claim; item: Item; position: bigint; bytes: bigint }} Issued
 */
/**
 * @typedef {{ claim: Claim; item: Item; outcome: OwedDelivery['outcome']; version?: bigint; group?: number }} Settlement
 */
const opt = (/**
 * @param {bigint} [value]
 * @returns {Option<bigint>}
 */
(value) => value === undefined ? { tag: 'None' } : { tag: 'Some', value });
const numberOf = (/**
 * @param {Option<bigint>} value
 */
(value) => value.tag === 'Some' ? value.value : -1n);
const sequence = (/**
 * @param {bigint} [value]
 */
(value) => (value ?? -1n) + 1n);
const sameStore = (/**
 * @param {StoreId} x
 * @param {StoreId} y
 */
(x, y) => x.hi === y.hi && x.lo === y.lo);
const fixedId = (/**
 * @param {bigint} id
 */
(id) => (/**
 * @type {QueueBinding['token']}
 */
(Array.from(intentBytes(id)))));
export class OrderedDispatch {
    host;
    nativeCodec;
    /**
     * @type {(StoreId) | undefined}
     */
    history;
    branch = 0;
    /**
     * @type {(QueueLimits) | undefined}
     */
    limits;
    owners = (/**
     * @type {Map<Queue, Claim>}
     */
    (new Map()));
    sends = (/**
     * @type {Map<bigint, Issued>}
     */
    (new Map()));
    entryKeys = (/**
     * @type {WeakMap<Binding, Uint8Array<ArrayBufferLike>>}
     */
    (new WeakMap()));
    sentBytes = 0n;
    /**
     * @type {(Claim) | undefined}
     */
    claiming;
    opening = (/**
     * @type {Set<Queue>}
     */
    (new Set()));
    /**
     * @type {Item[]}
     */
    stagedItems = [];
    stagedCount = 0;
    /**
     * @type {(Issued) | undefined}
     */
    mismatch;
    // Reusable scratch buffers strictly bounded to a single synchronous pump/settle/receipt turn.
    /**
     * @type {Queue[]}
     */
    scratchQueues = [];
    /**
     * @type {Item[]}
     */
    scratchCandidates = [];
    /**
     * @type {Claim[]}
     */
    scratchBatchClaims = [];
    /**
     * @type {Item[]}
     */
    scratchBatchItems = [];
    /**
     * @type {number[]}
     */
    scratchBatchPrices = [];
    /**
     * @type {MemoryIssueEntry[]}
     */
    scratchIssueEntries = [];
    frameScratch = new OrderedFrameScratch();
    scratchAllocated = (/**
     * @type {Map<Claim, bigint | undefined>}
     */
    (new Map()));
    scratchThrough = (/**
     * @type {Map<Claim, bigint>}
     */
    (new Map()));
    scratchSeen = (/**
     * @type {Set<bigint>}
     */
    (new Set()));
    /**
     * @type {Settlement[]}
     */
    scratchRows = [];
    /**
     * @type {Settlement[][]}
     */
    scratchUnits = [];
    /**
     * @type {MemorySettleEntry[]}
     */
    scratchSettleEntries = [];
    /**
     * @type {string[]}
     */
    scratchSettledStreams = [];
    /**
     * @type {bigint[]}
     */
    scratchSettledPositions = [];
    /**
     * @type {MemorySlot[]}
     */
    scratchReceiptSlots = [];
    /**
     * @type {Issued[]}
     */
    issuedPool = [];
    /**
     * @param {Host} host
     * @param {boolean} nativeCodec
     */
    constructor(host, nativeCodec) {
        this.host = host;
        this.nativeCodec = nativeCodec;
    }
    /**
     * @param {Claim} claim
     * @param {Item} item
     * @param {bigint} position
     * @param {bigint} bytes
     * @returns {Issued}
     */
    takeIssued(claim, item, position, bytes) {
        const slot = this.issuedPool.pop();
        if (slot) {
            slot.claim = claim;
            slot.item = item;
            slot.position = position;
            slot.bytes = bytes;
            return slot;
        }
        return { claim, item, position, bytes };
    }
    /**
     * @returns {number}
     */
    get inFlight() { return this.sends.size; }
    /**
     * @returns {readonly SettledCursor[]}
     */
    get cursorBuffer() { return this.frameScratch.cursors; }
    /**
     * @param {StoreId} history
     * @param {number} branch
     * @param {QueueLimits} limits
     * @returns {void}
     */
    open(history, branch, limits) {
        this.history = history;
        this.branch = branch;
        this.limits = limits;
    }
    /**
     * @returns {void}
     */
    close() {
        for (const { item } of this.sends.values())
            item.inFlight = undefined;
        this.stagedItems.length = this.stagedCount = 0;
        this.mismatch = undefined;
        this.sends.clear();
        this.owners.clear();
        this.opening.clear();
        this.claiming = undefined;
        this.sentBytes = 0n;
        this.history = this.limits = undefined;
    }
    /**
     * @param {Queue} queue
     * @param {SendWindow} window
     * @returns {Promise<void>}
     */
    async claim(queue, window) {
        const history = this.history, caller = this.host.caller();
        if (!history || !caller)
            return;
        const prepared = await this.host.transact(async (state) => {
            if (!sameCaller(state.caller, caller) || !queue.lease)
                return;
            const name = queue.stream;
            /**
             * @type {StreamRecord}
             */
            let record;
            /**
             * @type {string}
             */
            let stream;
            if (name) {
                stream = name;
                record = state.streams[stream];
                if (!record?.ordered || record.ordered.token !== queue.token || !sameCaller(record.caller, caller))
                    return;
            }
            else {
                const id = mintStream(this.host.now());
                stream = streamHex(id);
                if (Object.hasOwn(state.streams, stream))
                    throw new Error('queue stream collision');
                record = { ...emptyStream(caller), id, minter: state.installation,
                    ordered: { token: queue.token, epoch: 0n, genesis: true, history, branch: this.branch } };
            }
            const header = (/**
             * @type {QueueHeader}
             */
            (record.ordered));
            if (header.epoch === maxU64)
                return;
            const differentHistory = !sameStore(header.history, history) || header.branch !== this.branch;
            if (differentHistory || record.retired) {
                /**
                 * @type {Claim}
                 */
                const claim = { queue, record: { ...record, ordered: header }, retired: true };
                this.owners.set(queue, claim);
                return { claim };
            }
            let next = sequence(header.settled);
            const pending = [];
            for (const item of queue.items) {
                const stored = state.queue[item.key];
                if (!stored || !sameCaller(stored.caller, caller) || stored.queue !== queue.token)
                    return;
                if (stored.delivery) {
                    const owed = stored.delivery;
                    if (owed.stream !== stream || owed.epoch > header.epoch || (stored.position !== undefined &&
                        (header.settled === undefined || stored.position > header.settled)))
                        return;
                    continue;
                }
                if (stored.position === undefined)
                    continue;
                if (stored.position !== next++)
                    return;
                pending.push({ slot: item.call.binding?.slot ?? 0xffffffff, argument_bytes: stored.args.length, request_bytes: BigInt(this.cost(item, window)) });
            }
            if (next !== sequence(header.allocated) || pending.length > 64)
                return;
            const ordered = { ...header, epoch: header.epoch + 1n };
            const installed = { ...record, ordered };
            if (!name) {
                state.directory.push(stream);
                state.streams[stream] = installed;
                await this.host.save(state);
            }
            else if (!await this.host.patch({ [name]: installed }, {}))
                return;
            queue.stream = stream;
            /**
             * @type {Claim}
             */
            const claim = { queue, record: installed, reported: header.settled };
            /**
             * @type {Frame}
             */
            const frame = { tag: 'QueueResume', value: { stream: (/**
                     * @type {import("./persistence.js").StreamId}
                     */
                    (record.id)), history, branch: this.branch,
                    binding: { generation: fixedId(state.generation), token: fixedId(queue.token) }, epoch: ordered.epoch,
                    settled: opt(ordered.settled), allocated: opt(ordered.allocated), genesis: ordered.genesis, pending } };
            return { claim, frame };
        });
        if (!this.host.current())
            return;
        if (!prepared) {
            await this.host.fail();
            return;
        }
        if (!prepared.frame) {
            await this.retire(prepared.claim);
            return;
        }
        this.claiming = prepared.claim;
        this.owners.set(queue, prepared.claim);
        this.host.send(prepared.frame);
    }
    /**
     * @param {Item} item
     * @param {SendWindow} window
     * @returns {number}
     */
    cost(item, window) {
        return startCost(item.record.args.length, 69 + item.record.want.identity.length, window.frameMax);
    }
    /**
     * @param {Item} item
     * @returns {Uint8Array}
     */
    key(item) {
        const binding = item.call.binding;
        if (!this.nativeCodec || !binding)
            return entryKey(item.record.want);
        let key = this.entryKeys.get(binding);
        if (!key)
            this.entryKeys.set(binding, key = entryKey(item.record.want));
        return key;
    }
    /**
     * @param {Claim} claim
     * @param {Item[]} out
     * @param {number} limit
     * @returns {void}
     */
    eligible(claim, out, limit) {
        const { items } = claim.queue;
        if (claim.handle === undefined || claim.blocked || !this.limits || items.first?.record.delivery)
            return;
        const h = claim.record.ordered;
        let available = BigInt(Math.min(64, this.limits.positions)) - (sequence(h.allocated) - sequence(h.settled));
        for (let item = items.next(claim.dispatched); item && out.length < limit; item = items.next(item)) {
            if (!item.durable || item.record.delivery || item.record.retained)
                break;
            if (unrecovered(item.record.want)) {
                if (item === items.first && item.inFlight === undefined && !item.record.sent)
                    out.push(item);
                break;
            }
            if (item.inFlight !== undefined)
                continue;
            if (item.record.position === undefined && available-- <= 0n)
                break;
            out.push(item);
        }
    }
    /**
     * @param {WindowWant} want
     * @param {SendWindow} [window]
     * @returns {WindowWant}
     */
    demandInto(want, window) {
        if (!window)
            return want;
        let { calls, byte_count, head_bytes } = want;
        // The target covers outstanding sends as well as work waiting for credit.
        if (calls + this.sends.size <= callsMax) {
            calls += this.sends.size;
            byte_count += this.sentBytes;
        }
        else
            for (const { bytes } of this.sends.values()) {
                if (calls === callsMax)
                    break;
                calls++;
                byte_count += bytes;
            }
        // Request backing while the Place is admitting fresh handles. The grant
        // and all ownership checks still precede allocation and numbering.
        if (this.opening.size) {
            const availCalls = window.availableCalls, availBytes = window.availableBytes;
            for (const queue of this.opening) {
                const claim = this.owners.get(queue);
                if (claim?.handle !== undefined || claim?.blocked)
                    continue;
                const item = queue.items.first;
                if (!item?.durable || item.record.retained || item.record.delivery || calls >= callsMax)
                    continue;
                const size = this.cost(item, window);
                if (item.record.args.length > window.argumentMax || size > window.itemMax)
                    continue;
                calls++;
                byte_count += BigInt(size);
                if (availCalls < BigInt(calls) || availBytes < byte_count)
                    head_bytes ||= size;
            }
        }
        const candidates = this.scratchCandidates;
        candidates.length = 0;
        try {
            for (const claim of this.owners.values()) {
                if (calls >= callsMax)
                    break;
                this.eligible(claim, candidates, callsMax - calls);
                for (let i = 0; i < candidates.length; i++) {
                    const item = candidates[i];
                    const size = this.cost(item, window);
                    if (item.record.args.length > window.argumentMax || size > window.itemMax)
                        break;
                    calls++;
                    byte_count += BigInt(size);
                    head_bytes ||= size;
                }
                candidates.length = 0;
            }
        }
        finally {
            candidates.length = 0;
        }
        want.calls = calls;
        want.byte_count = byte_count;
        want.head_bytes = head_bytes;
        return want;
    }
    /**
     * @param {WindowWant} want
     * @param {SendWindow} [window]
     * @returns {WindowWant}
     */
    demand(want, window) {
        return this.demandInto({ calls: want.calls, byte_count: want.byte_count, head_bytes: want.head_bytes }, window);
    }
    /**
     * @param {number} limit
     * @param {boolean} defer
     * @returns {number}
     */
    fillCursors(limit, defer) {
        const out = this.frameScratch.cursors;
        let count = 0;
        for (const claim of this.owners.values())
            if (count < limit && claim.handle !== undefined && claim.cursor !== undefined) {
                // The next Call can take this cursor while the queue is still running.
                // Release it on drain or before the reported position range fills.
                const span = (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n);
                if (defer && claim.dispatched?.inFlight !== undefined && span < Math.min(64, (/**
                 * @type {QueueLimits}
                 */
                (this.limits)).positions))
                    continue;
                if (count < out.length) {
                    const slot = out[count];
                    slot.epoch = claim.record.ordered.epoch;
                    slot.handle = claim.handle;
                    slot.through = claim.cursor;
                }
                else
                    out.push({ epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor });
                count++;
                claim.reported = claim.cursor;
                claim.cursor = undefined;
            }
        return count;
    }
    /**
     * @param {number} limit
     * @param {boolean} defer
     * @returns {SettledCursor[]}
     */
    cursors(limit, defer) {
        /**
         * @type {SettledCursor[]}
         */
        const out = [];
        for (const claim of this.owners.values())
            if (out.length < limit && claim.handle !== undefined && claim.cursor !== undefined) {
                const span = (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n);
                if (defer && claim.dispatched?.inFlight !== undefined && span < Math.min(64, (/**
                 * @type {QueueLimits}
                 */
                (this.limits)).positions))
                    continue;
                out.push({ epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor });
                claim.reported = claim.cursor;
                claim.cursor = undefined;
            }
        return out;
    }
    /**
     * @param {SendWindow} window
     * @returns {void | Promise<void>}
     */
    pump(window) {
        const queues = this.scratchQueues;
        queues.length = 0;
        /**
         * @type {Item[] | undefined}
         */
        let owed;
        for (const queue of this.host.queues.owned()) {
            const first = queue.items.first;
            if (first?.durable)
                queues.push(queue);
            if (first?.record.delivery) {
                owed ??= [];
                for (const item of queue.items) {
                    if (!item.record.delivery)
                        break;
                    owed.push(item);
                }
            }
        }
        if (owed) {
            queues.length = 0;
            return this.pumpOwed(owed, window);
        }
        for (let i = 0; i < queues.length; i++) {
            const queue = queues[i];
            if (this.owners.get(queue)?.retired) {
                this.owners.delete(queue);
                queue.stream = undefined;
            }
        }
        // Place a bounded group of new queues together. Already placed queues can
        // spend their grant while these control exchanges are in flight.
        if (!this.opening.size) {
            for (let i = 0; i < queues.length; i++) {
                if (!this.owners.has(queues[i]))
                    this.opening.add(queues[i]);
                if (this.opening.size === 64)
                    break;
            }
        }
        if (!this.claiming && this.opening.size) {
            /**
             * @type {Queue | undefined}
             */
            let next;
            for (const queue of this.opening)
                if (queues.includes(queue) && !this.owners.has(queue)) {
                    next = queue;
                    break;
                }
            if (next) {
                const savedQueues = queues.slice();
                queues.length = 0;
                return this.claim(next, window).then(() => this.pumpQueues(savedQueues, window, 0));
            }
            this.opening.clear();
        }
        const result = this.pumpQueues(queues, window, 0);
        queues.length = 0;
        return result;
    }
    /**
     * @param {Item[]} owed
     * @param {SendWindow} window
     * @returns {Promise<void>}
     */
    async pumpOwed(owed, window) {
        for (const { queue } of owed) {
            const owner = this.owners.get(queue);
            if (owner?.retired || owner?.handle !== undefined)
                continue;
            if (!owner && !this.claiming)
                await this.claim(queue, window);
            return;
        }
        owed.sort((a, b) => {
            const x = (/**
             * @type {OwedDelivery}
             */
            (a.record.delivery)), y = (/**
             * @type {OwedDelivery}
             */
            (b.record.delivery));
            return x.unit === y.unit ? x.index - y.index : x.unit < y.unit ? -1 : 1;
        });
        const first = (/**
         * @type {OwedDelivery}
         */
        (owed[0].record.delivery)).unit;
        const unit = owed.filter(item => (/**
         * @type {OwedDelivery}
         */
        (item.record.delivery)).unit === first);
        if (!await this.receipt(unit, unit.length, () => this.host.recovered(unit)))
            await this.host.fail();
        else {
            await this.host.resubscribe();
            this.host.pump();
        }
    }
    /**
     * @param {readonly Queue[]} queues
     * @returns {void}
     */
    finishPumpQueues(queues) {
        if (!this.opening.size && !this.claiming) {
            for (let i = 0; i < queues.length; i++)
                if (!this.owners.has(queues[i])) {
                    this.host.pump();
                    break;
                }
        }
    }
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} startQueue
     * @returns {void | Promise<void>}
     */
    pumpQueues(queues, window, startQueue) {
        const claims = this.scratchBatchClaims, items = this.scratchBatchItems, prices = this.scratchBatchPrices;
        const candidates = this.scratchCandidates;
        let count = 0, size = 0, availCalls = window.availableCalls, availBytes = window.availableBytes;
        try {
            for (let qi = startQueue; qi < queues.length; qi++) {
                const queue = queues[qi], claim = this.owners.get(queue);
                if (!claim || this.opening.has(queue))
                    continue;
                candidates.length = 0;
                this.eligible(claim, candidates, Math.min(callsMax + 1, Number(availCalls) + 1));
                for (let ci = 0; ci < candidates.length; ci++) {
                    const item = candidates[ci], slot = item.call.binding?.slot;
                    if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
                        if (item !== queue.items.first)
                            break;
                        return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi, claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, { tag: 'Failed', value: { tag: 'Gone' } });
                    }
                    const price = this.cost(item, window), length = item.record.args.length;
                    if (length > window.argumentMax || price > window.itemMax) {
                        if (item.record.position === undefined) {
                            item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
                                new WindowRefused(price, window.itemMax));
                            return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi, claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, 'WindowRefused');
                        }
                        break;
                    }
                    if (count && (size + price + callHeader > window.frameMax || count === callsMax)) {
                        const issued = this.issueBatch(claims, items, prices, count, size, window);
                        count = size = 0;
                        if (issued === false)
                            return;
                        if (issued instanceof Promise) {
                            const savedQueues = queues === this.scratchQueues ? queues.slice() : queues, rest = candidates.slice(ci);
                            return issued.then(ok => ok ? this.pumpContinue(savedQueues, window, qi, claim, rest) : undefined);
                        }
                        availCalls = window.availableCalls;
                        availBytes = window.availableBytes;
                    }
                    if (count + 1 > availCalls || size + price > availBytes)
                        break;
                    claims[count] = claim;
                    items[count] = item;
                    prices[count] = price;
                    count++;
                    size += price;
                }
                candidates.length = 0;
            }
            if (count) {
                const issued = this.issueBatch(claims, items, prices, count, size, window);
                count = 0;
                if (issued instanceof Promise) {
                    const savedQueues = queues === this.scratchQueues ? queues.slice() : queues;
                    return issued.then(() => this.finishPumpQueues(savedQueues));
                }
            }
            this.finishPumpQueues(queues);
        }
        finally {
            claims.length = items.length = prices.length = candidates.length = 0;
        }
    }
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} qi
     * @param {Claim[]} claims
     * @param {Item[]} items
     * @param {number[]} prices
     * @param {number} size
     * @param {Item} item
     * @param {string | {tag: 'Failed'; value: {tag: 'Gone'}}} why
     * @returns {Promise<void>}
     */
    async pumpRefuse(queues, window, qi, claims, items, prices, size, item, why) {
        await this.host.queues.refuse(item.call, why);
        if (items.length && !await this.issueBatch(claims, items, prices, items.length, size, window))
            return;
        await this.pumpQueues(queues, window, qi + 1);
    }
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} qi
     * @param {Claim} claim
     * @param {Item[]} rest
     * @returns {Promise<void>}
     */
    async pumpContinue(queues, window, qi, claim, rest) {
        /**
         * @type {Claim[]}
         */
        const claims = [];
        /**
         * @type {Item[]}
         */
        const items = [];
        /**
         * @type {number[]}
         */
        const prices = [];
        let size = 0, availCalls = window.availableCalls, availBytes = window.availableBytes;
        for (const item of rest) {
            const slot = item.call.binding?.slot;
            if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
                if (item !== claim.queue.items.first)
                    break;
                await this.host.queues.refuse(item.call, { tag: 'Failed', value: { tag: 'Gone' } });
                break;
            }
            const price = this.cost(item, window), length = item.record.args.length;
            if (length > window.argumentMax || price > window.itemMax) {
                if (item.record.position === undefined) {
                    item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
                        new WindowRefused(price, window.itemMax));
                    await this.host.queues.refuse(item.call, 'WindowRefused');
                }
                break;
            }
            if (items.length && (size + price + callHeader > window.frameMax || items.length === callsMax)) {
                if (!await this.issueBatch(claims, items, prices, items.length, size, window))
                    return;
                claims.length = items.length = prices.length = size = 0;
                availCalls = window.availableCalls;
                availBytes = window.availableBytes;
            }
            if (items.length + 1 > availCalls || size + price > availBytes)
                break;
            claims.push(claim);
            items.push(item);
            prices.push(price);
            size += price;
        }
        if (items.length && !await this.issueBatch(claims, items, prices, items.length, size, window))
            return;
        await this.pumpQueues(queues, window, qi + 1);
    }
    /**
     * @param {readonly Claim[]} claims
     * @param {readonly Item[]} items
     * @param {readonly number[]} prices
     * @param {number} count
     * @param {number} totalCost
     * @param {SendWindow} window
     * @returns {boolean | Promise<boolean>}
     */
    issueBatch(claims, items, prices, count, totalCost, window) {
        const acquired = this.host.acquireLedger();
        if (acquired instanceof Promise)
            return acquired.then(() => this.host.fail().then(() => false));
        if (acquired) {
            const ledger = acquired, entries = this.scratchIssueEntries, fs = this.frameScratch;
            const { handles, epochs, keys, positions, slots, deadlines, args, onces } = fs;
            const allocatedMap = this.scratchAllocated;
            let ok = true, physical = callHeader, positionInFrame = window.nextSend;
            const id = positionInFrame, defaultDeadline = this.host.deadline();
            /**
             * @type {Claim | undefined}
             */
            let singleClaim;
            /**
             * @type {bigint | undefined}
             */
            let singleAllocated;
            let multiClaims = false;
            /**
             * @type {number | undefined}
             */
            let nowClock;
            try {
                for (let i = 0; i < count; i++) {
                    const claim = claims[i], item = items[i], name = (/**
                     * @type {string}
                     */
                    (claim.queue.stream));
                    /**
                     * @type {bigint | undefined}
                     */
                    let allocated;
                    if (claim === singleClaim)
                        allocated = singleAllocated;
                    else if (multiClaims && allocatedMap.has(claim))
                        allocated = allocatedMap.get(claim);
                    else {
                        if (!this.authority(ledger, claim)) {
                            ok = false;
                            break;
                        }
                        allocated = claim.record.ordered.allocated;
                        if (!singleClaim) {
                            singleClaim = claim;
                            singleAllocated = allocated;
                        }
                        else {
                            if (!multiClaims) {
                                multiClaims = true;
                                allocatedMap.set(singleClaim, singleAllocated);
                            }
                            allocatedMap.set(claim, allocated);
                        }
                    }
                    const r = item.record, once = unrecovered(r.want);
                    const position = once ? positionInFrame : r.position ?? sequence(allocated);
                    positionInFrame++;
                    if (position > maxU64) {
                        ok = false;
                        break;
                    }
                    const slot = ledger.slot(r.queue, r.order, item.memorySlot);
                    if (!slot || slot.intent !== r.intent) {
                        ok = false;
                        break;
                    }
                    item.memorySlot = slot;
                    const allocate = !once && r.position === undefined;
                    if (allocate) {
                        if (multiClaims)
                            allocatedMap.set(claim, position);
                        else
                            singleAllocated = position;
                    }
                    if (i < entries.length) {
                        const e = entries[i];
                        e.stream = name;
                        e.slot = slot;
                        e.position = position;
                        e.once = once;
                        e.allocate = allocate;
                    }
                    else
                        entries.push({ stream: name, slot, position, once, allocate });
                    const key = this.key(item);
                    handles[i] = (/**
                     * @type {bigint}
                     */
                    (claim.handle));
                    epochs[i] = claim.record.ordered.epoch;
                    keys[i] = key;
                    positions[i] = position;
                    slots[i] = item.call.binding?.slot ?? 0xffffffff;
                    deadlines[i] = r.deadlineMs === undefined ? defaultDeadline
                        : Math.max(0, Math.min(defaultDeadline, r.at + r.deadlineMs - (nowClock ??= this.host.clock())));
                    args[i] = r.args;
                    onces[i] = once;
                    physical += 52 + key.length + r.args.length;
                }
                if (ok) {
                    ledger.commitIssue(entries, count);
                    let sendId = id;
                    for (let i = 0; i < count; i++) {
                        const claim = claims[i], item = items[i], e = entries[i], bytes = BigInt(prices[i]);
                        claim.record.sent = true;
                        if (e.allocate)
                            claim.record.ordered.allocated = e.position;
                        if (!e.once) {
                            claim.dispatched = item;
                            ((/**
                             * @type {{position?: bigint}}
                             */
                            (item.record))).position = e.position;
                        }
                        else
                            ((/**
                             * @type {{sent?: true}}
                             */
                            (item.record))).sent = true;
                        item.inFlight = sendId;
                        this.sends.set(sendId++, this.takeIssued(claim, item, e.position, bytes));
                        this.sentBytes += bytes;
                    }
                    this.host.queues.dispatched(items, count);
                }
            }
            finally {
                if (multiClaims)
                    allocatedMap.clear();
                for (let i = 0; i < count && i < entries.length; i++)
                    entries[i].slot = (/**
                     * @type {MemorySlot}
                     */
                    ((/**
                     * @type {unknown}
                     */
                    (undefined))));
                this.host.releaseLedger();
            }
            if (!this.host.current()) {
                fs.clearRefs();
                return false;
            }
            if (!ok) {
                fs.clearRefs();
                return this.host.fail().then(() => false);
            }
            if (this.host.sendOrdered && physical <= window.frameMax) {
                window.spendOrdered(count, totalCost);
                const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
                this.host.sendOrdered(fs, count, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
                fs.clearRefs();
                return true;
            }
            /**
             * @type {CallStart[]}
             */
            const starts = new Array(count);
            for (let i = 0; i < count; i++)
                starts[i] = { tag: onces[i] ? 'OnceStart' : 'NumberedStart', values: [args[i].length, {
                            handle: handles[i], epoch: epochs[i], key: keys[i], position: positions[i],
                            slot: slots[i], deadline_ms: deadlines[i], arg: args[i], trace: { tag: 'None' }
                        }] };
            fs.clearRefs();
            for (const frame of window.frames(starts, room => this.cursors(room, false)))
                this.host.send(frame);
            return true;
        }
        const batchItems = items === this.scratchBatchItems ? items.slice(0, count) : items;
        const batchClaims = claims === this.scratchBatchClaims ? claims.slice(0, count) : claims;
        const batchPrices = prices === this.scratchBatchPrices ? prices.slice(0, count) : prices;
        const save = this.host.rows(state => {
            /**
             * @type {Record<string, Stored>}
             */
            const edits = {};
            /**
             * @type {Record<string, Claim['record']>}
             */
            const records = {};
            /**
             * @type {CallStart[]}
             */
            const starts = [];
            /**
             * @type {Issued[]}
             */
            const issued = [];
            const id = window.nextSend;
            let positionInFrame = id;
            for (let i = 0; i < count; i++) {
                const claim = batchClaims[i], item = batchItems[i], price = batchPrices[i];
                const name = (/**
                 * @type {string}
                 */
                (claim.queue.stream));
                if (!records[name]) {
                    if (!this.authority(state, claim))
                        return;
                    records[name] = { ...claim.record, sent: true, ordered: { ...claim.record.ordered } };
                }
                const ordered = records[name].ordered, r = item.record, once = unrecovered(r.want);
                const position = once ? positionInFrame : r.position ?? sequence(ordered.allocated);
                positionInFrame++;
                if (position > maxU64 || !state.intent(item.key))
                    return;
                if (!once && r.position === undefined)
                    ordered.allocated = position;
                edits[item.key] = once ? { ...r, sent: true } : { ...r, position };
                const remaining = r.deadlineMs === undefined ? this.host.deadline() :
                    Math.max(0, Math.min(this.host.deadline(), r.at + r.deadlineMs - this.host.clock()));
                starts.push({ tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
                            handle: (/**
                             * @type {bigint}
                             */
                            (claim.handle)), epoch: ordered.epoch, key: this.key(item), position, slot: item.call.binding?.slot ?? 0xffffffff,
                            deadline_ms: remaining, arg: r.args, trace: { tag: 'None' }
                        }] });
                issued.push({ claim, item, position, bytes: BigInt(price) });
            }
            const commit = () => {
                let send = id;
                for (const entry of issued) {
                    const { item, claim } = entry;
                    claim.record = records[(/**
                     * @type {string}
                     */
                    (claim.queue.stream))];
                    if (!unrecovered(item.record.want))
                        claim.dispatched = item;
                    item.record = edits[item.key];
                    item.inFlight = send;
                    this.sends.set(send++, entry);
                    this.sentBytes += entry.bytes;
                }
                this.host.queues.dispatched(batchItems, count);
                return starts;
            };
            const committed = this.host.patch(records, edits);
            return committed === true ? commit() : committed.then(ok => ok ? commit() : undefined);
        });
        const send = (/**
         * @param {CallStart[] | undefined} saved
         */
        (saved) => {
            if (!this.host.current())
                return false;
            if (!saved)
                return this.host.fail().then(() => false);
            for (const frame of window.frames(saved, room => this.cursors(room, false)))
                this.host.send(frame);
            return true;
        });
        return save instanceof Promise ? save.then(send) : send(save);
    }
    /**
     * @param {Pick<InstallationRows, 'caller' | 'stream'>} state
     * @param {Claim} claim
     * @returns {boolean}
     */
    authority(state, claim, localRetirement = false) {
        const current = state.stream((/**
         * @type {string}
         */
        (claim.queue.stream)));
        if (!this.host.current() || !this.history || !current?.ordered || !claim.queue.lease)
            return false;
        const historyMatches = sameStore(this.history, current.ordered.history) && current.ordered.branch === this.branch;
        return (localRetirement && claim.retired || historyMatches && !current.retired) &&
            sameCaller(state.caller, this.host.caller()) && sameCaller(current.caller, state.caller) &&
            current.ordered.token === claim.queue.token && current.ordered.epoch === claim.record.ordered.epoch &&
            this.owners.get(claim.queue) === claim;
    }
    /**
     * @param {Incoming} frame
     * @returns {Promise<void>}
     */
    async control(frame) {
        if (frame.tag === 'Revoked') {
            const issued = this.sends.get(frame.value);
            if (!issued) {
                await this.host.fail();
                return;
            }
            this.forgetSend(frame.value, issued);
            if (this.owners.get(issued.claim.queue) === issued.claim)
                this.owners.delete(issued.claim.queue);
            this.host.pump();
            return;
        }
        const claim = this.claiming;
        const [stream, epoch, status] = frame.values;
        if (!claim || streamHex(stream) !== claim.queue.stream || epoch !== claim.record.ordered.epoch) {
            await this.host.fail();
            return;
        }
        this.claiming = undefined;
        if (status.tag === 'QueueFull' || status.tag === 'TooEarly') {
            claim.blocked = true;
            this.host.retry(status.tag === 'TooEarly' ? Math.max(1, Number(status.value - this.host.now())) : 25, () => {
                if (this.owners.get(claim.queue) === claim)
                    this.owners.delete(claim.queue);
                this.host.pump();
            });
        }
        else if (status.tag === 'HistoryMissing') {
            claim.retired = true;
            await this.retire(claim, claim.record.ordered.genesis);
        }
        else if (status.tag === 'QueueCapacity') {
            const [position, request, reply] = status.values;
            if (position <= (claim.record.ordered.settled ?? -1n) || position > (claim.record.ordered.allocated ?? -1n)) {
                await this.host.fail();
                return;
            }
            claim.blocked = true;
            this.host.capacity((/**
             * @type {string}
             */
            (claim.queue.stream)), position, request, reply);
        }
        else if (status.tag === 'Owned') {
            const [handle, c, q] = status.values, h = claim.record.ordered;
            if (numberOf(c) !== (h.settled ?? -1n) || numberOf(q) < numberOf(c) || numberOf(q) > (h.allocated ?? -1n)) {
                await this.host.fail();
                return;
            }
            const installed = await this.host.rows(async (state) => {
                if (!this.authority(state, claim))
                    return false;
                const record = { ...claim.record, ordered: { ...h, genesis: false } };
                if (!await this.host.patch({ [(/**
                     * @type {string}
                     */
                    (claim.queue.stream))]: record }, {}))
                    return false;
                claim.record = record;
                claim.handle = handle;
                return true;
            });
            if (!installed) {
                await this.host.fail();
                return;
            }
            const head = claim.queue.items.first;
            if (head?.record.sent && !head.record.delivery && head.inFlight === undefined) {
                const applied = await this.settle([{ claim, item: head, outcome: { tag: 'LocallyUnknown' } }], new Map());
                if (!applied) {
                    await this.host.fail();
                    return;
                }
            }
        }
        else {
            await this.host.fail();
            return;
        }
        this.host.pump();
    }
    /**
     * @param {Claim} claim
     * @returns {Promise<void>}
     */
    async retire(claim, genesisRefused = false) {
        /**
         * @type {Array<{claim: Claim; item: Item; outcome: OwedDelivery['outcome']}>}
         */
        const ambiguous = [];
        for (const item of claim.queue.items) {
            if (item.record.delivery)
                continue;
            if (!item.record.sent && item.record.position === undefined) {
                if (genesisRefused)
                    ambiguous.push({ claim, item, outcome: { tag: 'Refused', value: { tag: 'HistoryUnavailable' } } });
                break;
            }
            ambiguous.push({ claim, item, outcome: { tag: 'LocallyUnknown' } });
        }
        if (!await this.settle(ambiguous, new Map(), undefined, claim)) {
            await this.host.fail();
            return;
        }
        this.host.pump();
    }
    /**
     * @param {readonly BatchFrame[]} frames
     * @param {(frame: BatchFrame) => boolean | Promise<boolean>} publish
     * @param {Iterable<bigint>} seen
     * @param {readonly Settlement[][]} units
     * @param {number} unitCount
     * @param {number} startIndex
     * @returns {boolean | Promise<boolean>}
     */
    deliverAdjacent(frames, publish, seen, units, unitCount, startIndex) {
        if (startIndex === 0) {
            for (const id of seen)
                this.forgetSend(id, (/**
                 * @type {Issued}
                 */
                (this.sends.get(id))));
        }
        for (let i = startIndex; i < unitCount; i++) {
            const unit = units[i];
            this.stagedCount = unit.length;
            for (let j = 0; j < unit.length; j++) {
                const { item, outcome, version } = unit[j];
                this.host.queues.publish(item, outcome, (/**
                 * @type {bigint}
                 */
                (version)));
                this.stagedItems[j] = item;
            }
            const published = publish(frames[i]);
            if (published === false)
                return false;
            if (published instanceof Promise) {
                const remainingUnits = units === this.scratchUnits
                    ? units.slice(i + 1, unitCount).map(u => u.slice())
                    : units.slice(i + 1, unitCount);
                const remainingFrames = frames.slice(i + 1);
                return published.then(ok => ok
                    ? this.deliverAdjacent(remainingFrames, publish, [], remainingUnits, remainingUnits.length, 0) : false);
            }
        }
        return true;
    }
    // Each wire unit keeps its version and receipt boundary. Only its first
    // durable write is shared with the adjacent, independently validated units.
    /**
     * @param {readonly BatchFrame[]} frames
     * @param {(frame: BatchFrame) => boolean | Promise<boolean>} publish
     * @returns {boolean | undefined | Promise<boolean | undefined>}
     */
    adjacent(frames, publish) {
        const through = this.scratchThrough, seen = this.scratchSeen;
        const rows = this.scratchRows, units = this.scratchUnits;
        through.clear();
        seen.clear();
        rows.length = 0;
        const unitCount = frames.length;
        try {
            for (let group = 0; group < unitCount; group++) {
                const frame = frames[group];
                let unit = units[group];
                if (unit)
                    unit.length = 0;
                else
                    units[group] = unit = [];
                const frameRows = frame.values[6];
                for (let r = 0; r < frameRows.length; r++) {
                    const row = frameRows[r];
                    const send = this.sends.get(row.send_id);
                    if (!send || seen.has(row.send_id) || row.result.tag !== 'Decided')
                        return undefined;
                    const { claim, item, position } = send, outcome = row.result.value;
                    if (unrecovered(item.record.want) || this.owners.get(claim.queue) !== claim ||
                        row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== position ||
                        position !== sequence(through.get(claim) ?? claim.record.ordered.settled) ||
                        (outcome.tag !== 'Returned' && outcome.tag !== 'Failed'))
                        return undefined;
                    try {
                        if (outcome.tag === 'Returned')
                            item.call.validate?.(outcome.value);
                    }
                    catch {
                        return undefined;
                    }
                    seen.add(row.send_id);
                    through.set(claim, position);
                    const settlement = { claim, item, outcome, version: frame.values[0], group };
                    unit.push(settlement);
                    rows.push(settlement);
                }
            }
            const settled = this.settle(rows, through);
            if (settled === true)
                return this.deliverAdjacent(frames, publish, seen, units, unitCount, 0);
            if (settled === false)
                return false;
            const seenCopy = [...seen];
            /**
             * @type {Settlement[][]}
             */
            const unitsCopy = new Array(unitCount);
            for (let i = 0; i < unitCount; i++)
                unitsCopy[i] = units[i].slice();
            return settled.then(ok => ok ? this.deliverAdjacent(frames, publish, seenCopy, unitsCopy, unitCount, 0) : false);
        }
        finally {
            through.clear();
            seen.clear();
            rows.length = 0;
            for (let i = 0; i < unitCount && i < units.length; i++)
                units[i].length = 0;
        }
    }
    /**
     * @param {readonly QueueReply[]} rows
     * @param {bigint} version
     * @returns {Promise<boolean>}
     */
    async answers(rows, version) {
        const through = (/**
         * @type {Map<Claim, bigint>}
         */
        (new Map())), retired = (/**
         * @type {Set<bigint>}
         */
        (new Set())), ambiguous = (/**
         * @type {Set<Claim>}
         */
        (new Set()));
        /**
         * @type {Array<{claim: Claim; item: Item; outcome: OwedDelivery['outcome']}>}
         */
        const terminal = [];
        this.stagedItems.length = this.stagedCount = 0;
        try {
            for (const row of rows) {
                const send = this.sends.get(row.send_id);
                if (!send || retired.has(row.send_id))
                    return false;
                retired.add(row.send_id);
                const { item, claim } = send, result = row.result;
                if (row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== send.position)
                    return false;
                if (this.owners.get(claim.queue) !== claim)
                    continue;
                const once = unrecovered(item.record.want);
                if (result.tag === 'Settled') {
                    if (once || row.position > (claim.record.ordered.settled ?? -1n) || row.position > result.value)
                        return false;
                    continue;
                }
                if ((result.tag === 'RetryOnce' || result.tag === 'OnceDecided') !== once)
                    return false;
                if (result.tag === 'RetryNumbered') {
                    claim.dispatched = undefined;
                    if (result.value.tag === 'Refused' && result.value.value.tag === 'RequestMismatch') {
                        if (this.mismatch)
                            return false;
                        this.mismatch = send;
                    }
                    continue;
                }
                const outcome = result.value;
                if (once && (result.tag === 'RetryOnce' || outcome.tag === 'InDoubt' || outcome.tag === 'Abandoned')) {
                    ambiguous.add(claim);
                    continue;
                }
                if (outcome.tag === 'InDoubt' || outcome.tag === 'Abandoned')
                    return false;
                if (!once) {
                    const settled = through.get(claim) ?? claim.record.ordered.settled;
                    if (settled !== undefined && row.position <= settled)
                        continue;
                    if (row.position !== sequence(settled))
                        return false;
                    through.set(claim, row.position);
                }
                if (outcome.tag === 'Returned')
                    item.call.validate?.(outcome.value);
                terminal.push({ claim, item, outcome });
            }
        }
        catch {
            return false;
        }
        if (terminal.length) {
            const settled = this.settle(terminal, through, version);
            if (settled !== true && !await settled)
                return false;
        }
        this.stagedCount = terminal.length;
        for (let i = 0; i < terminal.length; i++) {
            const { item, outcome } = terminal[i];
            this.stagedItems[i] = item;
            this.host.queues.publish(item, outcome, version);
        }
        if (this.mismatch)
            this.host.queues.publish(this.mismatch.item, { tag: 'Refused', value: { tag: 'RequestMismatch' } }, version);
        for (const id of retired) {
            this.forgetSend(id, (/**
             * @type {Issued}
             */
            (this.sends.get(id))));
        }
        for (const claim of ambiguous)
            this.owners.delete(claim.queue);
        if (!terminal.length)
            this.host.pump();
        return true;
    }
    /**
     * @param {bigint} id
     * @param {Issued} issued
     * @returns {void}
     */
    forgetSend(id, issued) {
        if (issued.item.inFlight === id)
            issued.item.inFlight = undefined;
        this.sends.delete(id);
        this.sentBytes -= issued.bytes;
        if (issued !== this.mismatch && this.issuedPool.length < callsMax) {
            issued.claim = (/**
             * @type {Claim}
             */
            ((/**
             * @type {unknown}
             */
            (undefined))));
            issued.item = (/**
             * @type {Item}
             */
            ((/**
             * @type {unknown}
             */
            (undefined))));
            this.issuedPool.push(issued);
        }
    }
    /**
     * @param {readonly Settlement[]} rows
     * @param {Map<Claim, bigint>} through
     * @param {bigint} [version]
     * @param {Claim} [retiring]
     * @returns {boolean | Promise<boolean>}
     */
    settle(rows, through, version, retiring) {
        const acquired = this.host.acquireLedger();
        if (acquired instanceof Promise)
            return acquired.then(() => false);
        if (acquired) {
            const ledger = acquired;
            const entries = this.scratchSettleEntries;
            const settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
            let ok = true, entryCount = 0, settledCount = 0;
            try {
                if (retiring && !this.authority(ledger, retiring, true))
                    ok = false;
                const unit = ok ? ledger.nextDeliveryUnit(rows.length ? rows[rows.length - 1].group ?? 0 : 0) : 0n;
                if (ok && unit > maxU64)
                    ok = false;
                if (!ok)
                    return false;
                let groupUnit = unit;
                let lastGroup = 0;
                let index = 0;
                /**
                 * @type {Claim | undefined}
                 */
                let checked;
                for (let i = 0; i < rows.length; i++) {
                    const { claim, item, outcome, group = 0, version: frameVersion = version } = rows[i];
                    if (group !== lastGroup) {
                        groupUnit = unit + BigInt(group);
                        if (groupUnit > maxU64) {
                            ok = false;
                            break;
                        }
                        index = 0;
                        lastGroup = group;
                    }
                    if (claim !== checked) {
                        if (!this.authority(ledger, claim, claim === retiring)) {
                            ok = false;
                            break;
                        }
                        checked = claim;
                    }
                    const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
                    if (!slot || slot.delivery || slot.intent !== item.record.intent || !sameCaller(slot.caller, ledger.caller)) {
                        ok = false;
                        break;
                    }
                    const retained = this.host.queues.retainedFailure(item, outcome, frameVersion);
                    if (retained === undefined) {
                        ok = false;
                        break;
                    }
                    item.memorySlot = slot;
                    /**
                     * @type {OwedDelivery}
                     */
                    const delivery = {
                        unit: groupUnit, index: index++, version: frameVersion, outcome,
                        stream: (/**
                         * @type {string}
                         */
                        (claim.queue.stream)), epoch: claim.record.ordered.epoch,
                    };
                    if (entryCount < entries.length) {
                        const e = entries[entryCount];
                        e.slot = slot;
                        e.delivery = delivery;
                        e.retained = retained === null ? undefined : retained;
                    }
                    else
                        entries.push(retained === null ? { slot, delivery } : { slot, delivery, retained });
                    entryCount++;
                }
                if (ok) {
                    for (const [claim, settled] of through) {
                        settledStreams[settledCount] = (/**
                         * @type {string}
                         */
                        (claim.queue.stream));
                        settledPositions[settledCount] = settled;
                        settledCount++;
                    }
                    ledger.commitSettle(entries, settledStreams, settledPositions, this.host.shareRequest(), retiring?.queue.stream, entryCount, settledCount);
                    if (retiring)
                        retiring.record.retired = true;
                    for (const [claim, settled] of through) {
                        claim.record.ordered.settled = settled;
                        claim.cursor = settled;
                    }
                    for (let i = 0; i < entryCount; i++) {
                        const record = (/**
                         * @type {{delivery?: OwedDelivery; retained?: Stored['retained']}}
                         */
                        (rows[i].item.record));
                        record.delivery = entries[i].delivery;
                        if (entries[i].retained)
                            record.retained = entries[i].retained;
                    }
                }
            }
            finally {
                for (let i = 0; i < entryCount; i++) {
                    entries[i].slot = (/**
                     * @type {MemorySlot}
                     */
                    ((/**
                     * @type {unknown}
                     */
                    (undefined))));
                    entries[i].delivery = (/**
                     * @type {OwedDelivery}
                     */
                    ((/**
                     * @type {unknown}
                     */
                    (undefined))));
                    entries[i].retained = undefined;
                }
                settledStreams.length = settledPositions.length = 0;
                this.host.releaseLedger();
            }
            return ok;
        }
        const savedRows = rows === this.scratchRows ? rows.slice() : rows;
        const savedThrough = through === this.scratchThrough ? new Map(through) : through;
        const write = this.host.rows(state => {
            /**
             * @type {Record<string, Stored | null>}
             */
            const edits = {};
            /**
             * @type {Record<string, StreamRecord>}
             */
            const records = {};
            if (retiring) {
                if (!this.authority(state, retiring, true))
                    return false;
                records[(/**
                 * @type {string}
                 */
                (retiring.queue.stream))] = { ...retiring.record, retired: true };
            }
            const unit = state.nextDeliveryUnit(savedRows.at(-1)?.group ?? 0);
            if (unit > maxU64)
                return false;
            let groupUnit = unit;
            let lastGroup = 0;
            let index = 0;
            /**
             * @type {Claim | undefined}
             */
            let checked;
            for (const { claim, item, outcome, group = 0, version: frameVersion = version } of savedRows) {
                if (group !== lastGroup) {
                    groupUnit = unit + BigInt(group);
                    if (groupUnit > maxU64)
                        return false;
                    index = 0;
                    lastGroup = group;
                }
                if (claim !== checked) {
                    if (!this.authority(state, claim, claim === retiring))
                        return false;
                    checked = claim;
                }
                const stored = state.intent(item.key);
                if (!stored || stored.delivery || stored.intent !== item.record.intent ||
                    !sameCaller(stored.caller, state.caller) || !this.host.queues.settleItem(edits, item, outcome, frameVersion))
                    return false;
                edits[item.key] = { ...(edits[item.key] ?? item.record), delivery: { unit: groupUnit, index: index++, version: frameVersion, outcome,
                        stream: (/**
                         * @type {string}
                         */
                        (claim.queue.stream)), epoch: claim.record.ordered.epoch } };
            }
            for (const [claim, settled] of savedThrough)
                records[(/**
                 * @type {string}
                 */
                (claim.queue.stream))] = { ...claim.record, ordered: { ...claim.record.ordered, settled } };
            const commit = () => {
                if (retiring)
                    retiring.record = (/**
                     * @type {Claim['record']}
                     */
                    (records[(/**
                     * @type {string}
                     */
                    (retiring.queue.stream))]));
                for (const [claim, settled] of savedThrough) {
                    claim.record = (/**
                     * @type {Claim['record']}
                     */
                    (records[(/**
                     * @type {string}
                     */
                    (claim.queue.stream))]));
                    claim.cursor = settled;
                }
                for (const { item } of savedRows)
                    item.record = (/**
                     * @type {Stored}
                     */
                    (edits[item.key]));
                return true;
            };
            const committed = this.host.patch(records, edits);
            return committed === true ? commit() : committed.then(ok => ok && commit());
        });
        return write instanceof Promise ? write.then(ok => ok === true) : write === true;
    }
    /**
     * @param {() => boolean} publish
     * @returns {boolean | Promise<boolean>}
     */
    handoff(publish) {
        const count = this.stagedCount;
        this.stagedCount = 0;
        if (count === 0 && !this.mismatch)
            return publish();
        return this.receipt(this.stagedItems, count, publish);
    }
    /**
     * @param {readonly Item[]} items
     * @param {number} count
     * @param {() => boolean} publish
     * @returns {boolean | Promise<boolean>}
     */
    receipt(items, count, publish) {
        const acquired = this.host.acquireLedger();
        if (acquired instanceof Promise) {
            if (items === this.stagedItems)
                this.stagedItems.length = 0;
            return acquired.then(() => false);
        }
        if (acquired) {
            const ledger = acquired;
            const slots = this.scratchReceiptSlots;
            let unlocked = false;
            try {
                for (let i = 0; i < count; i++) {
                    const item = items[i], claim = this.owners.get(item.queue);
                    const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot), debt = slot?.delivery;
                    if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(ledger, claim, true) || !slot || !debt ||
                        slot.intent !== item.record.intent || !sameCaller(slot.caller, ledger.caller) ||
                        debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
                        debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index)
                        return false;
                    slots[i] = slot;
                }
                const mismatch = this.mismatch;
                if (mismatch) {
                    const slot = ledger.slot(mismatch.item.record.queue, mismatch.item.record.order, mismatch.item.memorySlot);
                    if (!this.authority(ledger, mismatch.claim) || slot?.position !== mismatch.position)
                        return false;
                }
                this.host.queues.present(items, count);
                if (!publish())
                    return false;
                if (mismatch) {
                    this.mismatch = undefined;
                    unlocked = true;
                    return this.host.fence().then(() => true).finally(() => this.host.releaseLedger());
                }
                ledger.commitReceipt(slots, count);
                for (let i = 0; i < count; i++) {
                    const item = items[i], owner = this.owners.get(item.queue);
                    if (owner?.dispatched === item)
                        owner.dispatched = undefined;
                    if (item.record.retained)
                        delete ((/**
                         * @type {{delivery?: OwedDelivery}}
                         */
                        (item.record))).delivery;
                    this.host.queues.applyMemorySettlement(item, item.record.retained);
                }
                this.host.pump();
                return true;
            }
            finally {
                slots.length = 0;
                if (items === this.stagedItems)
                    this.stagedItems.length = 0;
                if (!unlocked)
                    this.host.releaseLedger();
            }
        }
        const savedItems = items === this.stagedItems ? items.slice(0, count) : items.slice(0, count);
        if (items === this.stagedItems)
            this.stagedItems.length = 0;
        const write = this.host.rows(state => {
            /**
             * @type {Record<string, Stored | null>}
             */
            const edits = {};
            for (const item of savedItems) {
                const claim = this.owners.get(item.queue), stored = state.intent(item.key), debt = stored?.delivery;
                if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(state, claim, true) || !debt ||
                    stored.intent !== item.record.intent || !sameCaller(stored.caller, state.caller) ||
                    debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
                    debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index)
                    return false;
                if (item.record.retained) {
                    const { delivery, ...retained } = item.record;
                    edits[item.key] = retained;
                }
                else
                    edits[item.key] = null;
            }
            const mismatch = this.mismatch;
            if (mismatch && (!this.authority(state, mismatch.claim) ||
                state.intent(mismatch.item.key)?.position !== mismatch.position))
                return false;
            this.host.queues.present(savedItems);
            if (!publish())
                return false;
            if (mismatch) {
                this.mismatch = undefined;
                return this.host.fence().then(() => true);
            }
            const commit = () => {
                for (const item of savedItems) {
                    const owner = this.owners.get(item.queue);
                    if (owner?.dispatched === item)
                        owner.dispatched = undefined;
                    this.host.queues.applySettlement(item, edits);
                }
                this.host.pump();
                return true;
            };
            const committed = this.host.patch({}, edits);
            return committed === true ? commit() : committed.then(ok => ok && commit());
        });
        return write instanceof Promise ? write.then(ok => ok === true) : write === true;
    }
}
