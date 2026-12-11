import { copyWant } from './bindings.js';
/**
 * @import {Caller, ImageIndex, Installation, InstallationRows, InstallationScope, Lease, MemoryIssueEntry, MemoryLedger, MemorySettleEntry, MemorySlot, QueueEdits, RetainedOutcome, Storage, Stored, StreamEdits, StreamRecord} from './persistence.js'
 */
import { admitImage, intact, matchesRecords, matchesScope, maxU64, memoryLedger, patchMemory, queueKey, readInstallationRows, RECOVERY_VERSION, runMemoryInstallation, sameCaller, tryMemoryLock, unlockMemoryLock } from './persistence.js';
const released = Promise.resolve();
/**
 * @typedef {{ queue?: Array<() => void> }} LockCell
 */
/**
 * @param {Map<string, LockCell>} locks
 * @param {string} name
 * @param {LockCell} cell
 * @returns {void}
 */
function unlock(locks, name, cell) {
    const next = cell.queue?.shift();
    if (next)
        next();
    else
        locks.delete(name);
}
/**
 * @implements {Lease}
 */
class MemoryLease {
    locks;
    name;
    cell;
    /**
     * @type {(() => void) | undefined}
     */
    end;
    /**
     * @type {(Promise<void>) | undefined}
     */
    loss;
    released = false;
    /**
     * @param {Map<string, LockCell>} locks
     * @param {string} name
     * @param {LockCell} cell
     */
    constructor(locks, name, cell) {
        this.locks = locks;
        this.name = name;
        this.cell = cell;
    }
    /**
     * @returns {Promise<void>}
     */
    get lost() {
        return this.loss ??= this.released ? released : new Promise(resolve => { this.end = resolve; });
    }
    /**
     * @returns {Promise<void>}
     */
    release() {
        if (this.released)
            return released;
        this.released = true;
        this.end?.();
        unlock(this.locks, this.name, this.cell);
        return released;
    }
}
/**
 * @param {Caller | null} caller
 * @returns {Caller | null}
 */
function copyCaller(caller) {
    return caller && { issuer: caller.issuer, subject: new Uint8Array(caller.subject) };
}
/**
 * @template {RetainedOutcome} T
 * @param {T} outcome
 * @returns {T}
 */
function copyOutcome(outcome) {
    if (outcome.tag === 'Returned')
        return { ...outcome, value: new Uint8Array(outcome.value) };
    return structuredClone(outcome);
}
/**
 * @param {Stored | null} row
 * @param {boolean} shareRequest
 * @returns {Stored | null}
 */
function copyStored(row, shareRequest) {
    if (!row)
        return null;
    const { delivery, retained } = row;
    const owed = delivery && { ...delivery, outcome: copyOutcome(delivery.outcome) };
    return { ...row, want: shareRequest ? row.want : copyWant(row.want),
        args: shareRequest ? row.args : new Uint8Array(row.args),
        caller: copyCaller(row.caller),
        ...(owed && { delivery: owed }), ...(retained && { retained: { ...retained,
                outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome) } }) };
}
/**
 * @param {StreamRecord} record
 * @param {boolean} deep
 * @returns {StreamRecord}
 */
function copyStreamRecord(record, deep) {
    const { id, ordered, pending } = record;
    /**
     * @type {StreamRecord}
     */
    const copy = {
        ...(id && { id: { t: id.t, n: id.n } }),
        ...(ordered && { ordered: {
                token: ordered.token, epoch: ordered.epoch, genesis: ordered.genesis,
                history: { hi: ordered.history.hi, lo: ordered.history.lo }, branch: ordered.branch,
                ...(ordered.settled !== undefined && { settled: ordered.settled }),
                ...(ordered.allocated !== undefined && { allocated: ordered.allocated }),
            } }),
        caller: deep ? copyCaller(record.caller) : record.caller,
        next: record.next,
        retired: record.retired,
        minter: record.minter,
        sent: record.sent,
    };
    if (pending) {
        copy.pending = deep ? {
            ...pending,
            want: copyWant(pending.want),
            args: new Uint8Array(pending.args),
            ...(pending.http && { http: { ...pending.http } }),
        } : { ...pending };
    }
    return copy;
}
/**
 * @param {OwnedSlot} slot
 * @returns {Stored}
 */
