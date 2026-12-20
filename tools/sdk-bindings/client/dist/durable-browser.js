/**
 * @import {ImageIndex, Storage, Installation, InstallationScope, Lease, QueueEdits, StreamEdits} from './persistence.js'
 */
import { admitImage, CorruptState, decodeRecord, decodeState, decodeStored, encodeState, matchesScope, RECOVERY_VERSION, sameCaller } from './persistence.js';
import { StorageVersion } from './client-api.js';
import { equal } from './image.js';
/**
 * @import {KeptDriver, OfflinePolicy} from './kept.js'
 */
import { digestHex } from './kept.js';
/**
 * @import {Caller} from './persistence.js'
 */
// The IndexedDB version of this client's database. `images` holds the ordinary snapshots; the
// `kept*` stores hold kept headers, their content, the offline code cache and the device policy.
export const BROWSER_STORAGE_VERSION = 4;
const stores = (/**
 * @type {const}
 */
(['state', 'queue', 'images', 'kept', 'kept-content', 'kept-code', 'kept-policy']));
const intentStores = ['state', 'queue'];
// The database at this client's version, or the version of a stored database it refuses.
/**
 * @param {string} name
 * @returns {Promise<IDBDatabase | number>}
 */
function open(name) {
    const request = indexedDB.open(name, BROWSER_STORAGE_VERSION);
    return new Promise((resolve, reject) => {
        /**
         * @type {number | undefined}
         */
        let refused;
        request.onupgradeneeded = event => {
            if (event.oldVersion === 0) {
                for (const store of stores)
                    request.result.createObjectStore(store);
                return;
            }
            refused = event.oldVersion;
            (/**
             * @type {IDBTransaction}
             */
            (request.transaction)).abort();
        };
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => {
            if (refused !== undefined)
                resolve(refused);
            // A database of a later version fails the open with VersionError, which names no version.
            else if (request.error?.name === 'VersionError')
                resolve(storedVersion(name));
            else
                reject(request.error);
        };
        // Another tab holds an earlier version open and does not close it.
        request.onblocked = event => reject(new StorageVersion(event.oldVersion, BROWSER_STORAGE_VERSION));
    });
}
/**
 * @param {string} name
 * @returns {Promise<number>}
 */
function storedVersion(name) {
    const request = indexedDB.open(name);
    return new Promise((resolve, reject) => {
        request.onsuccess = () => { request.result.close(); resolve(request.result.version); };
        request.onerror = () => reject(request.error);
    });
}
// Deletes the database of `name` with every pending intent, retained failure and image it holds,
// whatever its version. Only the host calls this; opening never deletes a database.
/**
 * @returns {Promise<void>}
 */
export function eraseBrowserStorage(name = 'hirsel') {
    const request = indexedDB.deleteDatabase(name);
    return new Promise((resolve, reject) => {
        request.onsuccess = () => resolve();
        request.onerror = () => reject(request.error);
        request.onblocked = () => reject(new Error('another tab holds the client database open'));
    });
}
/**
 * @implements {Storage}
 */
