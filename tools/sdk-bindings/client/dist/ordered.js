/**
 * @import {BatchFrame} from './image.js'
 */
import { SavedCallUnavailable, WindowRefused } from './client-api.js';
import { empty } from './fifo.js';
/**
 * @import {SendWindow} from './credit.js'
 */
import { callHeader, callsMax, entryKey, OrderedFrameScratch, queueHeader, startCost } from './credit.js';
import { mintStream } from './lanes.js';
/**
 * @import {Caller, InstallationRows, MemoryLedger, MemorySettleEntry, MemorySlot, OwedDelivery, QueueHeader, Stored, StreamRecord} from './persistence.js'
 */
import { emptyStream, maxU64, sameCaller, streamHex } from './persistence.js';
import { intentBytes } from './publication-driver.js';
/**
 * @import {AdjacentRow, Claim, ClaimPhase, Issued, Item, OrderedHost, Queue, ReplySettlement} from './queues.js'
 */
import { idle, OrderedSends } from './queues.js';
/**
 * @import {CallStart, Frame, QueueBinding, QueueLimits, QueueReply, SettledCursor, StoreId, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Option} from './protocol/codec.js'
 */
/**
 * @typedef {Extract<Frame, {tag: 'QueueReady' | 'Revoked'}>} Incoming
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
const makeClaim = (/**
 * @param {Queue} queue
 * @param {StreamRecord & {ordered: QueueHeader}} record
 * @param {ClaimPhase} phase
 * @param {bigint} [reported]
 * @returns {Claim}
 */