function slotToStored(slot) {
    const { delivery, retained } = slot;
    const owed = delivery && { ...delivery, outcome: copyOutcome(delivery.outcome) };
    /**
     * @type {Stored}
     */
    const row = {
        queue: slot.queue, key: slot.key, order: slot.order, intent: slot.intent,
        caller: copyCaller(slot.caller), want: copyWant(slot.want), args: new Uint8Array(slot.args),
        at: slot.at,
        ...(slot.deadlineMs !== undefined && { deadlineMs: slot.deadlineMs }),
        ...(slot.position !== undefined && { position: slot.position }),
        ...(slot.sent !== undefined && { sent: slot.sent }),
        ...(owed && { delivery: owed }),
        ...(retained && { retained: { ...retained,
                outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome) } }),
    };
    return row;
}
/**
 * @param {string} key
 * @returns {[bigint, bigint] | undefined}
 */
function parseQueueKey(key) {
    if (key.length !== 49 || key.charCodeAt(32) !== 45)
        return;
    for (let i = 0; i < 49; i++) {
        if (i === 32)
            continue;
        const c = key.charCodeAt(i);
        if (!((c >= 48 && c <= 57) || (c >= 97 && c <= 102)))
            return;
    }
    return [BigInt('0x' + key.slice(0, 32)), BigInt('0x' + key.slice(33))];
}
/**
 * @typedef {MemorySlot & { readonly ledger: QueueLedger; index: number }} OwnedSlot
 */
class QueueLedger {
    /**
     * @type {(OwnedSlot | undefined)[]}
     */
    slots = [];
    /**
     * @type {number[]}
     */
    free = [];
    count = 0;
    /**
     * @type {(Map<bigint, OwnedSlot>) | undefined}
     */
    byOrder;
    /**
     * @param {OwnedSlot} slot
     * @returns {void}
     */
    insert(slot) {
        const index = this.free.length > 0 ? (/**
         * @type {number}
         */
        (this.free.pop())) : this.slots.length;
        slot.index = index;
        slot.live = true;
        this.slots[index] = slot;
        this.count++;
        this.byOrder?.set(slot.order, slot);
    }
    /**
     * @param {OwnedSlot} slot
     * @returns {void}
     */
    remove(slot) {
        if (!slot.live)
            return;
        slot.live = false;
        this.slots[slot.index] = undefined;
        this.free.push(slot.index);
        this.count--;
        this.byOrder?.delete(slot.order);
        if (this.count === 0) {
            this.byOrder = undefined;
            if (this.slots.length > 64) {
                this.slots.length = 0;
                this.free.length = 0;
            }
        }
    }
    /**
     * @param {bigint} order
     * @returns {OwnedSlot | undefined}
     */
    find(order) {
        if (this.byOrder)
            return this.byOrder.get(order);
        if (this.count > 16) {
            const index = (/**
             * @type {Map<bigint, OwnedSlot>}
             */
            (new Map()));
            for (let i = 0; i < this.slots.length; i++) {
                const row = this.slots[i];
                if (row)
                    index.set(row.order, row);
            }
            this.byOrder = index;
            return index.get(order);
        }
        for (let i = 0; i < this.slots.length; i++) {
            const row = this.slots[i];
            if (row && row.order === order)
                return row;
        }
    }
    /**
     * @returns {void}
     */
    invalidateAll() {
        for (let i = 0; i < this.slots.length; i++) {
            const row = this.slots[i];
            if (row)
                row.live = false;
        }
        this.slots.length = 0;
        this.free.length = 0;
        this.count = 0;
        this.byOrder = undefined;
    }
}
/**
 * @implements {Storage}
 */
