import { copyWant } from './bindings.js';
/**
 * @import {Installation, InstallationScope, ImageIndex, Lease, QueueEdits, Storage, Stored, StreamEdits} from './persistence.js'
 */
import { admitImage, matchesRecords, matchesScope, patchMemory, RECOVERY_VERSION, runMemoryInstallation } from './persistence.js';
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
 * @param {Stored | null} row
 * @returns {Stored | null}
 */
function copyStored(row) {
    return row && { ...row, want: copyWant(row.want), args: new Uint8Array(row.args),
        caller: row.caller && { ...row.caller, subject: new Uint8Array(row.caller.subject) },
        ...(row.delivery && { delivery: structuredClone(row.delivery) }),
        ...(row.retained && { retained: structuredClone(row.retained) }) };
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
     * @type {LockCell}
     */
    fastCell = {};
    /**
     * @template T
     * @param {() => T | Promise<T>} work
     * @returns {Promise<T> | undefined}
     */
    [runMemoryInstallation](work) {
        if (this.lock !== MemoryStorage.prototype.lock || this.locks.has('install'))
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
        this.installation = structuredClone(state);
    }
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} queue
     * @returns {Promise<boolean>}
     */
    async patch(scope, streams, queue) {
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
            if (value)
                state.queue[first] = value;
            else
                delete state.queue[first];
            for (const key in rest) {
                const row = rest[key];
                if (row)
                    state.queue[key] = row;
                else
                    delete state.queue[key];
            }
        }
        return true;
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
