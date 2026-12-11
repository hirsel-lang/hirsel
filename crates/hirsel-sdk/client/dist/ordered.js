/**
 * @import {BatchFrame} from './image.js'
 */
import { WindowRefused } from './client-api.js';
/**
 * @import {SendWindow} from './credit.js'
 */
import { callHeader, callsMax, startCost, startHeader } from './credit.js';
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
 * @typedef {{ readonly queues: Queues; caller(): Caller | null; now(): bigint; clock(): number; deadline(): number; current(): boolean; gone(slot: number): boolean; transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>; rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>; ledger<T>(fn: (ledger: MemoryLedger) => T | Promise<T>): {value: T | undefined | Promise<T | undefined>} | undefined; shareRequest(): boolean; save(state: Installation): Promise<void>; patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>; send(frame: Frame): void; pump(): void; retry(ms: number, fn: () => void): void; fail(): Promise<void>; fence(): Promise<void>; capacity(stream: string, p: bigint, request: bigint, reply: bigint): void; recovered(items: readonly Item[]): boolean; resubscribe(): Promise<void> }} Host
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
// Runner entry keys join identity and both fingerprints with one recovery byte.
/**
 * @param {Want} want
 * @returns {Uint8Array}
 */
function entryKey(want) {
    const end = want.identity.length, key = new Uint8Array(end + 17);
    key.set(want.identity);
    const view = new DataView(key.buffer);
    view.setBigUint64(end, want.args_fp, true);
    view.setBigUint64(end + 8, want.result_fp, true);
    key[end + 16] = want.recovery.tag === 'None' ? 0 :
        want.recovery.value.tag === 'Recovered' ? 1 : want.recovery.value.tag === 'Unrecovered' ? 2 : 3;
    return key;
}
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
    staged = [];
    /**
     * @type {(Issued) | undefined}
     */
    mismatch;
    /**
     * @param {Host} host
     * @param {boolean} nativeCodec
     */
    constructor(host, nativeCodec) {
        this.host = host;
        this.nativeCodec = nativeCodec;
    }
    /**
     * @returns {number}
     */
    get inFlight() { return this.sends.size; }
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
        this.staged = [];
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
    demand(want, window) {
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
        for (const queue of this.opening) {
            if (this.owners.get(queue)?.handle !== undefined || this.owners.get(queue)?.blocked)
                continue;
            const item = queue.items.first;
            if (!item?.durable || item.record.retained || item.record.delivery || calls >= callsMax)
                continue;
            const size = this.cost(item, window);
            const room = window.available();
            if (item.record.args.length > window.argumentMax || size > window.itemMax)
                continue;
            calls++;
            byte_count += BigInt(size);
            if (room.calls < BigInt(calls) || room.bytes < byte_count)
                head_bytes ||= size;
        }
        /**
         * @type {Item[]}
         */
        const candidates = [];
        for (const claim of this.owners.values()) {
            if (calls >= callsMax)
                break;
            this.eligible(claim, candidates, callsMax - calls);
            for (const item of candidates) {
                const size = this.cost(item, window);
                if (item.record.args.length > window.argumentMax || size > window.itemMax)
                    break;
                calls++;
                byte_count += BigInt(size);
                head_bytes ||= size;
            }
            candidates.length = 0;
        }
        return { calls, byte_count, head_bytes };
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
                // The next Call can take this cursor while the queue is still running.
                // Release it on drain or before the reported position range fills.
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
        /**
         * @type {Queue[]}
         */
        const queues = [];
        /**
         * @type {Item[] | undefined}
         */
        let owed;
        for (const queue of this.host.queues.owned()) {
            if (queue.items.first?.durable)
                queues.push(queue);
            if (queue.items.first?.record.delivery) {
                owed ??= [];
                for (const item of queue.items) {
                    if (!item.record.delivery)
                        break;
                    owed.push(item);
                }
            }
        }
        if (owed)
            return this.pumpOwed(owed, window);
        for (const queue of queues)
            if (this.owners.get(queue)?.retired) {
                this.owners.delete(queue);
                queue.stream = undefined;
            }
        // Place a bounded group of new queues together. Already placed queues can
        // spend their grant while these control exchanges are in flight.
        if (!this.opening.size) {
            for (const queue of queues) {
                if (!this.owners.has(queue))
                    this.opening.add(queue);
                if (this.opening.size === 64)
                    break;
            }
        }
        if (!this.claiming) {
            const next = [...this.opening].find(queue => queues.includes(queue) && !this.owners.has(queue));
            if (next)
                return this.claim(next, window).then(() => this.pumpQueues(queues, window, 0));
            this.opening.clear();
        }
        return this.pumpQueues(queues, window, 0);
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
        if (!await this.receipt(unit, () => this.host.recovered(unit)))
            await this.host.fail();
        else {
            await this.host.resubscribe();
            this.host.pump();
        }
    }
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} startQueue
     * @returns {void | Promise<void>}
     */
    pumpQueues(queues, window, startQueue) {
        /**
         * @type {Array<{claim: Claim; item: Item; price: number}>}
         */
        let batch = [];
        let size = 0;
        let room = window.available();
        /**
         * @type {Item[]}
         */
        const candidates = [];
        for (let qi = startQueue; qi < queues.length; qi++) {
            const queue = queues[qi];
            const claim = this.owners.get(queue);
            if (!claim || this.opening.has(queue))
                continue;
            this.eligible(claim, candidates, Math.min(callsMax + 1, Number(room.calls) + 1));
            for (let ci = 0; ci < candidates.length; ci++) {
                const item = candidates[ci];
                const slot = item.call.binding?.slot;
                if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
                    if (item !== queue.items.first)
                        break;
                    return this.pumpRefuse(queues, window, qi, batch, item, { tag: 'Failed', value: { tag: 'Gone' } });
                }
                const price = this.cost(item, window);
                const length = item.record.args.length;
                if (length > window.argumentMax || price > window.itemMax) {
                    if (item.record.position === undefined) {
                        item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
                            new WindowRefused(price, window.itemMax));
                        return this.pumpRefuse(queues, window, qi, batch, item, 'WindowRefused');
                    }
                    break;
                }
                if (batch.length && (size + price + callHeader > window.frameMax || batch.length === callsMax)) {
                    const issued = this.issue(batch, window);
                    batch = [];
                    size = 0;
                    if (issued === false)
                        return;
                    if (issued instanceof Promise) {
                        const rest = candidates.slice(ci);
                        return issued.then(ok => ok ? this.pumpContinue(queues, window, qi, claim, rest) : undefined);
                    }
                    room = window.available();
                }
                if (batch.length + 1 > room.calls || size + price > room.bytes)
                    break;
                batch.push({ claim, item, price });
                size += price;
            }
            candidates.length = 0;
        }
        const done = () => {
            if (!this.opening.size && !this.claiming && queues.some(queue => !this.owners.has(queue)))
                this.host.pump();
        };
        if (batch.length) {
            const issued = this.issue(batch, window);
            if (issued instanceof Promise)
                return issued.then(done);
        }
        done();
    }
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} qi
     * @param {Array<{claim: Claim; item: Item; price: number}>} batch
     * @param {Item} item
     * @param {string | {tag: 'Failed'; value: {tag: 'Gone'}}} why
     * @returns {Promise<void>}
     */
    async pumpRefuse(queues, window, qi, batch, item, why) {
        await this.host.queues.refuse(item.call, why);
        if (batch.length && !await this.issue(batch, window))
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
         * @type {Array<{claim: Claim; item: Item; price: number}>}
         */
        let batch = [];
        let size = 0;
        let room = window.available();
        for (const item of rest) {
            const slot = item.call.binding?.slot;
            if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
                if (item !== claim.queue.items.first)
                    break;
                await this.host.queues.refuse(item.call, { tag: 'Failed', value: { tag: 'Gone' } });
                break;
            }
            const price = this.cost(item, window);
            const length = item.record.args.length;
            if (length > window.argumentMax || price > window.itemMax) {
                if (item.record.position === undefined) {
                    item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
                        new WindowRefused(price, window.itemMax));
                    await this.host.queues.refuse(item.call, 'WindowRefused');
                }
                break;
            }
            if (batch.length && (size + price + callHeader > window.frameMax || batch.length === callsMax)) {
                if (!await this.issue(batch, window))
                    return;
                batch = [];
                size = 0;
                room = window.available();
            }
            if (batch.length + 1 > room.calls || size + price > room.bytes)
                break;
            batch.push({ claim, item, price });
            size += price;
        }
        if (batch.length && !await this.issue(batch, window))
            return;
        await this.pumpQueues(queues, window, qi + 1);
    }
    /**
     * @param {Array<{claim: Claim; item: Item; price: number}>} batch
     * @param {SendWindow} window
     * @returns {boolean | Promise<boolean>}
     */
    issue(batch, window) {
        const fast = this.host.ledger(ledger => {
            /**
             * @type {MemoryIssueEntry[]}
             */
            const entries = [];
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
            /**
             * @type {Claim | undefined}
             */
            let singleClaim;
            /**
             * @type {bigint | undefined}
             */
            let singleAllocated;
            /**
             * @type {Map<Claim, bigint | undefined> | undefined}
             */
            let allocatedByClaim;
            for (let i = 0; i < batch.length; i++) {
                const { claim, item, price } = batch[i];
                const name = (/**
                 * @type {string}
                 */
                (claim.queue.stream));
                /**
                 * @type {bigint | undefined}
                 */
                let allocated;
                if (claim === singleClaim) {
                    allocated = singleAllocated;
                }
                else if (allocatedByClaim?.has(claim)) {
                    allocated = allocatedByClaim.get(claim);
                }
                else {
                    if (!this.authority(ledger, claim))
                        return;
                    allocated = claim.record.ordered.allocated;
                    if (!singleClaim) {
                        singleClaim = claim;
                        singleAllocated = allocated;
                    }
                    else {
                        if (!allocatedByClaim) {
                            allocatedByClaim = new Map();
                            allocatedByClaim.set(singleClaim, singleAllocated);
                        }
                        allocatedByClaim.set(claim, allocated);
                    }
                }
                const r = item.record, once = unrecovered(r.want);
                const position = once ? positionInFrame : r.position ?? sequence(allocated);
                positionInFrame++;
                if (position > maxU64)
                    return;
                const slot = ledger.slot(r.queue, r.order, item.memorySlot);
                if (!slot || slot.intent !== r.intent)
                    return;
                item.memorySlot = slot;
                const allocate = !once && r.position === undefined;
                if (allocate) {
                    if (allocatedByClaim)
                        allocatedByClaim.set(claim, position);
                    else
                        singleAllocated = position;
                }
                entries.push({ stream: name, slot, position, once, allocate });
                const remaining = r.deadlineMs === undefined ? this.host.deadline() :
                    Math.max(0, Math.min(this.host.deadline(), r.at + r.deadlineMs - this.host.clock()));
                starts.push({ tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
                            handle: (/**
                             * @type {bigint}
                             */
                            (claim.handle)), epoch: claim.record.ordered.epoch, key: this.key(item), position,
                            slot: item.call.binding?.slot ?? 0xffffffff, deadline_ms: remaining, arg: r.args, trace: { tag: 'None' }
                        }] });
                issued.push({ claim, item, position, bytes: BigInt(price) });
            }
            ledger.commitIssue(entries);
            let send = id;
            for (let i = 0; i < issued.length; i++) {
                const entry = issued[i], { item, claim } = entry, { once, allocate, position } = entries[i];
                claim.record.sent = true;
                if (allocate)
                    claim.record.ordered.allocated = position;
                if (!once) {
                    claim.dispatched = item;
                    ((/**
                     * @type {{position?: bigint}}
                     */
                    (item.record))).position = position;
                }
                else
                    ((/**
                     * @type {{sent?: true}}
                     */
                    (item.record))).sent = true;
                item.inFlight = send;
                this.sends.set(send++, entry);
                this.sentBytes += entry.bytes;
            }
            this.host.queues.dispatched(issued.map(row => row.item));
            return starts;
        });
        const save = fast ? fast.value : this.host.rows(state => {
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
            for (const { claim, item, price } of batch) {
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
                this.host.queues.dispatched(issued.map(row => row.item));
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
            for (const frame of window.frames(saved)) {
                if (frame.tag === 'Call') {
                    const used = frame.values[0].reduce((n, start) => n + startHeader(start) + start.values[1].arg.length, callHeader);
                    frame.values[1] = this.cursors(Math.min(64, Math.floor((window.frameMax - used) / 24)), false);
                }
                this.host.send(frame);
            }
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
    // Each wire unit keeps its version and receipt boundary. Only its first
    // durable write is shared with the adjacent, independently validated units.
    /**
     * @param {readonly BatchFrame[]} frames
     * @param {(frame: BatchFrame) => boolean | Promise<boolean>} publish
     * @returns {boolean | undefined | Promise<boolean | undefined>}
     */
    adjacent(frames, publish) {
        const through = (/**
         * @type {Map<Claim, bigint>}
         */
        (new Map())), seen = (/**
         * @type {Set<bigint>}
         */
        (new Set()));
        /**
         * @type {Settlement[]}
         */
        const rows = [];
        /**
         * @type {Settlement[][]}
         */
        const units = [];
        for (const [group, frame] of frames.entries()) {
            /**
             * @type {Settlement[]}
             */
            const unit = [];
            for (const row of frame.values[6]) {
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
            units.push(unit);
        }
        const deliver = (/**
         * @param {number} startIndex
         * @returns {boolean | Promise<boolean>}
         */
        (startIndex) => {
            if (startIndex === 0) {
                for (const id of seen)
                    this.forgetSend(id, (/**
                     * @type {Issued}
                     */
                    (this.sends.get(id))));
            }
            for (let i = startIndex; i < units.length; i++) {
                const unit = units[i];
                for (let j = 0; j < unit.length; j++) {
                    const { item, outcome, version } = unit[j];
                    this.host.queues.publish(item, outcome, (/**
                     * @type {bigint}
                     */
                    (version)));
                }
                this.staged = unit.map(row => row.item);
                const published = publish(frames[i]);
                if (published === false)
                    return false;
                if (published instanceof Promise)
                    return published.then(ok => ok ? deliver(i + 1) : false);
            }
            return true;
        });
        const settled = this.settle(rows, through);
        if (settled === true)
            return deliver(0);
        if (settled === false)
            return false;
        return settled.then(ok => ok ? deliver(0) : false);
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
        this.staged = [];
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
        this.staged = terminal.map(({ item }) => item);
        for (const { item, outcome } of terminal)
            this.host.queues.publish(item, outcome, version);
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
     * @param {Issued} arg1
     * @returns {void}
     */
    forgetSend(id, { item, bytes }) {
        if (item.inFlight === id)
            item.inFlight = undefined;
        this.sends.delete(id);
        this.sentBytes -= bytes;
    }
    /**
     * @param {readonly Settlement[]} rows
     * @param {Map<Claim, bigint>} through
     * @param {bigint} [version]
     * @param {Claim} [retiring]
     * @returns {boolean | Promise<boolean>}
     */
    settle(rows, through, version, retiring) {
        const fast = this.host.ledger(ledger => {
            if (retiring && !this.authority(ledger, retiring, true))
                return false;
            const unit = ledger.nextDeliveryUnit(rows.at(-1)?.group ?? 0);
            if (unit > maxU64)
                return false;
            let groupUnit = unit;
            let lastGroup = 0;
            let index = 0;
            /**
             * @type {Claim | undefined}
             */
            let checked;
            /**
             * @type {MemorySettleEntry[]}
             */
            const entries = [];
            for (let i = 0; i < rows.length; i++) {
                const { claim, item, outcome, group = 0, version: frameVersion = version } = rows[i];
                if (group !== lastGroup) {
                    groupUnit = unit + BigInt(group);
                    if (groupUnit > maxU64)
                        return false;
                    index = 0;
                    lastGroup = group;
                }
                if (claim !== checked) {
                    if (!this.authority(ledger, claim, claim === retiring))
                        return false;
                    checked = claim;
                }
                const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
                if (!slot || slot.delivery || slot.intent !== item.record.intent ||
                    !sameCaller(slot.caller, ledger.caller))
                    return false;
                const retained = this.host.queues.retainedFailure(item, outcome, frameVersion);
                if (retained === undefined)
                    return false;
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
                entries.push(retained === null ? { slot, delivery } : { slot, delivery, retained });
            }
            /**
             * @type {Array<readonly [string, bigint]>}
             */
            const settledPairs = [];
            for (const [claim, settled] of through)
                settledPairs.push([(/**
                     * @type {string}
                     */
                    (claim.queue.stream)), settled]);
            ledger.commitSettle(entries, settledPairs, this.host.shareRequest(), retiring?.queue.stream);
            if (retiring)
                retiring.record.retired = true;
            for (const [claim, settled] of through) {
                claim.record.ordered.settled = settled;
                claim.cursor = settled;
            }
            for (let i = 0; i < rows.length; i++) {
                const record = (/**
                 * @type {{delivery?: OwedDelivery; retained?: Stored['retained']}}
                 */
                (rows[i].item.record));
                record.delivery = entries[i].delivery;
                if (entries[i].retained)
                    record.retained = entries[i].retained;
            }
            return true;
        });
        const write = fast ? fast.value : this.host.rows(state => {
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
            const unit = state.nextDeliveryUnit(rows.at(-1)?.group ?? 0);
            if (unit > maxU64)
                return false;
            let groupUnit = unit;
            let lastGroup = 0;
            let index = 0;
            /**
             * @type {Claim | undefined}
             */
            let checked;
            for (const { claim, item, outcome, group = 0, version: frameVersion = version } of rows) {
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
            for (const [claim, settled] of through)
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
                for (const [claim, settled] of through) {
                    claim.record = (/**
                     * @type {Claim['record']}
                     */
                    (records[(/**
                     * @type {string}
                     */
                    (claim.queue.stream))]));
                    claim.cursor = settled;
                }
                for (const { item } of rows)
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
        const items = this.staged;
        this.staged = [];
        return items.length || this.mismatch ? this.receipt(items, publish) : publish();
    }
    /**
     * @param {readonly Item[]} items
     * @param {() => boolean} publish
     * @returns {boolean | Promise<boolean>}
     */
    receipt(items, publish) {
        const fast = this.host.ledger(ledger => {
            /**
             * @type {MemorySlot[]}
             */
            const slots = [];
            for (let i = 0; i < items.length; i++) {
                const item = items[i], claim = this.owners.get(item.queue);
                const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot), debt = slot?.delivery;
                if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(ledger, claim, true) || !slot || !debt ||
                    slot.intent !== item.record.intent || !sameCaller(slot.caller, ledger.caller) ||
                    debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
                    debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index)
                    return false;
                slots.push(slot);
            }
            const mismatch = this.mismatch;
            if (mismatch) {
                const slot = ledger.slot(mismatch.item.record.queue, mismatch.item.record.order, mismatch.item.memorySlot);
                if (!this.authority(ledger, mismatch.claim) || slot?.position !== mismatch.position)
                    return false;
            }
            this.host.queues.present(items);
            if (!publish())
                return false;
            if (mismatch) {
                this.mismatch = undefined;
                return this.host.fence().then(() => true);
            }
            ledger.commitReceipt(slots);
            for (let i = 0; i < items.length; i++) {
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
        });
        const write = fast ? fast.value : this.host.rows(state => {
            /**
             * @type {Record<string, Stored | null>}
             */
            const edits = {};
            for (const item of items) {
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
            this.host.queues.present(items);
            if (!publish())
                return false;
            if (mismatch) {
                this.mismatch = undefined;
                return this.host.fence().then(() => true);
            }
            const commit = () => {
                for (const item of items) {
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