export class MemoryStorage {
    version = RECOVERY_VERSION;
    /**
     * @type {Installation | null}
     */
    installation = null;
    locks = (/**
     * @type {Map<string, LockCell>}
     */
    (new Map()));
    images = (/**
     * @type {Map<string, Uint8Array<ArrayBufferLike>>}
     */
    (new Map()));
    /**
     * @type {ImageIndex}
     */
    index = { seq: 0, entries: {} };
    ledgers = (/**
     * @type {Map<bigint, QueueLedger>}
     */
    (new Map()));
    /**
     * @type {(Map<string, Stored>) | undefined}
     */
    extraQueue;
    ledgerEpoch = 0;
    /**
     * @type {(boolean) | undefined}
     */
    isIntact;
    /**
     * @type {(InstallationRows) | undefined}
     */
    rows;
    deliveryCount = 0;
    deliveryNext = 0n;
    /**
     * @type {LockCell}
     */
    fastCell = {};
    /**
     * @type {MemoryLedger}
     */
    ledgerApi;
    constructor() {
        const storage = this;
        this.ledgerApi = {
            /**
             * @returns {Caller | null}
             */
            get caller() { return (/**
             * @type {Installation}
             */
            (storage.installation)).caller; },
            stream: name => (/**
             * @type {Installation}
             */
            (this.installation)).streams[name],
            nextDeliveryUnit: lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
                ? this.deliveryNext : this.scanNextDeliveryUnit(),
            slot: (queue, order, cached) => {
                if (cached && cached.live && cached.epoch === this.ledgerEpoch)
                    return cached;
                return this.findSlot(queue, order);
            },
            admit: (records, slots, shareRequest, count = records.length) => this.admitSlots(records, slots, shareRequest, count),
            commitIssue: (entries, count = entries.length) => this.applyIssue(entries, count),
            commitSettle: (entries, settledStreams, settledPositions, shareRequest, retiring, entryCount = entries.length, settledCount = settledStreams.length) => this.applySettle(entries, settledStreams, settledPositions, shareRequest, retiring, entryCount, settledCount),
            commitReceipt: (slots, count = slots.length) => this.applyReceipt(slots, count),
        };
    }
    /**
     * @returns {boolean}
     */
    unoverridden() {
        return this.lock === memoryLock && this.read === memoryRead && this.write === memoryWrite && this.patch === memoryPatch;
    }
    /**
     * @returns {boolean}
     */
    [tryMemoryLock]() {
        if (this.lock !== memoryLock || this.locks.has('install'))
            return false;
        this.locks.set('install', this.fastCell);
        return true;
    }
    /**
     * @returns {void}
     */
    [unlockMemoryLock]() {
        unlock(this.locks, 'install', this.fastCell);
    }
    /**
     * @template T
     * @param {() => T | Promise<T>} work
     * @returns {{value: T | Promise<T>} | undefined}
     */
    [runMemoryInstallation](work) {
        if (this.lock !== memoryLock || this.locks.has('install'))
            return;
        this.locks.set('install', this.fastCell);
        let pending = false;
        try {
            const value = work();
            if (value instanceof Promise) {
                pending = true;
                return { value: value.finally(() => unlock(this.locks, 'install', this.fastCell)) };
            }
            return { value };
        }
        finally {
            if (!pending)
                unlock(this.locks, 'install', this.fastCell);
        }
    }
    /**
     * @param {string} name
     * @param {boolean} wait
     * @returns {Promise<Lease | null>}
     */
    async lock(name, wait) {
        const cell = this.locks.get(name);
        if (!cell) {
            /**
             * @type {LockCell}
             */
            const owned = {};
            this.locks.set(name, owned);
            return new MemoryLease(this.locks, name, owned);
        }
        if (!wait)
            return null;
        return new Promise(resolve => (cell.queue ??= []).push(() => resolve(new MemoryLease(this.locks, name, cell))));
    }
    /**
     * @returns {Promise<Installation | null>}
     */
    async read() {
        const state = this.installation;
        if (!state)
            return null;
        /**
         * @type {Record<string, StreamRecord>}
         */
        const streams = {};
        for (const name in state.streams)
            if (Object.hasOwn(state.streams, name)) {
                streams[name] = copyStreamRecord(state.streams[name], true);
            }
        /**
         * @type {Record<string, Stored>}
         */
        const queue = {};
        for (const ledger of this.ledgers.values()) {
            for (let i = 0; i < ledger.slots.length; i++) {
                const slot = ledger.slots[i];
                if (slot)
                    queue[queueKey(slot.queue, slot.order)] = slotToStored(slot);
            }
        }
        if (this.extraQueue) {
            for (const [key, row] of this.extraQueue)
                queue[key] = (/**
                 * @type {Stored}
                 */
                (copyStored(row, false)));
        }
        return {
            version: state.version,
            installation: state.installation,
            generation: state.generation,
            caller: copyCaller(state.caller),
            directory: [...state.directory],
            streams,
            queue,
        };
    }
    /**
     * @param {Installation} state
     * @returns {Promise<void>}
     */
    async write(state) {
        const snapshot = structuredClone(state);
        this.clearLedgers();
        const rawQueue = snapshot.queue;
        snapshot.queue = {};
        this.installation = snapshot;
        this.isIntact = undefined;
        this.rows = undefined;
        this.deliveryCount = 0;
        this.deliveryNext = 0n;
        if (rawQueue && typeof rawQueue === 'object' && !Array.isArray(rawQueue)) {
            for (const key in rawQueue)
                if (Object.hasOwn(rawQueue, key)) {
                    const row = rawQueue[key];
                    const parsed = parseQueueKey(key);
                    if (parsed && row && row.queue === parsed[0] && row.order === parsed[1]) {
                        this.putSlot(row, true);
                    }
                    else {
                        (this.extraQueue ??= new Map()).set(key, row);
                        if (row?.delivery)
                            this.noteDelivery(row.delivery.unit);
                    }
                }
        }
    }
    /**
     * @param {InstallationScope} scope
     * @returns {InstallationRows | undefined}
     */
    [readInstallationRows](scope) {
        const state = this.installation;
        if (!this.unoverridden() || !state || !matchesScope(state, scope))
            return;
        if (this.isIntact === undefined)
            this.isIntact = intact(state);
        if (!this.isIntact)
            return;
        return this.rows ??= {
            caller: state.caller,
            stream: name => state.streams[name],
            intent: key => this.findByKey(key),
            nextDeliveryUnit: lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
                ? this.deliveryNext : this.scanNextDeliveryUnit(),
        };
    }
    /**
     * @param {InstallationScope} scope
     * @returns {MemoryLedger | undefined}
     */
    [memoryLedger](scope) {
        const state = this.installation;
        if (!this.unoverridden() || !state || !matchesScope(state, scope))
            return;
        if (this.isIntact === undefined)
            this.isIntact = intact(state);
        if (!this.isIntact)
            return;
        return this.ledgerApi;
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @returns {Promise<boolean>}
     */
    async patch(scope, streams, queue) {
        this.rows = undefined;
        return this.commitPatch(scope, streams, queue, false);
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @param {boolean} shareRequest
     * @returns {boolean | undefined}
     */
    [patchMemory](scope, streams, queue, shareRequest) {
        if (this.unoverridden())
            return this.commitPatch(scope, streams, queue, shareRequest);
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @param {boolean} shareRequest
     * @returns {boolean}
     */
    commitPatch(scope, streams, queue, shareRequest) {
        const state = this.installation;
        if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams))
            return false;
        // Prepare the owned queue values before changing the committed installation.
        const keys = Object.keys(queue), values = (/**
         * @type {(Stored | null)[]}
         */
        (new Array(keys.length)));
        for (let i = 0; i < keys.length; i++)
            values[i] = copyStored(queue[keys[i]], shareRequest);
        for (const name in streams)
            if (Object.hasOwn(streams, name)) {
                const record = streams[name];
                const owned = state.streams[name];
                if (!shareRequest) {
                    state.streams[name] = copyStreamRecord(record, true);
                }
                else {
                    const previous = owned.pending;
                    Object.assign(owned, record);
                    if (record.ordered)
                        owned.ordered = { ...record.ordered, history: { ...record.ordered.history } };
                    if (record.pending)
                        owned.pending = previous && previous.intent === record.pending.intent
                            && previous.queue === record.pending.queue && previous.http === record.pending.http
                            ? Object.assign(previous, record.pending) : { ...record.pending };
                    else if (!Object.hasOwn(record, 'pending'))
                        delete owned.pending;
                    if (!Object.hasOwn(record, 'id'))
                        Reflect.deleteProperty(owned, 'id');
                }
                if (record.caller === null && (record.next !== 0n || record.pending)) {
                    this.isIntact = undefined;
                    this.rows = undefined;
                }
            }
        for (let i = 0; i < keys.length; i++)
            this.setRow(keys[i], values[i]);
        return true;
    }
    /**
     * @returns {void}
     */
    clearLedgers() {
        this.ledgerEpoch++;
        for (const ledger of this.ledgers.values())
            ledger.invalidateAll();
        this.ledgers.clear();
        this.extraQueue = undefined;
    }
    /**
     * @param {bigint} queue
     * @returns {QueueLedger}
     */
    getLedger(queue) {
        let ledger = this.ledgers.get(queue);
        if (!ledger)
            this.ledgers.set(queue, ledger = new QueueLedger());
        return ledger;
    }
    /**
     * @param {bigint} queue
     * @param {bigint} order
     * @returns {OwnedSlot | undefined}
     */
    findSlot(queue, order) {
        return this.ledgers.get(queue)?.find(order);
    }
    /**
     * @param {string} key
     * @returns {Stored | undefined}
     */
    findByKey(key) {
        const parsed = parseQueueKey(key);
        if (parsed) {
            const slot = this.findSlot(parsed[0], parsed[1]);
            if (slot)
                return slot;
        }
        return this.extraQueue?.get(key);
    }
    /**
     * @param {bigint} unit
     * @returns {void}
     */
    noteDelivery(unit) {
        this.deliveryCount++;
        if (unit >= this.deliveryNext)
            this.deliveryNext = unit + 1n;
    }
    /**
     * @returns {void}
     */
    dropDelivery() {
        this.deliveryCount--;
        if (this.deliveryCount === 0)
            this.deliveryNext = 0n;
    }
    /**
     * @returns {bigint}
     */
    scanNextDeliveryUnit() {
        let next = 0n;
        for (const ledger of this.ledgers.values()) {
            for (let i = 0; i < ledger.slots.length; i++) {
                const row = ledger.slots[i];
                if (row?.delivery && row.delivery.unit >= next)
                    next = row.delivery.unit + 1n;
            }
        }
        if (this.extraQueue) {
            for (const row of this.extraQueue.values()) {
                if (row.delivery && row.delivery.unit >= next)
                    next = row.delivery.unit + 1n;
            }
        }
        return next;
    }
    /**
     * @param {Caller | null} caller
     * @returns {Caller | null}
     */
    ownedCaller(caller) {
        if (caller === null)
            return null;
        const bound = (/**
         * @type {Installation}
         */
        (this.installation)).caller;
        return sameCaller(caller, bound) ? bound : copyCaller(caller);
    }
    /**
     * @param {Stored} row
     * @param {boolean} ownBuffers
     * @returns {OwnedSlot}
     */
    putSlot(row, ownBuffers) {
        const ledger = this.getLedger(row.queue);
        const existing = ledger.find(row.order);
        if (existing) {
            if (existing.delivery)
                this.dropDelivery();
            ledger.remove(existing);
        }
        /**
         * @type {OwnedSlot}
         */
        const slot = {
            queue: row.queue, key: row.key, order: row.order, intent: row.intent,
            caller: ownBuffers ? this.ownedCaller(row.caller) : copyCaller(row.caller),
            want: ownBuffers ? row.want : copyWant(row.want),
            args: ownBuffers ? row.args : new Uint8Array(row.args),
            at: row.at,
            deadlineMs: row.deadlineMs,
            position: row.position,
            sent: row.sent,
            delivery: row.delivery,
            retained: row.retained,
            ledger, index: -1, epoch: this.ledgerEpoch, live: true,
        };
        ledger.insert(slot);
        if (slot.delivery)
            this.noteDelivery(slot.delivery.unit);
        return slot;
    }
    /**
     * @param {string} key
     * @param {Stored | null} row
     * @returns {void}
     */
    setRow(key, row) {
        const parsed = parseQueueKey(key);
        if (row && parsed && row.queue === parsed[0] && row.order === parsed[1]) {
            this.putSlot(row, true);
            return;
        }
        if (!row && parsed) {
            const ledger = this.ledgers.get(parsed[0]);
            const existing = ledger?.find(parsed[1]);
            if (existing) {
                if (existing.delivery)
                    this.dropDelivery();
                (/**
                 * @type {QueueLedger}
                 */
                (ledger)).remove(existing);
                if ((/**
                 * @type {QueueLedger}
                 */
                (ledger)).count === 0 && this.ledgers.size > 64)
                    this.ledgers.delete(parsed[0]);
                return;
            }
        }
        const prior = this.extraQueue?.get(key);
        if (prior?.delivery)
            this.dropDelivery();
        if (row) {
            (this.extraQueue ??= new Map()).set(key, row);
            if (row.delivery)
                this.noteDelivery(row.delivery.unit);
        }
        else
            this.extraQueue?.delete(key);
    }
    /**
     * @param {readonly Stored[]} records
     * @param {(MemorySlot | undefined)[]} slots
     * @param {boolean} shareRequest
     * @param {number} count
     * @returns {void}
     */
    admitSlots(records, slots, shareRequest, count) {
        for (let i = 0; i < count; i++) {
            slots[i] = this.putSlot(records[i], shareRequest);
        }
    }
    /**
     * @param {readonly MemoryIssueEntry[]} entries
     * @param {number} count
     * @returns {void}
     */
    applyIssue(entries, count) {
        const streams = (/**
         * @type {Installation}
         */
        (this.installation)).streams;
        for (let i = 0; i < count; i++) {
            const { stream, slot, position, once, allocate } = entries[i];
            const owned = (/**
             * @type {StreamRecord}
             */
            (streams[stream]));
            owned.sent = true;
            if (once)
                slot.sent = true;
            else {
                slot.position = position;
                if (allocate)
                    (/**
                     * @type {import("./persistence.js").QueueHeader}
                     */
                    (owned.ordered)).allocated = position;
            }
        }
    }
    /**
     * @param {readonly MemorySettleEntry[]} entries
     * @param {readonly string[]} settledStreams
     * @param {readonly bigint[]} settledPositions
     * @param {boolean} shareRequest
     * @param {string | undefined} retiring
     * @param {number} entryCount
     * @param {number} settledCount
     * @returns {void}
     */
    applySettle(entries, settledStreams, settledPositions, shareRequest, retiring, entryCount, settledCount) {
        const streams = (/**
         * @type {Installation}
         */
        (this.installation)).streams;
        if (retiring !== undefined)
            (/**
             * @type {StreamRecord}
             */
            (streams[retiring])).retired = true;
        for (let i = 0; i < settledCount; i++) {
            (/**
             * @type {import("./persistence.js").QueueHeader}
             */
            ((/**
             * @type {StreamRecord}
             */
            (streams[settledStreams[i]])).ordered)).settled = settledPositions[i];
        }
        for (let i = 0; i < entryCount; i++) {
            const { slot, delivery, retained } = entries[i];
            if (retained) {
                const copiedDelivery = copyOutcome(delivery.outcome);
                const copiedRetained = retained.outcome === delivery.outcome ? copiedDelivery : copyOutcome(retained.outcome);
                slot.retained = retained.deliveryVersion !== undefined
                    ? { outcome: copiedRetained, deliveryVersion: retained.deliveryVersion }
                    : { outcome: copiedRetained };
                slot.delivery = { ...delivery, outcome: copiedDelivery };
            }
            else {
                slot.delivery = shareRequest ? delivery : { ...delivery, outcome: copyOutcome(delivery.outcome) };
            }
            this.noteDelivery(delivery.unit);
        }
    }
    /**
     * @param {readonly MemorySlot[]} slots
     * @param {number} count
     * @returns {void}
     */
    applyReceipt(slots, count) {
        for (let i = 0; i < count; i++) {
            const slot = (/**
             * @type {OwnedSlot}
             */
            (slots[i]));
            if (slot.delivery)
                this.dropDelivery();
            if (slot.retained)
                slot.delivery = undefined;
            else {
                slot.ledger.remove(slot);
                if (slot.ledger.count === 0 && this.ledgers.size > 64)
                    this.ledgers.delete(slot.queue);
            }
        }
    }
    /**
     * @param {string} key
     * @returns {Promise<Uint8Array | null>}
     */
    async image(key) {
        return this.images.get(key)?.slice() ?? null;
    }
    /**
     * @param {string} key
     * @param {Uint8Array} snapshot
     * @param {number} bytesMax
     * @returns {Promise<void>}
     */
    async putImage(key, snapshot, bytesMax) {
        const { store, evict } = admitImage(this.index, key, snapshot.length, bytesMax);
        for (const name of evict)
            this.images.delete(name);
        if (store)
            this.images.set(key, snapshot.slice());
    }
    /**
     * @returns {Promise<void>}
     */
    async clearImages() {
        this.images.clear();
        this.index = { seq: 0, entries: {} };
    }
}
const memoryPatch = MemoryStorage.prototype.patch;
const memoryRead = MemoryStorage.prototype.read;
const memoryWrite = MemoryStorage.prototype.write;
const memoryLock = MemoryStorage.prototype.lock;