export class BrowserStorage {
    name;
    version = RECOVERY_VERSION;
    durability = (/**
     * @type {const}
     */
    ('crash'));
    /**
     * @type {(IDBDatabase) | undefined}
     */
    db;
    // Kept images, present when the host gives a code cache bound for offline releases.
    /**
     * @type {(BrowserKept) | undefined}
     */
    kept;
    /**
     * @param {{codeBytesMax?: number}} [options]
     */
    constructor(name = 'hirsel', options = {}) {
        this.name = name;
        if (options.codeBytesMax !== undefined)
            this.kept = new BrowserKept(() => this.database(), options.codeBytesMax);
    }
    /**
     * @param {string} name
     * @param {boolean} wait
     * @returns {Promise<Lease | null>}
     */
    async lock(name, wait) {
        /**
         * @type {(lease: Lease | null) => void}
         */
        let grant = (/**
         * @type {(lease: Lease | null) => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        /**
         * @type {(error: unknown) => void}
         */
        let fail = (/**
         * @type {(error: unknown) => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        const acquired = (/**
         * @type {Promise<Lease | null>}
         */
        (new Promise((resolve, reject) => { grant = resolve; fail = reject; })));
        /**
         * @type {() => void}
         */
        let release = (/**
         * @type {() => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        const held = (/**
         * @type {Promise<void>}
         */
        (new Promise(resolve => { release = resolve; })));
        /**
         * @type {() => void}
         */
        let lost = (/**
         * @type {() => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        const ended = (/**
         * @type {Promise<void>}
         */
        (new Promise(resolve => { lost = resolve; })));
        const prefix = this.name === 'hirsel' ? 'hirsel-' : `hirsel-${this.name}-`;
        const completed = navigator.locks.request(prefix + name, { mode: 'exclusive', ifAvailable: !wait }, async (lock) => {
            if (!lock) {
                grant(null);
                return;
            }
            grant({ lost: ended, release: async () => { release(); await completed; } });
            await held;
        });
        void completed.then(lost, error => { fail(error); lost(); });
        return acquired;
    }
    /**
     * @returns {Promise<IDBDatabase>}
     */
    async database() {
        if (this.db)
            return this.db;
        // A database of another version is refused before any write and left as it is.
        const opened = await open(this.name);
        if (typeof opened === 'number')
            throw new StorageVersion(opened, BROWSER_STORAGE_VERSION);
        opened.onversionchange = () => { opened.close(); this.db = undefined; };
        opened.onclose = () => { this.db = undefined; };
        this.db = opened;
        return opened;
    }
    /**
     * @returns {Promise<Installation | null>}
     */
    async read() {
        const db = await this.database();
        return new Promise((resolve, reject) => {
            const tx = db.transaction(intentStores, 'readonly'), store = tx.objectStore('state'), queue = tx.objectStore('queue');
            const keys = store.getAllKeys(), values = store.getAll();
            const intents = queue.getAllKeys(), stored = queue.getAll();
            tx.oncomplete = () => {
                try {
                    if (keys.result.length === 0) {
                        resolve(null);
                        return;
                    }
                    const header = values.result[keys.result.indexOf('installation')];
                    const directory = values.result[keys.result.indexOf('directory')];
                    if (typeof header !== 'string')
                        throw new CorruptState();
                    const state = decodeState(header);
                    if (!Array.isArray(directory))
                        throw new CorruptState();
                    if (state.directory.length !== 0 || Object.keys(state.streams).length !== 0
                        || Object.keys(state.queue).length !== 0)
                        throw new CorruptState();
                    state.directory = directory;
                    const names = new Set(directory);
                    if (names.size !== directory.length)
                        throw new CorruptState();
                    for (const [index, name] of keys.result.entries()) {
                        if (name === 'installation' || name === 'directory')
                            continue;
                        const record = values.result[index];
                        if (typeof name !== 'string' || !names.has(name) || typeof record !== 'string')
                            throw new CorruptState();
                        state.streams[name] = decodeRecord(record, name);
                    }
                    for (const [index, key] of intents.result.entries()) {
                        const record = stored.result[index];
                        if (typeof key !== 'string' || typeof record !== 'string')
                            throw new CorruptState();
                        state.queue[key] = decodeStored(record, key);
                    }
                    resolve(state);
                }
                catch (error) {
                    reject(error);
                }
            };
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB read aborted'));
        });
    }
    /**
     * @param {Installation} state
     * @returns {Promise<void>}
     */
    async write(state) {
        const db = await this.database();
        await (/**
         * @type {Promise<void>}
         */
        (new Promise((resolve, reject) => {
            const tx = db.transaction(intentStores, 'readwrite', { durability: 'strict' });
            const store = tx.objectStore('state'), queue = tx.objectStore('queue');
            const header = store.get('installation');
            header.onsuccess = () => {
                try {
                    if (typeof header.result === 'string') {
                        try {
                            decodeState(header.result);
                        }
                        catch (error) {
                            if (!(error instanceof CorruptState))
                                throw error;
                        }
                    }
                    store.clear();
                    queue.clear();
                    store.put(encodeState({ ...state, directory: [], streams: {}, queue: {} }), 'installation');
                    store.put(state.directory, 'directory');
                    for (const [name, record] of Object.entries(state.streams))
                        store.put(encodeState(record), name);
                    for (const [key, record] of Object.entries(state.queue))
                        queue.put(encodeState(record), key);
                }
                catch (error) {
                    reject(error);
                    tx.abort();
                }
            };
            tx.oncomplete = () => resolve();
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB commit aborted'));
        })));
    }
    // The stream records and the stored intents of a bind or a settlement commit in one strict
    // transaction over both object stores.
    /**
     * @param {InstallationScope} scope
     * @param {StreamEdits} streams
     * @param {QueueEdits} intents
     * @returns {Promise<boolean>}
     */
    async patch(scope, streams, intents) {
        const db = await this.database();
        return new Promise((resolve, reject) => {
            const tx = db.transaction(intentStores, 'readwrite', { durability: 'strict' });
            const store = tx.objectStore('state'), queue = tx.objectStore('queue');
            const header = store.get('installation');
            const edits = Object.entries(streams).map(([name, record]) => ({ name, record, prior: store.get(name) }));
            let remaining = edits.length + 1, committed = false;
            const finish = () => {
                if (--remaining !== 0)
                    return;
                try {
                    if (typeof header.result !== 'string' || !matchesScope(decodeState(header.result), scope))
                        return;
                    if (!edits.every(({ name, record, prior }) => typeof prior.result === 'string' && sameCaller(decodeRecord(prior.result, name).caller, record.caller)))
                        return;
                    for (const { name, record } of edits)
                        store.put(encodeState(record), name);
                    for (const [key, record] of Object.entries(intents)) {
                        if (record === null)
                            queue.delete(key);
                        else
                            queue.put(encodeState(record), key);
                    }
                    committed = true;
                }
                catch (error) {
                    reject(error);
                    tx.abort();
                }
            };
            header.onsuccess = finish;
            for (const { prior } of edits)
                prior.onsuccess = finish;
            tx.oncomplete = () => resolve(committed);
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB commit aborted'));
        });
    }
    /**
     * @param {string} key
     * @returns {Promise<Uint8Array | null>}
     */
    async image(key) {
        const db = await this.database();
        return new Promise((resolve, reject) => {
            const tx = db.transaction(['images'], 'readonly'), request = tx.objectStore('images').get(key);
            tx.oncomplete = () => resolve(request.result instanceof Uint8Array ? request.result : null);
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB read aborted'));
        });
    }
    // A snapshot is not part of any settlement, so its write takes the default durability. The
    // `index` record holds each snapshot's size and store order; an unreadable one drops them all.
    // Kept bytes are charged first, in the same transaction: an ordinary snapshot never displaces a pin.
    /**
     * @param {string} key
     * @param {Uint8Array} snapshot
     * @param {number} bytesMax
     * @returns {Promise<void>}
     */
    async putImage(key, snapshot, bytesMax) {
        const db = await this.database();
        await (/**
         * @type {Promise<void>}
         */
        (new Promise((resolve, reject) => {
            const scope = this.kept ? ['images', 'kept', 'kept-content'] : ['images'];
            const tx = db.transaction(scope, 'readwrite'), store = tx.objectStore('images');
            const read = store.get('index');
            const kept = this.kept && [tx.objectStore('kept').getAll(), tx.objectStore('kept-content').getAll()];
            let remaining = kept ? 3 : 1;
            const admit = () => {
                if (--remaining !== 0)
                    return;
                let room = bytesMax;
                for (const values of kept ?? [])
                    for (const value of values.result)
                        room -= value instanceof Uint8Array ? value.length : 0;
                let index = (/**
                 * @type {ImageIndex}
                 */
                (read.result));
                if (!validIndex(index)) {
                    store.clear();
                    index = { seq: 0, entries: {} };
                }
                const admitted = admitImage(index, key, snapshot.length, room);
                for (const name of admitted.evict)
                    store.delete(name);
                if (admitted.store)
                    store.put(snapshot, key);
                store.put(index, 'index');
            };
            read.onsuccess = admit;
            for (const values of kept ?? [])
                values.onsuccess = admit;
            tx.oncomplete = () => resolve();
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB commit aborted'));
        })));
    }
    /**
     * @returns {Promise<void>}
     */
    async clearImages() {
        const db = await this.database();
        await (/**
         * @type {Promise<void>}
         */
        (new Promise((resolve, reject) => {
            const tx = db.transaction(['images'], 'readwrite', { durability: 'strict' });
            tx.objectStore('images').clear();
            tx.oncomplete = () => resolve();
            tx.onabort = () => reject(tx.error ?? new Error('IndexedDB commit aborted'));
        })));
    }
    /**
     * @returns {void}
     */
    close() { this.db?.close(); this.db = undefined; }
}
const validIndex = (/**
 * @param {ImageIndex | undefined} index
 * @returns {index is ImageIndex}
 */
(index) => !!index && typeof index === 'object' && Number.isSafeInteger(index.seq) && !!index.entries
    && typeof index.entries === 'object' && Object.entries(index.entries).every(([key, entry]) => key !== 'index'
    && Array.isArray(entry) && entry.length === 2 && entry.every(Number.isSafeInteger)));
/**
 * @typedef {'kept' | 'kept-content' | 'kept-code' | 'kept-policy'} Store
 */
// One transaction over `scope`. `work` issues its requests and returns the transaction's answer,
// read once it has committed. Every kept write is strict: it returns once it is durable.
/**
 * @template T
 * @param {Promise<IDBDatabase>} db
 * @param {Store | Array<Store | 'images'>} scope
 * @param {IDBTransactionMode} mode
 * @param {(tx: IDBTransaction) => () => T} work
 * @returns {Promise<T>}
 */
async function transact(db, scope, mode, work) {
    const opened = await db;
    return (/**
     * @type {Promise<T>}
     */
    (new Promise((resolve, reject) => {
        const tx = mode === 'readwrite' ? opened.transaction(scope, mode, { durability: 'strict' }) : opened.transaction(scope, mode);
        /**
         * @type {() => T}
         */
        let answer;
        try {
            answer = work(tx);
        }
        catch (error) {
            tx.abort();
            reject(error);
            return;
        }
        tx.oncomplete = () => resolve(answer());
        tx.onabort = () => reject(tx.error ?? new Error('IndexedDB transaction aborted'));
    })));
}
const bytesOf = (/**
 * @param {unknown} value
 * @returns {Uint8Array | null}
 */
(value) => value instanceof Uint8Array ? value : null);
const callerName = (/**
 * @param {Caller} caller
 */
(caller) => `${caller.issuer}.${digestHex(caller.subject)}`);
// Kept headers, content and code of one browser installation. A header is keyed by its image key;
// content and code are immutable and keyed by their SHA-256. Each write is one strict IndexedDB
// transaction, so a crash leaves the old record or the new one, and a header swap compares and
// replaces in the same transaction.
/**
 * @implements {KeptDriver}
 */
export class BrowserKept {
    db;
    codeBytesMax;
    /**
     * @param {() => Promise<IDBDatabase>} db
     * @param {number} codeBytesMax
     */
    constructor(db, codeBytesMax) {
        this.db = db;
        this.codeBytesMax = codeBytesMax;
    }
    /**
     * @param {string} key
     * @returns {Promise<Uint8Array | null>}
     */
    header(key) {
        return transact(this.db(), 'kept', 'readonly', tx => {
            const request = tx.objectStore('kept').get(key);
            // A record that is no byte string still counts, so it is invalidated rather than skipped.
            return () => request.result === undefined ? null : bytesOf(request.result) ?? new Uint8Array(0);
        });
    }
    /**
     * @returns {Promise<Array<[string, Uint8Array]>>}
     */
    headers() {
        return transact(this.db(), 'kept', 'readonly', tx => {
            const store = tx.objectStore('kept'), keys = store.getAllKeys(), values = store.getAll();
            return () => keys.result.flatMap((/**
             * @returns {Array<[string, Uint8Array]>}
             */
            (key, i) => typeof key === 'string' ? [[key, bytesOf(values.result[i]) ?? new Uint8Array(0)]] : []));
        });
    }
    /**
     * @param {string} key
     * @param {Uint8Array | null} expect
     * @param {Uint8Array | null} next
     * @returns {Promise<boolean>}
     */
    swap(key, expect, next) {
        return transact(this.db(), 'kept', 'readwrite', tx => {
            const store = tx.objectStore('kept'), read = store.get(key);
            let swapped = false;
            read.onsuccess = () => {
                const current = read.result === undefined ? null : bytesOf(read.result) ?? new Uint8Array(0);
                if (current === null ? expect !== null : expect === null || !equal(current, expect))
                    return;
                if (next)
                    store.put(next.slice(), key);
                else
                    store.delete(key);
                swapped = true;
            };
            return () => swapped;
        });
    }
    /**
     * @param {Store} store
     * @param {string} key
     * @param {Uint8Array} bytes
     * @returns {Promise<void>}
     */
    put(store, key, bytes) {
        return transact(this.db(), store, 'readwrite', tx => { tx.objectStore(store).put(bytes.slice(), key); return () => { }; });
    }
    /**
     * @param {Store} store
     * @param {string} key
     * @returns {Promise<Uint8Array | null>}
     */
    get(store, key) {
        return transact(this.db(), store, 'readonly', tx => {
            const request = tx.objectStore(store).get(key);
            return () => bytesOf(request.result);
        });
    }
    /**
     * @param {Store} store
     * @returns {Promise<Map<string, number>>}
     */
    sizes(store) {
        return transact(this.db(), store, 'readonly', tx => {
            const s = tx.objectStore(store), keys = s.getAllKeys(), values = s.getAll();
            return () => new Map(keys.result.flatMap((/**
             * @returns {Array<[string, number]>}
             */
            (key, i) => typeof key === 'string' ? [[key, bytesOf(values.result[i])?.length ?? 0]] : [])));
        });
    }
    /**
     * @param {Store} store
     * @param {string} key
     * @returns {Promise<void>}
     */
    delete(store, key) {
        return transact(this.db(), store, 'readwrite', tx => { tx.objectStore(store).delete(key); return () => { }; });
    }
    /**
     * @param {Uint8Array} digest
     * @param {Uint8Array} bytes
     * @returns {Promise<void>}
     */
    putContent(digest, bytes) { return this.put('kept-content', digestHex(digest), bytes); }
    /**
     * @param {Uint8Array} digest
     * @returns {Promise<Uint8Array | null>}
     */
    content(digest) { return this.get('kept-content', digestHex(digest)); }
    /**
     * @returns {Promise<Map<string, number>>}
     */
    contents() { return this.sizes('kept-content'); }
    /**
     * @param {string} digest
     * @returns {Promise<void>}
     */
    deleteContent(digest) { return this.delete('kept-content', digest); }
    /**
     * @param {Uint8Array} digest
     * @param {Uint8Array} bytes
     * @returns {Promise<void>}
     */
    putCode(digest, bytes) { return this.put('kept-code', digestHex(digest), bytes); }
    /**
     * @param {Uint8Array} digest
     * @returns {Promise<Uint8Array | null>}
     */
    code(digest) { return this.get('kept-code', digestHex(digest)); }
    /**
     * @returns {Promise<Map<string, number>>}
     */
    codes() { return this.sizes('kept-code'); }
    /**
     * @param {string} digest
     * @returns {Promise<void>}
     */
    deleteCode(digest) { return this.delete('kept-code', digest); }
    /**
     * @param {number} keep
     * @returns {Promise<void>}
     */
    evictOrdinary(keep) {
        return transact(this.db(), ['images'], 'readwrite', tx => {
            const store = tx.objectStore('images'), read = store.get('index');
            read.onsuccess = () => {
                const index = (/**
                 * @type {ImageIndex}
                 */
                (read.result));
                if (!validIndex(index)) {
                    store.clear();
                    return;
                }
                let total = 0;
                for (const [size] of Object.values(index.entries))
                    total += size;
                for (const [name, [size]] of Object.entries(index.entries).sort((a, b) => a[1][1] - b[1][1])) {
                    if (total <= keep)
                        break;
                    total -= size;
                    delete index.entries[name];
                    store.delete(name);
                }
                store.put(index, 'index');
            };
            return () => { };
        });
    }
    /**
     * @param {Caller} caller
     * @returns {Promise<OfflinePolicy>}
     */
    policy(caller) {
        return transact(this.db(), 'kept-policy', 'readonly', tx => {
            const request = tx.objectStore('kept-policy').get(callerName(caller));
            return () => request.result === 'allow' ? 'allow' : 'locked';
        });
    }
    /**
     * @param {Caller} caller
     * @param {OfflinePolicy} policy
     * @returns {Promise<void>}
     */
    setPolicy(caller, policy) {
        return transact(this.db(), 'kept-policy', 'readwrite', tx => {
            tx.objectStore('kept-policy').put(policy, callerName(caller));
            return () => { };
        });
    }
}
