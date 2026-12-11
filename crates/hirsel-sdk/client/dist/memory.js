import { copyWant } from './bindings.js';
/**
 * @import {Installation, InstallationRows, InstallationScope, ImageIndex, Lease, QueueEdits, RetainedOutcome, Storage, Stored, StreamEdits} from './persistence.js'
 */
import { admitImage, installationRows, intact, matchesRecords, matchesScope, maxU64, nextDeliveryUnit, patchMemory, readInstallationRows, RECOVERY_VERSION, runMemoryInstallation } from './persistence.js';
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
 * @returns {Stored | null}
 */
function copyStored(row) {
    if (!row)
        return null;
    const { delivery, retained } = row;
    const owed = delivery && { ...delivery, outcome: copyOutcome(delivery.outcome) };
    return { ...row, want: copyWant(row.want), args: new Uint8Array(row.args),
        caller: row.caller && { ...row.caller, subject: new Uint8Array(row.caller.subject) },
        ...(owed && { delivery: owed }), ...(retained && { retained: { ...retained,
                outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome) } }) };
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
     * @template T
     * @param {() => T | Promise<T>} work
     * @returns {Promise<T> | undefined}
     */
    [runMemoryInstallation](work) {
        if (this.lock !== memoryLock || this.locks.has('install'))
            return;
        this.locks.set('install', this.fastCell);
        return this.runOwned(work);
    }
    /**
     * @template T
     * @param {() => T | Promise<T>} work
     * @returns {Promise<T>}
     */
    async runOwned(work) {
        try {
            return await work();
        }
        finally {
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
        return structuredClone(this.installation);
    }
    /**
     * @param {Installation} state
     * @returns {Promise<void>}
     */
    async write(state) {
        const snapshot = structuredClone(state);
        this.installation = snapshot;
        this.rows = undefined;
    }
    /**
     * @param {InstallationScope} scope
     * @returns {InstallationRows | undefined}
     */
    [readInstallationRows](scope) {
        const state = this.installation;
        if (this.lock !== memoryLock || this.read !== memoryRead || this.write !== memoryWrite || this.patch !== memoryPatch ||
            !state || !matchesScope(state, scope))
            return;
        if (!this.rows) {
            if (!intact(state))
                return;
            this.deliveryCount = 0;
            this.deliveryNext = 0n;
            for (const row of Object.values(state.queue))
                if (row.delivery) {
                    this.deliveryCount++;
                    if (row.delivery.unit >= this.deliveryNext)
                        this.deliveryNext = row.delivery.unit + 1n;
                }
            this.rows = installationRows(state, lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
                ? this.deliveryNext : nextDeliveryUnit(state.queue));
        }
        return this.rows;
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @returns {Promise<boolean>}
     */
    async patch(scope, streams, queue) {
        this.rows = undefined;
        return this.commitPatch(scope, streams, queue);
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @returns {boolean | undefined}
     */
    [patchMemory](scope, streams, queue) {
        if (this.patch === memoryPatch)
            return this.commitPatch(scope, streams, queue);
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @returns {boolean}
     */
    commitPatch(scope, streams, queue) {
        const state = this.installation;
        if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams))
            return false;
        // Prepare the owned queue values before changing the committed installation.
        /**
         * @type {string | undefined}
         */
        let first;
        // Prepare the owned queue values before changing the committed installation.
        /**
         * @type {Stored | null}
         */
        let value = null;
        // Prepare the owned queue values before changing the committed installation.
        /**
         * @type {Record<string, Stored | null> | undefined}
         */
        let rest;
        for (const key in queue)
            if (Object.hasOwn(queue, key)) {
                if (first === undefined) {
                    first = key;
                    value = copyStored(queue[key]);
                }
                else
                    (rest ??= Object.create(null))[key] = copyStored(queue[key]);
            }
        for (const name in streams)
            if (Object.hasOwn(streams, name)) {
                const record = streams[name];
                const owned = state.streams[name];
                const previous = owned.pending;
                Object.assign(owned, record);
                if (record.caller === null && (record.next !== 0n || record.pending))
                    this.rows = undefined;
                if (record.pending)
                    owned.pending = previous && previous.intent === record.pending.intent
                        && previous.queue === record.pending.queue && previous.http === record.pending.http
                        ? Object.assign(previous, record.pending) : { ...record.pending };
                else if (!Object.hasOwn(record, 'pending'))
                    delete owned.pending;
                if (!Object.hasOwn(record, 'id'))
                    Reflect.deleteProperty(owned, 'id');
            }
        if (first !== undefined) {
            this.setRow(state.queue, first, value);
            for (const key in rest)
                this.setRow(state.queue, key, rest[key]);
        }
        return true;
    }
    /**
     * @param {Installation['queue']} queue
     * @param {string} key
     * @param {Stored | null} row
     * @returns {void}
     */
    setRow(queue, key, row) {
        if (this.rows) {
            if (queue[key]?.delivery)
                this.deliveryCount--;
            if (row?.delivery) {
                this.deliveryCount++;
                if (row.delivery.unit >= this.deliveryNext)
                    this.deliveryNext = row.delivery.unit + 1n;
            }
            if (!this.deliveryCount)
                this.deliveryNext = 0n;
        }
        if (row)
            queue[key] = row;
        else
            delete queue[key];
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