(queue, record, phase, reported) => ({
    queue, record, phase, auth: undefined, handle: undefined, cursor: undefined, reported, unconfirmed: undefined,
    issueStamp: 0, issueAllocated: undefined, replyStamp: 0, replyThrough: undefined, dispatched: undefined, onceInFlight: undefined,
}));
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
    mayHaveCursors = false;
    /**
     * @type {Claim[]}
     */
    claimList = [];
    sends = new OrderedSends();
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
    creditStop = false;
    /**
     * @type {(Issued) | undefined}
     */
    mismatch;
    adjacentStamp = 0;
    issueStamp = 0;
    /**
     * @type {Queue[]}
     */
    scratchQueues = [];
    /**
     * @type {Item[]}
     */
    scratchDemand = [];
    /**
     * @type {Queue[]}
     */
    scratchNeedsClaim = [];
    /**
     * @type {Claim[]}
     */
    scratchBatchClaims = [];
    /**
     * @type {Item[]}
     */
    scratchBatchItems = [];
    // Prices contain no references and only the priced prefix is read.
    /**
     * @type {number[]}
     */
    scratchBatchPrices = [];
    frameScratch = new OrderedFrameScratch();
    /**
     * @type {Claim[]}
     */
    scratchThrough = [];
    /**
     * @type {(AdjacentRow & Partial<MemorySettleEntry>)[]}
     */
    scratchRows = [];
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
     * @param {OrderedHost} host
     * @param {boolean} nativeCodec
     */
    constructor(host, nativeCodec) {
        this.host = host;
        this.nativeCodec = nativeCodec;
    }
    /**
     * @param {Queue} queue
     * @param {Claim} claim
     * @returns {void}
     */
    setOwner(queue, claim) {
        const prev = queue.claim;
        if (prev && prev !== claim) {
            prev.auth = undefined;
            const idx = this.claimList.indexOf(prev);
            if (idx >= 0)
                this.claimList[idx] = claim;
            else
                this.claimList.push(claim);
        }
        else if (!prev)
            this.claimList.push(claim);
        queue.claim = claim;
        if (prev?.onceInFlight)
            this.host.queues.updateScan(queue);
    }
    /**
     * @param {Queue} queue
     * @returns {void}
     */
    deleteOwner(queue) {
        const prev = queue.claim;
        if (!prev)
            return;
        prev.auth = undefined;
        queue.claim = undefined;
        if (prev.onceInFlight)
            this.host.queues.updateScan(queue);
        const idx = this.claimList.indexOf(prev);
        if (idx >= 0) {
            const last = (/**
             * @type {Claim}
             */
            (this.claimList.pop()));
            if (idx < this.claimList.length)
                this.claimList[idx] = last;
        }
    }
    /**
     * @param {Claim} claim
     * @param {Item | undefined} item
     * @returns {void}
     */
    setOnce(claim, item) {
        claim.onceInFlight = item;
        if (claim.queue.claim === claim)
            this.host.queues.updateScan(claim.queue);
    }
    /**
     * @returns {void}
     */
    markCursors() { this.mayHaveCursors = true; }
    /**
     * @param {Claim} claim
     * @param {bigint} position
     * @returns {void}
     */
    markSettled(claim, position) { claim.record.ordered.settled = claim.cursor = position; this.mayHaveCursors = true; }
    /**
     * @param {Promise<undefined>} acquired
     * @returns {Promise<boolean>}
     */
    issueFailed(acquired) { return acquired.then(() => this.host.fail().then(() => false)); }
    /**
     * @param {Claim} claim
     * @param {bigint} unit
     * @param {number} index
     * @param {bigint | undefined} version
     * @param {OwedDelivery['outcome']} outcome
     * @returns {OwedDelivery}
     */
    deliveryOf(claim, unit, index, version, outcome) {
        return { unit, index, version, outcome, stream: (/**
             * @type {string}
             */
            (claim.queue.stream)), epoch: claim.record.ordered.epoch };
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
     * @param {bigint} handle
     * @returns {bigint | undefined}
     */
    queueOf(handle) {
        for (const claim of this.claimList)
            if (claim.handle === handle)
                return claim.queue.token;
    }
    /**
     * @param {StoreId} history
     * @param {number} branch
     * @param {QueueLimits} limits
     * @returns {void}
     */
    open(history, branch, limits) { this.history = history; this.branch = branch; this.limits = limits; }
    /**
     * @returns {boolean}
     */
    get savesCalls() { return this.limits?.positions !== 0; }
    // No position can come free for this waiting call on this connection.
    /**
     * @param {Item} item
     * @returns {boolean}
     */
    unsaved(item) { return !item.once && item.record.position === undefined && !this.savesCalls; }
    /**
     * @returns {void}
     */
    close() {
        this.sends.clear();
        for (const claim of this.claimList) {
            claim.auth = undefined;
            claim.queue.claim = undefined;
            if (claim.onceInFlight)
                this.host.queues.updateScan(claim.queue);
        }
        this.mayHaveCursors = false;
        this.claimList.length = 0;
        this.stagedItems.length = this.stagedCount = 0;
        this.mismatch = undefined;
        this.opening.clear();
        this.claiming = undefined;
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
            if ((!this.host.managed && !sameCaller(state.caller, caller)) || !queue.lease)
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
                record = { ...emptyStream(caller), id, minter: state.installation, ordered: { token: queue.token, epoch: 0n, genesis: true, history, branch: this.branch } };
            }
            const header = (/**
             * @type {QueueHeader}
             */
            (record.ordered));
            if (header.epoch === maxU64 || (!header.genesis && !this.host.canResume()))
                return;
            if (!sameStore(header.history, history) || header.branch !== this.branch || record.retired) {
                const claim = makeClaim(queue, { ...record, ordered: header }, 'retired');
                this.setOwner(queue, claim);
                return { claim };
            }
            let next = sequence(header.settled);
            const pending = [];
            for (const item of queue.items) {
                const stored = state.queue[item.key];
                if (!stored || stored.managedScope !== item.record.managedScope || !sameCaller(stored.caller, caller) || stored.queue !== queue.token)
                    return;
                if (stored.delivery) {
                    const owed = stored.delivery;
                    if (owed.stream !== stream || owed.epoch > header.epoch || (stored.position !== undefined && (header.settled === undefined || stored.position > header.settled)))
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
            const ordered = { ...header, epoch: header.epoch + 1n }, installed = { ...record, ordered };
            if (!name) {
                state.directory.push(stream);
                state.streams[stream] = installed;
                await this.host.save(state);
            }
            else if (!await this.host.patch({ [name]: installed }, {}))
                return;
            queue.stream = stream;
            const claim = makeClaim(queue, installed, 'claiming', header.settled);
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
        this.setOwner(queue, prepared.claim);
        this.host.send(prepared.frame);
    }
    /**
     * @param {Item} item
     * @param {SendWindow} window
     * @returns {number}
     */
    cost(item, window) { return startCost(item.record.args.length, queueHeader(item.record.want), window.frameMax); }
    /**
     * @param {Item} item
     * @returns {Uint8Array}
     */
    key(item) {
        const binding = item.call.binding;
        return this.nativeCodec && binding ? binding.entryKey : entryKey(item.record.want);
    }
    /**
     * @param {Stored} record
     * @param {number} defaultDeadline
     * @param {number} now
     * @returns {number}
     */
    clampDeadline(record, defaultDeadline, now) {
        return Math.max(0, Math.min(defaultDeadline, record.at + (/**
         * @type {number}
         */
        (record.deadlineMs)) - now));
    }
    /**
     * @param {boolean} once
     * @param {bigint} handle
     * @param {bigint} epoch
     * @param {Uint8Array} key
     * @param {bigint} position
     * @param {number} slot
     * @param {number} deadline
     * @param {Uint8Array} arg
     * @returns {CallStart}
     */
    callStart(once, handle, epoch, key, position, slot, deadline, arg) {
        return { tag: once ? 'OnceStart' : 'NumberedStart', values: [arg.length, { handle, epoch, key, position, slot, deadline_ms: deadline, arg, trace: { tag: 'None' } }] };
    }
    /**
     * @param {Item} item
     * @param {SendWindow} window
     * @returns {number}
     */
    argumentLimit(item, window) {
        const slot = item.call.binding?.slot;
        return this.host.managed && slot !== undefined ? Math.min(window.argumentMax, this.host.argumentLimit(slot)) : window.argumentMax;
    }
    /**
     * @param {Pick<Stored, 'intent' | 'managedScope' | 'caller'> | undefined} row
     * @param {Stored} record
     * @param {Caller | null} caller
     * @returns {boolean}
     */
    validIssueRow(row, record, caller) {
        return row !== undefined && row.intent === record.intent && row.managedScope === record.managedScope && (row.caller === caller || sameCaller(row.caller, caller));
    }
    /**
     * @param {Pick<Stored, 'intent' | 'managedScope' | 'caller' | 'delivery'> | undefined} row
     * @param {Stored} record
     * @param {Caller | null} caller
     * @returns {boolean}
     */
    validSettleRow(row, record, caller) {
        return row !== undefined && !row.delivery && this.validIssueRow(row, record, caller);
    }
    /**
     * @param {Claim} claim
     * @param {Pick<Stored, 'intent' | 'managedScope' | 'caller' | 'delivery'> | undefined} row
     * @param {Stored} record
     * @param {Caller | null} caller
     * @returns {boolean}
     */
    validReceiptRow(claim, row, record, caller) {
        const debt = row?.delivery;
        return debt !== undefined && this.validIssueRow(row, record, caller) &&
            debt.stream === claim.queue.stream && debt.epoch <= claim.record.ordered.epoch && debt.unit === record.delivery?.unit && debt.index === record.delivery.index;
    }
    /**
     * @param {Claim | undefined} claim
     * @returns {claim is Claim}
     */
    canReceipt(claim) { return claim !== undefined && (claim.phase === 'owned' || claim.phase === 'retired'); }
    /**
     * @param {Claim} claim
     * @param {Item[]} out
     * @param {number} limit
     * @returns {void}
     */
    eligible(claim, out, limit, dispatch = false) {
        const { items } = claim.queue, first = items.first;
        if (first === undefined || claim.phase !== 'owned' || !this.limits || first.record.delivery)
            return;
        let item = items.next(claim.dispatched);
        if (item === undefined)
            return;
        /**
         * @type {number | undefined}
         */
        let available;
        for (; item && out.length < limit; item = items.next(item)) {
            if (!item.durable) {
                // A receipt can queue a pump ahead of the next submission write.
                // Resume at that commit even if the numbered head is still in flight.
                if (dispatch && !item.once)
                    item.issueWhenStored = true;
                break;
            }
            if (item.record.delivery || item.record.retained)
                break;
            if (item.once) {
                if (item === first && item.inFlight === undefined && !item.record.sent)
                    out.push(item);
                break;
            }
            if (claim.unconfirmed !== undefined && (item.record.position ?? maxU64) >= claim.unconfirmed)
                break;
            if (item.inFlight !== undefined)
                continue;
            if (this.unsaved(item)) {
                if (item === first)
                    out.push(item);
                break;
            }
            if (item.record.position === undefined) {
                if (available === undefined) {
                    const h = claim.record.ordered;
                    available = Math.min(64, this.limits.positions) - Number((h.allocated ?? -1n) - (h.settled ?? -1n));
                }
                if (available-- <= 0)
                    break;
            }
            out.push(item);
        }
    }
    /**
     * @param {Claim} claim
     * @param {WindowWant} want
     * @param {SendWindow} window
     * @returns {void}
     */
    demandClaim(claim, want, window) {
        if (claim.onceInFlight || claim.queue.items.first === undefined || idle(claim) ||
            (claim.dispatched !== undefined && claim.queue.items.next(claim.dispatched) === undefined))
            return;
        const candidates = this.scratchDemand;
        empty(candidates);
        this.eligible(claim, candidates, callsMax - want.calls);
        for (let i = 0; i < candidates.length; i++) {
            const item = candidates[i], size = this.cost(item, window);
            if (item.record.args.length > this.argumentLimit(item, window) || size > window.itemMax)
                break;
            want.calls++;
            want.byte_count += BigInt(size);
            want.head_bytes ||= size;
        }
        empty(candidates);
    }
    /**
     * @param {WindowWant} want
     * @param {SendWindow} [window]
     * @returns {WindowWant}
     */
    demandInto(want, window) {
        if (!window)
            return want;
        const sendCount = this.inFlight, list = this.claimList;
        if (want.calls + sendCount <= callsMax) {
            want.calls += sendCount;
            want.byte_count += this.sends.bytes;
        }
        else
            for (const { bytes } of this.sends.values()) {
                if (want.calls === callsMax)
                    break;
                want.calls++;
                want.byte_count += bytes;
            }
        // The queue whose turn is next supplies the head.
        const busy = list.length === 0 || this.host.queues.allBusy, turn = busy ? undefined : this.host.queues.turnQueue?.claim;
        if (turn && want.calls < callsMax)
            this.demandClaim(turn, want, window);
        if (this.opening.size) {
            for (const queue of this.opening) {
                const claim = queue.claim;
                if (claim && claim.phase !== 'claiming')
                    continue;
                const item = queue.items.first;
                if (!item?.durable || item.record.retained || item.record.delivery || want.calls >= callsMax)
                    continue;
                const size = this.cost(item, window);
                if (item.record.args.length > this.argumentLimit(item, window) || size > window.itemMax)
                    continue;
                want.calls++;
                want.byte_count += BigInt(size);
                if (window.availableCalls < BigInt(want.calls) || window.availableBytes < want.byte_count)
                    want.head_bytes ||= size;
            }
        }
        if (!busy)
            for (let i = 0; i < list.length && want.calls < callsMax; i++)
                if (list[i] !== turn)
                    this.demandClaim(list[i], want, window);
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
    fillCursors(limit, defer) { return this.collectCursors(this.frameScratch.cursors, limit, defer); }
    /**
     * @param {number} limit
     * @param {boolean} defer
     * @returns {SettledCursor[]}
     */
    cursors(limit, defer) {
        // A frame handed to a codec owns its rows. Only the native writer reuses scratch.
        /**
         * @type {SettledCursor[]}
         */
        const out = [];
        this.collectCursors(out, limit, defer);
        return out;
    }
    /**
     * @param {SettledCursor[]} out
     * @param {number} limit
     * @param {boolean} defer
     * @returns {number}
     */
    collectCursors(out, limit, defer) {
        const list = this.claimList, len = list.length;
        if (!this.mayHaveCursors || len === 0 || limit <= 0)
            return 0;
        const maxPos = BigInt(Math.min(64, (/**
         * @type {QueueLimits}
         */
        (this.limits)).positions));
        let count = 0, pending = false;
        for (let i = 0; i < len && count < limit; i++) {
            const claim = list[i];
            if (claim.cursor === undefined)
                continue;
            if (claim.handle === undefined) {
                pending = true;
                continue;
            }
            if (defer && claim.dispatched?.inFlight !== undefined &&
                (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n) < maxPos) {
                pending = true;
                continue;
            }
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
        this.mayHaveCursors = pending || count === limit;
        return count;
    }
    /**
     * @param {SendWindow} window
     * @returns {void | Promise<void>}
     */
    pump(window) {
        const owned = this.host.queues.owned();
        if (this.host.managed)
            for (const claim of this.claimList) {
                const first = claim.queue.items.first;
                if (claim.phase === 'owned' && claim.unconfirmed !== undefined && !first?.record.delivery && first?.record.position === claim.unconfirmed) {
                    claim.phase = 'retired';
                    claim.auth = undefined;
                    claim.unconfirmed = undefined;
                    return this.retire(claim);
                }
            }
        if (owned.length > 1 && !this.opening.size && !this.claiming && this.host.queues.allBusy)
            return;
        if (owned.length === 1 && this.opening.size === 0 && !this.claiming) {
            const queue = owned[0], first = queue.items.first;
            if (first === undefined || !first.durable) {
                if (!first?.record.delivery)
                    return;
            }
            else if (!first.record.delivery && queue.claim?.phase === 'owned' && this.limits) {
                const claim = queue.claim;
                /**
                 * @type {Item | undefined}
                 */
                let target;
                if (queue.items.size === 1) {
                    if (first.inFlight !== undefined || first.record.retained)
                        return;
                    target = first;
                }
                else if (claim.dispatched !== undefined && claim.unconfirmed === undefined) {
                    const next = queue.items.next(claim.dispatched);
                    if (next === undefined)
                        return;
                    if (next.durable && !next.record.delivery && !next.record.retained && next.inFlight === undefined && !next.once && queue.items.next(next) === undefined)
                        target = next;
                }
                if (target) {
                    const once = target.once, slot = target.call.binding?.slot, price = this.cost(target, window);
                    if ((once ? !target.record.sent : claim.dispatched !== target) &&
                        !(target.record.position === undefined && slot !== undefined && this.host.gone(slot)) &&
                        !this.unsaved(target) && target.record.args.length <= this.argumentLimit(target, window) && price <= window.itemMax) {
                        const h = claim.record.ordered;
                        if (!once && target.record.position === undefined && Number((h.allocated ?? -1n) - (h.settled ?? -1n)) >= Math.min(64, this.limits.positions))
                            return;
                        if (window.availableCallsNum < 1 || window.availableBytesNum < price)
                            return;
                        const issued = this.issueSingle(claim, target, price, window, once);
                        return issued !== true && issued !== false && issued instanceof Promise ? issued.then(() => { }) : undefined;
                    }
                }
            }
        }
        const queues = this.scratchQueues, needsClaim = this.scratchNeedsClaim;
        empty(queues);
        this.creditStop = false;
        const owed = this.host.queues.collectDispatch(queues, needsClaim);
        // Recover outstanding receipts before changing ownership. Retire every
        // stale owner, even beyond the current opening window.
        if (owed) {
            empty(queues);
            empty(needsClaim);
            return this.pumpOwed(owed, window);
        }
        if (needsClaim.length) {
            const startOpening = !this.opening.size;
            for (const queue of needsClaim) {
                if (queue.claim?.phase === 'retired') {
                    this.deleteOwner(queue);
                    queue.stream = undefined;
                }
                if (startOpening && this.opening.size < 64)
                    this.opening.add(queue);
            }
            empty(needsClaim);
        }
        if (!this.claiming && this.opening.size) {
            /**
             * @type {Queue | undefined}
             */
            let next;
            for (const queue of this.opening)
                if (queues.includes(queue) && !queue.claim) {
                    next = queue;
                    break;
                }
            if (next)
                return this.claimAndPump(next, window, queues);
            this.opening.clear();
        }
        return this.pumpQueues(queues, window, 0);
    }
    /**
     * @param {Queue} next
     * @param {SendWindow} window
     * @param {Queue[]} queues
     * @returns {Promise<void>}
     */
    claimAndPump(next, window, queues) {
        const savedQueues = queues.slice();
        empty(queues);
        return this.claim(next, window).then(() => this.pumpQueues(savedQueues, window, 0));
    }
    /**
     * @param {Item[]} owed
     * @param {SendWindow} window
     * @returns {Promise<void>}
     */
    async pumpOwed(owed, window) {
        for (const { queue } of owed) {
            const owner = queue.claim;
            if (owner?.phase === 'retired' || owner?.phase === 'owned')
                continue;
            if (!owner && !this.claiming)
                await this.claim(queue, window);
            return;
        }
        owed.sort((a, b) => { const x = (/**
         * @type {OwedDelivery}
         */
        (a.record.delivery)), y = (/**
         * @type {OwedDelivery}
         */
        (b.record.delivery)); return x.unit === y.unit ? x.index - y.index : x.unit < y.unit ? -1 : 1; });
        const first = (/**
         * @type {OwedDelivery}
         */
        (owed[0].record.delivery)).unit, unit = owed.filter(item => (/**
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
        if (!this.opening.size && !this.claiming)
            for (let i = 0; i < queues.length; i++)
                if (!queues[i].claim) {
                    this.host.pump();
                    break;
                }
    }
    /**
     * @returns {void}
     */
    clearDispatch() {
        empty(this.scratchQueues);
        empty(this.scratchBatchClaims);
        empty(this.scratchBatchItems);
    }
    rejectDispatch = (/**
     * @param {unknown} error
     * @returns {never}
     */
    (error) => { this.clearDispatch(); throw error; });
    /**
     * @param {Queue[]} queues
     * @param {SendWindow} window
     * @param {number} startQueue
     * @param {Claim} [restClaim]
     * @param {readonly Item[]} [rest]
     * @returns {void | Promise<void>}
     */
    pumpQueues(queues, window, startQueue, restClaim, rest, restServed = false) {
        const claims = this.scratchBatchClaims, items = this.scratchBatchItems, prices = this.scratchBatchPrices;
        const hasOpening = this.opening.size !== 0;
        // The session waits for this pump before dispatching again. Keep the batch
        // through the issue write, then release it before any continuation refills it.
        let deferred = false, count = 0, size = 0, availCalls = window.availableCallsNum, availBytes = window.availableBytesNum;
        try {
            // Credit ends the scan only at a queue that has not sent, which takes the next turn.
            dispatch: for (let qi = startQueue; qi < queues.length; qi++) {
                const queue = queues[qi];
                /**
                 * @type {Claim | undefined}
                 */
                let claim;
                let served = false;
                if (rest && qi === startQueue) {
                    claim = restClaim;
                    served = restServed;
                    for (let i = 0; i < rest.length; i++)
                        items.push(rest[i]);
                }
                else {
                    claim = queue.claim;
                    if (!claim || (hasOpening && this.opening.has(queue)))
                        continue;
                    // Append candidates after the priced prefix. After a synchronous split,
                    // compact the next frame into the consumed prefix as we price it.
                    this.eligible(claim, items, count + Math.min(callsMax + 1, availCalls + 1), true);
                }
                if (!claim)
                    continue;
                for (let ci = count; ci < items.length; ci++) {
                    const item = items[ci], slot = item.call.binding?.slot;
                    if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
                        if (item !== queue.items.first)
                            break;
                        return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi, claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, { tag: 'Failed', value: { tag: 'Gone' } });
                    }
                    if (this.unsaved(item)) {
                        const why = new SavedCallUnavailable();
                        item.call.reject(why);
                        return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi, claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, why.code);
                    }
                    const price = this.cost(item, window), length = item.record.args.length;
                    const maximum = this.argumentLimit(item, window);
                    if (length > maximum || price > window.itemMax) {
                        // A smaller grant cannot retire an allocated position. Keep its exact bytes for recovery.
                        if (item.record.position === undefined || this.host.managed) {
                            item.call.reject(length > maximum ? new WindowRefused(length, maximum, 'argument limit') : new WindowRefused(price, window.itemMax));
                        }
                        if (item.record.position === undefined) {
                            return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi, claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, 'WindowRefused');
                        }
                        break;
                    }
                    if (count && (size + price + callHeader > window.frameMax || count === callsMax)) {
                        const issued = this.issueBatch(claims, items, prices, count, size, window);
                        count = size = 0;
                        if (issued === false)
                            return;
                        if (issued !== true && issued instanceof Promise) {
                            const savedQueues = queues === this.scratchQueues ? queues.slice() : queues, tail = items.slice(ci), sent = served;
                            deferred = true;
                            return issued.then(ok => {
                                this.clearDispatch();
                                if (ok)
                                    return this.pumpQueues(savedQueues, window, qi, claim, tail, sent);
                            }, this.rejectDispatch);
                        }
                        availCalls = window.availableCallsNum;
                        availBytes = window.availableBytesNum;
                    }
                    if (count + 1 > availCalls || size + price > availBytes) {
                        if (!served || !this.creditStop) {
                            this.creditStop = true;
                            this.host.queues.giveTurn(queue);
                        }
                        if (!served) {
                            while (items.length > count)
                                items.pop();
                            break dispatch;
                        }
                        break;
                    }
                    if (ci !== count)
                        items[count] = item;
                    claims[count] = claim;
                    prices[count] = price;
                    count++;
                    size += price;
                    served = true;
                }
                while (items.length > count)
                    items.pop();
            }
            if (count) {
                const issued = count === 1 ? this.issueSingle(claims[0], items[0], prices[0], window)
                    : this.issueBatch(claims, items, prices, count, size, window);
                count = 0;
                if (issued !== true && issued !== false && issued instanceof Promise) {
                    deferred = true;
                    return issued.then(() => {
                        try {
                            this.finishPumpQueues(queues);
                        }
                        finally {
                            this.clearDispatch();
                        }
                    }, this.rejectDispatch);
                }
            }
            this.finishPumpQueues(queues);
        }
        finally {
            if (!deferred)
                this.clearDispatch();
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
     * @param {MemoryLedger} ledger
     * @param {Claim} claim
     * @param {Item} item
     * @param {MemorySlot} slot
     * @param {bigint} sendId
     * @param {bigint} position
     * @param {number} price
     * @param {boolean} once
     * @param {number} [charge]
     * @returns {void}
     */
    applyMemoryIssue(ledger, claim, item, slot, sendId, position, price, once, charge) {
        const r = item.record, allocate = !once && r.position === undefined;
        ledger.commitIssueOne((/**
         * @type {string}
         */
        (claim.queue.stream)), slot, position, once, allocate);
        claim.record.sent = true;
        if (allocate)
            claim.record.ordered.allocated = position;
        if (!once) {
            claim.dispatched = item;
            ((/**
             * @type {{position?: bigint}}
             */
            (r))).position = position;
        }
        else {
            this.setOnce(claim, item);
            ((/**
             * @type {{sent?: true}}
             */
            (r))).sent = true;
        }
        this.sends.add(this.sends.take(sendId, claim, item, position, price, once), charge);
    }
    /**
     * @param {Claim} claim
     * @param {Item} item
     * @param {number} price
     * @param {SendWindow} window
     * @param {boolean} [once]
     * @returns {boolean | Promise<boolean>}
     */
    issueSingle(claim, item, price, window, once = item.once) {
        const sendOne = this.host.sendOrderedOne;
        if (!sendOne)
            return this.issueBatch([claim], [item], [price], 1, price, window);
        const acquired = this.host.acquireLedger();
        if (acquired === undefined)
            return this.issueBatch([claim], [item], [price], 1, price, window);
        if (acquired instanceof Promise)
            return this.issueFailed(acquired);
        const ledger = acquired, r = item.record, key = this.key(item), physical = callHeader + 52 + key.length + r.args.length;
        if (physical > window.frameMax) {
            this.host.releaseLedger();
            return this.issueBatch([claim], [item], [price], 1, price, window);
        }
        const id = window.nextSend, position = once ? id : r.position ?? sequence(claim.record.ordered.allocated);
        let ok = false;
        try {
            const slot = this.authorityMemory(ledger, claim) && position <= maxU64 ? ledger.slot(r.queue, r.order, item.memorySlot) : undefined;
            if (this.validIssueRow(slot, r, ledger.caller)) {
                item.memorySlot = slot;
                this.applyMemoryIssue(ledger, claim, item, (/**
                 * @type {MemorySlot}
                 */
                (slot)), id, position, price, once);
                this.host.queues.dispatchedOne(item);
                ok = true;
            }
        }
        finally {
            this.host.releaseLedger();
        }
        if (!this.host.current())
            return false;
        if (!ok)
            return this.host.fail().then(() => false);
        const defaultDeadline = this.host.deadline();
        const deadline = r.deadlineMs === undefined ? defaultDeadline : this.clampDeadline(r, defaultDeadline, this.host.clock());
        window.spendOrdered(1, price);
        const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
        sendOne((/**
         * @type {bigint}
         */
        (claim.handle)), claim.record.ordered.epoch, key, position, item.call.binding?.slot ?? 0xffffffff, deadline, r.args, once, this.frameScratch.cursors, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
        return true;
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
        if (acquired !== undefined && acquired instanceof Promise)
            return this.issueFailed(acquired);
        if (!acquired)
            return this.issueStored(claims, items, prices, count, window);
        const ledger = acquired, fs = this.frameScratch, entries = fs.entries, stamp = ++this.issueStamp;
        let ok = true;
        let physical = callHeader;
        let sendId = window.nextSend;
        /**
         * @type {number | undefined}
         */
        let nowClock;
        const defaultDeadline = this.host.deadline();
        try {
            for (let i = 0; i < count; i++) {
                const claim = claims[i], item = items[i];
                if (claim.issueStamp !== stamp) {
                    if (!this.authorityMemory(ledger, claim)) {
                        ok = false;
                        break;
                    }
                    claim.issueStamp = stamp;
                    claim.issueAllocated = claim.record.ordered.allocated;
                }
                const r = item.record, once = item.once;
                if (i)
                    sendId++;
                const position = once ? sendId : r.position ?? sequence(claim.issueAllocated);
                const slot = position <= maxU64 ? ledger.slot(r.queue, r.order, item.memorySlot) : undefined;
                if (!this.validIssueRow(slot, r, ledger.caller)) {
                    ok = false;
                    break;
                }
                item.memorySlot = slot;
                if (!once && r.position === undefined)
                    claim.issueAllocated = position;
                const key = this.key(item), handle = (/**
                 * @type {bigint}
                 */
                (claim.handle)), epoch = claim.record.ordered.epoch;
                const binding = item.call.binding?.slot ?? 0xffffffff, arg = r.args;
                const deadline = r.deadlineMs === undefined ? defaultDeadline : this.clampDeadline(r, defaultDeadline, nowClock ??= this.host.clock());
                if (i < entries.length) {
                    const e = entries[i];
                    e.sendId = sendId;
                    e.position = position;
                    e.once = once;
                    e.key = key;
                    e.handle = handle;
                    e.epoch = epoch;
                    e.binding = binding;
                    e.arg = arg;
                    e.deadline = deadline;
                }
                else
                    entries.push({ sendId, position, once, handle, epoch, key, binding, deadline, arg });
                physical += 52 + key.length + r.args.length;
            }
            if (ok) {
                // A reducer tap or a deadline clock can reenter. Run those only after the entire batch commits.
                const direct = nowClock === undefined && this.host.queues.directDispatch;
                for (let i = 0; i < count; i++) {
                    const e = entries[i];
                    this.applyMemoryIssue(ledger, claims[i], items[i], (/**
                     * @type {MemorySlot}
                     */
                    (items[i].memorySlot)), e.sendId, e.position, prices[i], e.once, i === 0 ? totalCost : 0);
                    if (direct)
                        this.host.queues.dispatchedOne(items[i]);
                }
                if (!direct)
                    this.host.queues.dispatched(items, count);
            }
        }
        finally {
            this.host.releaseLedger();
        }
        if (!this.host.current()) {
            fs.clearRefs(count);
            return false;
        }
        if (!ok) {
            fs.clearRefs(count);
            return this.host.fail().then(() => false);
        }
        if (this.host.sendOrdered && physical <= window.frameMax) {
            window.spendOrdered(count, totalCost);
            const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
            fs.size = physical;
            this.host.sendOrdered(fs, count, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
            fs.clearRefs(count);
            return true;
        }
        /**
         * @type {CallStart[]}
         */
        const starts = new Array(count);
        for (let i = 0; i < count; i++) {
            const { once, arg, handle, epoch, key, position, binding, deadline } = entries[i];
            starts[i] = this.callStart(once, handle, epoch, key, position, binding, deadline, arg);
        }
        fs.clearRefs(count);
        for (const frame of window.frames(starts, room => this.cursors(room, false)))
            this.host.send(frame);
        return true;
    }
    /**
     * @param {readonly Claim[]} claims
     * @param {readonly Item[]} items
     * @param {readonly number[]} prices
     * @param {number} count
     * @param {SendWindow} window
     * @returns {boolean | Promise<boolean>}
     */
    issueStored(claims, items, prices, count, window) {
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
            const caller = this.host.caller(), defaultDeadline = this.host.deadline();
            let positionInFrame = window.nextSend, direct = this.host.queues.directDispatch;
            for (let i = 0; i < count; i++) {
                const claim = claims[i], item = items[i], price = prices[i], name = (/**
                 * @type {string}
                 */
                (claim.queue.stream));
                if (!records[name]) {
                    if (!this.authority(state, claim))
                        return;
                    records[name] = { ...claim.record, sent: true, ordered: { ...claim.record.ordered } };
                }
                const ordered = records[name].ordered, r = item.record, once = item.once;
                const position = once ? positionInFrame : r.position ?? sequence(ordered.allocated);
                if (position > maxU64 || !this.validIssueRow(state.intent(item.key), r, caller))
                    return;
                if (!once && r.position === undefined)
                    ordered.allocated = position;
                edits[item.key] = once ? { ...r, sent: true } : { ...r, position };
                // Deadline clocks and reducer taps may reenter. They must see the
                // entire committed send set before any phase notification.
                if (r.deadlineMs !== undefined)
                    direct = false;
                const remaining = r.deadlineMs === undefined ? defaultDeadline : this.clampDeadline(r, defaultDeadline, this.host.clock());
                starts.push(this.callStart(once, (/**
                 * @type {bigint}
                 */
                (claim.handle)), ordered.epoch, this.key(item), position, item.call.binding?.slot ?? 0xffffffff, remaining, r.args));
                issued.push({ id: positionInFrame++, claim, item, position, bytes: BigInt(price), bytesNum: price, once, seenStamp: 0 });
            }
            const commit = () => {
                for (const entry of issued) {
                    const { item, claim } = entry;
                    claim.record = records[(/**
                     * @type {string}
                     */
                    (claim.queue.stream))];
                    if (entry.once)
                        this.setOnce(claim, item);
                    else
                        claim.dispatched = item;
                    item.record = edits[item.key];
                    this.sends.add(entry);
                    if (direct)
                        this.host.queues.dispatchedOne(item);
                }
                if (!direct)
                    this.host.queues.dispatched(items, count);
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
     * @param {Readonly<StreamRecord> | undefined} current
     * @param {Claim} claim
     * @param {boolean} localRetirement
     * @param {boolean} callerMatches
     * @param {boolean} streamCallerMatches
     * @returns {boolean}
     */
    checkAuthority(current, claim, localRetirement, callerMatches, streamCallerMatches) {
        if (!this.host.current() || !this.history || !current?.ordered || !claim.queue.lease ||
            claim.queue.claim !== claim || claim.phase === 'blocked' || (!localRetirement && claim.phase === 'retired'))
            return false;
        const historyMatches = sameStore(this.history, current.ordered.history) && current.ordered.branch === this.branch;
        return (localRetirement && claim.phase === 'retired' || historyMatches && !current.retired) &&
            callerMatches && streamCallerMatches &&
            current.ordered.token === claim.queue.token && current.ordered.epoch === claim.record.ordered.epoch;
    }
    /**
     * @param {MemoryLedger} ledger
     * @param {Claim} claim
     * @returns {boolean}
     */
    authorityMemory(ledger, claim, localRetirement = false) {
        const auth = claim.auth;
        if (auth !== undefined && claim.phase === 'owned' && claim.queue.claim === claim && claim.queue.lease && this.host.current() &&
            auth.ledger === ledger && auth.epoch === ledger.epoch &&
            auth.caller === this.host.caller() && auth.history === this.history && auth.branch === this.branch)
            return true;
        const current = ledger.stream((/**
         * @type {string}
         */
        (claim.queue.stream))), caller = this.host.caller();
        const ok = this.checkAuthority(current, claim, localRetirement, ledger.matchesCaller(caller), current !== undefined && (current.caller === ledger.caller || sameCaller(current.caller, ledger.caller)));
        if (ok && claim.phase === 'owned' && !(/**
         * @type {Readonly<StreamRecord>}
         */
        (current)).retired) {
            claim.auth = { ledger, epoch: ledger.epoch, caller, history: (/**
                 * @type {StoreId}
                 */
                (this.history)), branch: this.branch };
        }
        return ok;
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
        (claim.queue.stream))), caller = this.host.caller();
        return this.checkAuthority(current, claim, localRetirement, this.host.managed || sameCaller(state.caller, caller), current !== undefined && sameCaller(current.caller, caller));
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
            const { claim } = issued;
            this.forgetSend(issued);
            if (claim.queue.claim === claim)
                this.deleteOwner(claim.queue);
            this.host.pump();
            return;
        }
        const claim = this.claiming, [stream, epoch, status] = frame.values;
        if (!claim || claim.phase !== 'claiming' || streamHex(stream) !== claim.queue.stream || epoch !== claim.record.ordered.epoch) {
            await this.host.fail();
            return;
        }
        this.claiming = undefined;
        if (status.tag === 'QueueFull' || status.tag === 'TooEarly') {
            claim.phase = 'blocked';
            claim.auth = undefined;
            this.host.retry(status.tag === 'TooEarly' ? Math.max(1, Number(status.value - this.host.now())) : 25, () => {
                if (claim.queue.claim === claim)
                    this.deleteOwner(claim.queue);
                this.host.pump();
            });
        }
        else if (status.tag === 'HistoryMissing') {
            claim.phase = 'retired';
            claim.auth = undefined;
            await this.retire(claim, claim.record.ordered.genesis);
        }
        else if (status.tag === 'QueueCapacity') {
            const [position, request, reply] = status.values;
            if (position <= (claim.record.ordered.settled ?? -1n) || position > (claim.record.ordered.allocated ?? -1n)) {
                await this.host.fail();
                return;
            }
            claim.phase = 'blocked';
            claim.auth = undefined;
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
                claim.phase = 'owned';
                return true;
            });
            if (!installed) {
                await this.host.fail();
                return;
            }
            // Repeating a position past the durable prefix could execute a new operation.
            if (this.host.managed && numberOf(q) < (h.allocated ?? -1n))
                claim.unconfirmed = numberOf(q) + 1n;
            if (q.tag === 'None')
                this.host.undecided(claim.queue.token);
            const head = claim.queue.items.first;
            if (head?.record.sent && !head.record.delivery && head.inFlight === undefined) {
                if (!await this.settle([{ claim, item: head, outcome: { tag: 'LocallyUnknown' } }], new Map())) {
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
         * @type {ReplySettlement[]}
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
     * @param {readonly ReplySettlement[]} rows
     * @param {number} count
     * @returns {boolean | Promise<boolean>}
     */
    deliverAdjacent(frames, publish, rows, count, start = 0, at = 0) {
        for (let group = start; group < frames.length; group++) {
            const first = at;
            for (; at < count && rows[at].group === group; at++) {
                const { item, outcome, version } = rows[at];
                this.host.queues.publish(item, outcome, (/**
                 * @type {bigint}
                 */
                (version)));
                this.stagedItems[at - first] = item;
            }
            this.stagedCount = at - first;
            const published = publish(frames[group]);
            if (published === false)
                return false;
            if (published instanceof Promise)
                return published.then(ok => ok && this.deliverAdjacent(frames, publish, rows, count, group + 1, at));
        }
        return true;
    }
    /**
     * @param {readonly AdjacentRow[]} rows
     * @param {number} count
     * @returns {void}
     */
    retireRows(rows, count) {
        if (!this.sends.retireRun(count, this.releaseSend)) {
            for (let i = 0; i < count; i++)
                this.forgetSend(rows[i].send);
        }
    }
    /**
     * @param {boolean | Promise<boolean>} settled
     * @param {readonly BatchFrame[]} frames
     * @param {(frame: BatchFrame) => boolean | Promise<boolean>} publish
     * @param {readonly AdjacentRow[]} rows
     * @param {number} count
     * @returns {boolean | Promise<boolean>}
     */
    deliverSettled(settled, frames, publish, rows, count) {
        if (settled instanceof Promise)
            return settled.then(ok => this.deliverSettled(ok, frames, publish, rows, count));
        if (!settled)
            return false;
        this.retireRows(rows, count);
        return this.deliverAdjacent(frames, publish, rows, count);
    }
    /**
     * @param {Issued} send
     * @param {QueueReply} row
     * @returns {OwedDelivery['outcome'] | undefined}
     */
    validAdjacentReply(send, row) {
        const { claim, position, once } = send;
        if (row.result.tag !== (once ? 'OnceDecided' : 'Decided'))
            return undefined;
        const outcome = row.result.value;
        if (claim.phase !== 'owned' || claim.queue.claim !== claim ||
            row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== position ||
            (outcome.tag !== 'Returned' && outcome.tag !== 'Failed'))
            return undefined;
        return outcome;
    }
    // Each wire unit keeps its version and receipt boundary. Only its first
    // durable write is shared with the adjacent, independently validated units.
    /**
     * @param {readonly BatchFrame[]} frames
     * @param {(frame: BatchFrame) => boolean | Promise<boolean>} publish
     * @param {(frame: BatchFrame, item: Item, outcome: OwedDelivery['outcome']) => void} [directOne]
     * @param {(frames: readonly BatchFrame[], rows: readonly ReplySettlement[], count: number) => void} [directBatch]
     * @returns {boolean | undefined | Promise<boolean | undefined>}
     */
    adjacent(frames, publish, directOne, directBatch) {
        const unitCount = frames.length;
        if (unitCount === 1 && frames[0].values[6].length === 1) {
            const frame = frames[0], row = frame.values[6][0], send = this.sends.get(row.send_id);
            if (!send)
                return undefined;
            const { claim, item, position, once } = send, outcome = this.validAdjacentReply(send, row);
            if (!outcome || (!once && position !== sequence(claim.record.ordered.settled)))
                return undefined;
            try {
                if (outcome.tag === 'Returned')
                    item.call.validate?.(outcome.value);
            }
            catch {
                return undefined;
            }
            const acquired = this.host.acquireLedger();
            if (acquired !== undefined) {
                if (acquired instanceof Promise)
                    return acquired.then(() => false);
                const ledger = acquired, version = frame.values[0];
                let ok = false, direct = false;
                try {
                    const slot = this.authorityMemory(ledger, claim) ? ledger.slot(item.record.queue, item.record.order, item.memorySlot) : undefined;
                    const retained = this.validSettleRow(slot, item.record, ledger.caller) ? this.host.queues.retainedFailure(item, outcome, version) : undefined;
                    if (retained !== undefined) {
                        if (directOne && !this.mismatch && retained === null) {
                            ledger.commitDirectSettleOne((/**
                             * @type {MemorySlot}
                             */
                            (slot)), (/**
                             * @type {string}
                             */
                            (claim.queue.stream)), once ? undefined : position);
                            if (!once)
                                this.markSettled(claim, position);
                            ok = direct = true;
                        }
                        else {
                            const unit = ledger.nextDeliveryUnit(0);
                            if (unit <= maxU64) {
                                item.memorySlot = slot;
                                const delivery = this.deliveryOf(claim, unit, 0, version, outcome);
                                ledger.commitSettleOne((/**
                                 * @type {MemorySlot}
                                 */
                                (slot)), delivery, retained ?? undefined, (/**
                                 * @type {string}
                                 */
                                (claim.queue.stream)), once ? undefined : position, this.host.shareRequest());
                                if (!once)
                                    this.markSettled(claim, position);
                                this.applyRecordDelivery(item, delivery, retained ?? undefined);
                                ok = true;
                            }
                        }
                    }
                }
                finally {
                    this.host.releaseLedger();
                }
                if (!ok)
                    return false;
                this.forgetSend(send);
                if (direct) {
                    this.markDirectDone(claim, item);
                    (/**
                     * @type {(frame: BatchFrame, item: Item, outcome: OwedDelivery["outcome"]) => void}
                     */
                    (directOne))(frame, item, outcome);
                    return true;
                }
                this.host.queues.publish(item, outcome, version);
                this.stagedItems[0] = item;
                this.stagedCount = 1;
                return publish(frame);
            }
            const rows = [{ claim, item, outcome, version: frame.values[0], group: 0, send }];
            const through = (/**
             * @type {Map<Claim, bigint>}
             */
            (new Map()));
            if (!once)
                through.set(claim, position);
            return this.deliverSettled(this.settleStored(rows, through, undefined, undefined), frames, publish, rows, 1);
        }
        const through = this.scratchThrough, rows = this.scratchRows, stamp = ++this.adjacentStamp;
        let rowCount = 0, deferred = false;
        try {
            for (let group = 0; group < unitCount; group++) {
                const frame = frames[group], frameRows = frame.values[6];
                for (let r = 0; r < frameRows.length; r++) {
                    const row = frameRows[r], send = this.sends.get(row.send_id, rowCount);
                    if (!send || send.seenStamp === stamp)
                        return undefined;
                    const { claim, item, position, once } = send, outcome = this.validAdjacentReply(send, row);
                    if (!outcome)
                        return undefined;
                    if (!once) {
                        const first = claim.replyStamp !== stamp;
                        if (position !== sequence(first ? claim.record.ordered.settled : claim.replyThrough))
                            return undefined;
                        if (first) {
                            through.push(claim);
                            claim.replyStamp = stamp;
                        }
                        claim.replyThrough = position;
                    }
                    try {
                        if (outcome.tag === 'Returned')
                            item.call.validate?.(outcome.value);
                    }
                    catch {
                        return undefined;
                    }
                    send.seenStamp = stamp;
                    const slot = rows[rowCount];
                    if (slot) {
                        slot.claim = claim;
                        slot.item = item;
                        slot.outcome = outcome;
                        slot.version = frame.values[0];
                        slot.group = group;
                        slot.send = send;
                    }
                    else
                        rows.push({ claim, item, outcome, version: frame.values[0], group, send, slot: undefined, delivery: undefined, retained: undefined });
                    rowCount++;
                }
            }
            if (directBatch && !this.mismatch) {
                const direct = this.settleDirect(rows, through, rowCount);
                if (direct === true) {
                    this.retireRows(rows, rowCount);
                    for (let i = 0; i < rowCount; i++)
                        this.markDirectDone(rows[i].claim, rows[i].item);
                    directBatch(frames, rows, rowCount);
                    return true;
                }
                if (direct !== undefined)
                    return direct;
            }
            const settled = this.settle(rows, through, undefined, undefined, rowCount);
            const delivered = this.deliverSettled(settled, frames, publish, rows, rowCount);
            if (delivered instanceof Promise) {
                // Session work stays serialized through the last receipt, including reentrant submissions.
                deferred = true;
                return delivered.finally(() => this.clearRows(rowCount));
            }
            return delivered;
        }
        finally {
            empty(through);
            if (!deferred)
                this.clearRows(rowCount);
        }
    }
    /**
     * @param {Claim} claim
     * @param {Item} item
     * @returns {void}
     */
    markDirectDone(claim, item) {
        if (claim.dispatched === item)
            claim.dispatched = undefined;
        this.host.queues.forgetMemoryDirect(item);
    }
    /**
     * @param {Item} item
     * @param {OwedDelivery} delivery
     * @param {Stored['retained'] | undefined} retained
     * @returns {void}
     */
    applyRecordDelivery(item, delivery, retained) {
        const record = (/**
         * @type {{delivery?: OwedDelivery; retained?: Stored['retained']}}
         */
        (item.record));
        record.delivery = delivery;
        if (retained)
            record.retained = retained;
    }
    /**
     * @param {readonly Item[]} items
     * @param {number} count
     * @param {Record<string, Stored | null>} [edits]
     * @returns {true}
     */
    finishReceipt(items, count, edits) {
        for (let i = 0; i < count; i++) {
            const item = items[i], owner = item.queue.claim;
            if (owner?.dispatched === item)
                owner.dispatched = undefined;
            if (edits)
                this.host.queues.applySettlement(item, edits);
            else
                this.host.queues.applyMemorySettlement(item);
        }
        this.host.pump();
        return true;
    }
    /**
     * @param {number} count
     * @returns {void}
     */
    clearRows(count) {
        for (let i = 0; i < count; i++) {
            /**
             * @type {Partial<AdjacentRow & MemorySettleEntry>}
             */
            const row = this.scratchRows[i];
            row.slot = row.delivery = row.retained = row.claim = row.item = row.outcome = row.version = row.send = undefined;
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
         * @type {ReplySettlement[]}
         */
        const terminal = [];
        empty(this.stagedItems);
        this.stagedCount = 0;
        try {
            for (const row of rows) {
                const send = this.sends.get(row.send_id);
                if (!send || retired.has(row.send_id))
                    return false;
                retired.add(row.send_id);
                const { item, claim } = send, result = row.result;
                if (row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== send.position)
                    return false;
                if (claim.phase !== 'owned' || claim.queue.claim !== claim)
                    continue;
                const once = item.once;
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
        for (const id of retired)
            this.forgetSend((/**
             * @type {Issued}
             */
            (this.sends.get(id))));
        for (const claim of ambiguous)
            this.deleteOwner(claim.queue);
        if (!terminal.length)
            this.host.pump();
        return true;
    }
    /**
     * @param {Issued} issued
     * @returns {void}
     */
    forgetSend(issued) { this.sends.delete(issued); this.releaseSend(issued); }
    releaseSend = (/**
     * @param {Issued} issued
     * @returns {void}
     */
    (issued) => {
        if (issued.claim.onceInFlight === issued.item)
            this.setOnce(issued.claim, undefined);
        if (issued.item.inFlight === issued.id)
            issued.item.inFlight = undefined;
        if (issued !== this.mismatch)
            this.sends.recycle(issued);
    });
    /**
     * @param {readonly (ReplySettlement & Partial<MemorySettleEntry>)[]} rows
     * @param {readonly Claim[]} through
     * @param {number} count
     * @returns {boolean | undefined | Promise<boolean>}
     */
    settleDirect(rows, through, count) {
        const acquired = this.host.acquireLedger();
        if (acquired === undefined)
            return undefined;
        if (acquired instanceof Promise)
            return acquired.then(() => false);
        const ledger = acquired, slots = this.scratchReceiptSlots, settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
        try {
            /**
             * @type {Claim | undefined}
             */
            let checked;
            for (let i = 0; i < count; i++) {
                const { claim, item, outcome, version } = rows[i];
                if (claim !== checked) {
                    if (!this.authorityMemory(ledger, claim))
                        return false;
                    checked = claim;
                }
                const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
                if (!this.validSettleRow(slot, item.record, ledger.caller))
                    return false;
                const retained = this.host.queues.retainedFailure(item, outcome, version);
                if (retained === undefined)
                    return false;
                if (retained !== null)
                    return undefined;
                slots[i] = (/**
                 * @type {MemorySlot}
                 */
                (slot));
            }
            const settledCount = through.length;
            for (let i = 0; i < settledCount; i++) {
                settledStreams[i] = (/**
                 * @type {string}
                 */
                (through[i].queue.stream));
                settledPositions[i] = (/**
                 * @type {bigint}
                 */
                (through[i].replyThrough));
            }
            ledger.commitDirectSettle(slots, count, settledStreams, settledPositions, settledCount);
            for (let i = 0; i < settledCount; i++)
                this.markSettled(through[i], settledPositions[i]);
            return true;
        }
        finally {
            empty(slots);
            empty(settledStreams);
            empty(settledPositions);
            this.host.releaseLedger();
        }
    }
    /**
     * @param {readonly (ReplySettlement & Partial<MemorySettleEntry>)[]} rows
     * @param {Map<Claim, bigint> | readonly Claim[]} through
     * @param {bigint} [version]
     * @param {Claim} [retiring]
     * @returns {boolean | Promise<boolean>}
     */
    settle(rows, through, version, retiring, count = rows.length) {
        const acquired = this.host.acquireLedger();
        if (acquired !== undefined && acquired instanceof Promise)
            return acquired.then(() => false);
        if (!acquired)
            return this.settleStored(rows, through instanceof Map ? through : new Map(through.map(claim => [claim, (/**
                 * @type {bigint}
                 */
                (claim.replyThrough))])), version, retiring, count);
        const ledger = acquired, settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
        try {
            if (retiring && !this.authorityMemory(ledger, retiring, true))
                return false;
            const unit = ledger.nextDeliveryUnit(count ? rows[count - 1].group ?? 0 : 0);
            if (unit > maxU64)
                return false;
            let groupUnit = unit;
            let lastGroup = 0;
            let index = 0;
            /**
             * @type {Claim | undefined}
             */
            let checked;
            for (let i = 0; i < count; i++) {
                const entry = rows[i], { claim, item, outcome, group = 0, version: frameVersion = version } = entry;
                if (group !== lastGroup) {
                    groupUnit = group === lastGroup + 1 ? groupUnit + 1n : unit + BigInt(group);
                    if (groupUnit > maxU64)
                        return false;
                    index = 0;
                    lastGroup = group;
                }
                if (claim !== checked) {
                    if (!this.authorityMemory(ledger, claim, claim === retiring))
                        return false;
                    checked = claim;
                }
                const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
                if (!this.validSettleRow(slot, item.record, ledger.caller))
                    return false;
                const retained = this.host.queues.retainedFailure(item, outcome, frameVersion);
                if (retained === undefined)
                    return false;
                item.memorySlot = slot;
                entry.slot = (/**
                 * @type {MemorySlot}
                 */
                (slot));
                entry.retained = retained ?? undefined;
                entry.delivery = this.deliveryOf(claim, groupUnit, index++, frameVersion, outcome);
            }
            const claims = through instanceof Map ? Array.from(through.keys()) : through, settledCount = claims.length;
            for (let i = 0; i < settledCount; i++) {
                const claim = claims[i];
                settledStreams[i] = (/**
                 * @type {string}
                 */
                (claim.queue.stream));
                settledPositions[i] = through instanceof Map ? (/**
                 * @type {bigint}
                 */
                (through.get(claim))) : (/**
                 * @type {bigint}
                 */
                (claim.replyThrough));
            }
            // Only the validated prefix has both a slot and a delivery.
            const entries = (/**
             * @type {readonly (ReplySettlement & MemorySettleEntry)[]}
             */
            (rows));
            ledger.commitSettle(entries, settledStreams, settledPositions, this.host.shareRequest(), retiring?.queue.stream, count, settledCount);
            if (retiring)
                retiring.record.retired = true;
            for (let i = 0; i < settledCount; i++)
                this.markSettled(claims[i], settledPositions[i]);
            for (let i = 0; i < count; i++)
                this.applyRecordDelivery(entries[i].item, entries[i].delivery, entries[i].retained);
            return true;
        }
        finally {
            empty(settledStreams);
            empty(settledPositions);
            this.host.releaseLedger();
        }
    }
    /**
     * @param {readonly ReplySettlement[]} rows
     * @param {Map<Claim, bigint>} through
     * @param {bigint | undefined} version
     * @param {Claim | undefined} retiring
     * @returns {boolean | Promise<boolean>}
     */
    settleStored(rows, through, version, retiring, count = rows.length) {
        const write = this.host.rows(state => {
            /**
             * @type {Record<string, Stored | null>}
             */
            const edits = {};
            /**
             * @type {Record<string, StreamRecord>}
             */
            const records = {};
            const caller = this.host.caller();
            if (retiring) {
                if (!this.authority(state, retiring, true))
                    return false;
                records[(/**
                 * @type {string}
                 */
                (retiring.queue.stream))] = { ...retiring.record, retired: true };
            }
            const unit = state.nextDeliveryUnit(rows[count - 1]?.group ?? 0);
            if (unit > maxU64)
                return false;
            let groupUnit = unit;
            let lastGroup = 0;
            let index = 0;
            /**
             * @type {Claim | undefined}
             */
            let checked;
            for (let i = 0; i < count; i++) {
                const { claim, item, outcome, group = 0, version: frameVersion = version } = rows[i];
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
                if (!this.validSettleRow(state.intent(item.key), item.record, caller) || !this.host.queues.settleItem(edits, item, outcome, frameVersion))
                    return false;
                edits[item.key] = { ...(edits[item.key] ?? item.record), delivery: this.deliveryOf(claim, groupUnit, index++, frameVersion, outcome) };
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
                    this.markSettled(claim, settled);
                }
                for (let i = 0; i < count; i++)
                    rows[i].item.record = (/**
                     * @type {Stored}
                     */
                    (edits[rows[i].item.key]));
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
     * @param {Item[]} items
     * @param {number} count
     * @param {() => boolean} publish
     * @returns {boolean | Promise<boolean>}
     */
    receipt(items, count, publish) {
        const acquired = this.host.acquireLedger();
        if (acquired !== undefined && acquired instanceof Promise) {
            if (items === this.stagedItems)
                empty(this.stagedItems);
            return acquired.then(() => false);
        }
        if (acquired) {
            const ledger = acquired, slots = this.scratchReceiptSlots;
            let unlocked = false;
            let retained = false;
            /**
             * @type {Claim | undefined}
             */
            let checkedClaim;
            try {
                for (let i = 0; i < count; i++) {
                    const item = items[i], claim = item.queue.claim, slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
                    if (!this.canReceipt(claim) || (claim !== checkedClaim && !this.authorityMemory(ledger, claim, true)) ||
                        !this.validReceiptRow(claim, slot, item.record, ledger.caller))
                        return false;
                    checkedClaim = claim;
                    slots[i] = (/**
                     * @type {MemorySlot}
                     */
                    (slot));
                    if (item.record.retained)
                        retained = true;
                }
                const mismatch = this.mismatch;
                if (mismatch) {
                    const slot = ledger.slot(mismatch.item.record.queue, mismatch.item.record.order, mismatch.item.memorySlot);
                    if (!this.authorityMemory(ledger, mismatch.claim) || slot?.position !== mismatch.position)
                        return false;
                }
                if (retained)
                    this.host.queues.present(items, count);
                if (!publish())
                    return false;
                if (mismatch) {
                    this.mismatch = undefined;
                    unlocked = true;
                    return this.host.fence().then(() => true).finally(() => this.host.releaseLedger());
                }
                ledger.commitReceipt(slots, count);
                return this.finishReceipt(items, count);
            }
            finally {
                empty(slots);
                if (items === this.stagedItems)
                    empty(this.stagedItems);
                if (!unlocked)
                    this.host.releaseLedger();
            }
        }
        // Transfer this unit before publication can reenter. Recovered units
        // already own their list, and later staging must never clear a pending receipt.
        if (items === this.stagedItems) {
            this.stagedItems = [];
            if (items.length > count)
                items.length = count;
        }
        return this.receiptStored(items, publish);
    }
    /**
     * @param {readonly Item[]} savedItems
     * @param {() => boolean} publish
     * @returns {boolean | Promise<boolean>}
     */
    receiptStored(savedItems, publish) {
        const write = this.host.rows(state => {
            /**
             * @type {Record<string, Stored | null>}
             */
            const edits = {};
            const caller = this.host.caller();
            let hasRetained = false;
            for (const item of savedItems) {
                const claim = item.queue.claim;
                if (!this.canReceipt(claim) || !this.authority(state, claim, true) ||
                    !this.validReceiptRow(claim, state.intent(item.key), item.record, caller))
                    return false;
                if (item.record.retained) {
                    const { delivery, ...retained } = item.record;
                    edits[item.key] = retained;
                    hasRetained = true;
                }
                else
                    edits[item.key] = null;
            }
            const mismatch = this.mismatch;
            if (mismatch && (!this.authority(state, mismatch.claim) || state.intent(mismatch.item.key)?.position !== mismatch.position))
                return false;
            if (hasRetained)
                this.host.queues.present(savedItems);
            if (!publish())
                return false;
            if (mismatch) {
                this.mismatch = undefined;
                return this.host.fence().then(() => true);
            }
            const committed = this.host.patch({}, edits);
            return committed === true ? this.finishReceipt(savedItems, savedItems.length, edits)
                : committed.then(ok => ok && this.finishReceipt(savedItems, savedItems.length, edits));
        });
        return write instanceof Promise ? write.then(ok => ok === true) : write === true;
    }
}
