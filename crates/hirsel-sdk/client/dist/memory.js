import { copyWant } from './bindings.js';
/**
 * @import {Installation, InstallationScope, ImageIndex, Lease, QueueEdits, Storage, StreamEdits} from './persistence.js'
 */
import { admitImage, applyQueue, matchesRecords, matchesScope, RECOVERY_VERSION } from './persistence.js';
/**
 * @typedef {{ held: boolean; queue: Array<() => void> }} LockCell
 */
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
     * @param {string} name
     * @param {boolean} wait
     * @returns {Promise<Lease | null>}
     */
    async lock(name, wait) {
        const existing = this.locks.get(name);
        const cell = existing ?? { held: false, queue: [] };
        if (!existing)
            this.locks.set(name, cell);
        if (!cell.held) {
            cell.held = true;
            return this.lease(name, cell);
        }
        if (!wait)
            return null;
        return new Promise(resolve => cell.queue.push(() => resolve(this.lease(name, cell))));
    }
    /**
     * @param {string} name
     * @param {LockCell} cell
     * @returns {Lease}
     */
    lease(name, cell) {
        /**
         * @type {(() => void) | undefined}
         */
        let end;
        /**
         * @type {Promise<void> | undefined}
         */
        let lost;
        let released = false;
        return {
            get lost() { return lost ??= released ? Promise.resolve() : (/**
             * @type {Promise<void>}
             */
            (new Promise(resolve => { end = resolve; }))); },
            release: async () => {
                if (released)
                    return;
                released = true;
                end?.();
                const next = cell.queue.shift();
                if (next)
                    next();
                else {
                    cell.held = false;
                    this.locks.delete(name);
                }
            },
        };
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
        const state = this.installation;
        if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams))
            return false;
        // Prepare the owned queue values before changing the committed installation.
        /**
         * @type {Record<string, QueueEdits[string]>}
         */
        const writes = Object.create(null);
        for (const key of Object.keys(queue)) {
            const row = queue[key];
            writes[key] = row === null ? null : { ...row, want: copyWant(row.want), args: new Uint8Array(row.args),
                caller: row.caller && { ...row.caller, subject: new Uint8Array(row.caller.subject) },
                ...(row.retained && { retained: structuredClone(row.retained) }) };
        }
        for (const name of Object.keys(streams)) {
            const record = streams[name];
            state.streams[name] = { ...record, ...(record.pending && { pending: { ...record.pending } }) };
        }
        applyQueue(state.queue, writes);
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
