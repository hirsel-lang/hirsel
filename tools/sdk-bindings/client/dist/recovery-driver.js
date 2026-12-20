/**
 * @import {Installation, InstallationRows, InstallationScope, Lease, MemoryLedger, QueueEdits, Storage, StreamEdits} from './persistence.js'
 */
import { CorruptState, fresh, installationRows, intact, memoryLedger, patchMemory, readInstallationRows, sameCaller, } from './persistence.js';
/**
 * @import {Caller} from './protocol/frame.js'
 */
import { intentBytes } from './publication-driver.js';
/**
 * @import {Lane} from './lanes.js'
 */
/**
 * @import {Completion, DriverRequest, StepEffect, StreamState} from './protocol/step.js'
 */
export class RecoveryDriver {
    storage;
    scope;
    fence;
    shareRequest;
    /**
     * @type {(MemoryLedger) | undefined}
     */
    verifiedLedger;
    verifiedEpoch = -1;
    verifiedLanesEpoch = -1;
    /**
     * @type {(Caller | null) | undefined}
     */
    verifiedCaller;
    /**
     * @param {Storage} storage
     * @param {InstallationScope} scope
     * @param {() => Promise<void>} fence
     * @param {boolean} shareRequest
     */
    constructor(storage, scope, fence, shareRequest) {
        this.storage = storage;
        this.scope = scope;
        this.fence = fence;
        this.shareRequest = shareRequest;
    }
    /**
     * @param {boolean} wait
     * @returns {Promise<Lease | null>}
     */
    acquire(wait) {
        return this.storage.lock('install', wait);
    }
    /**
     * @returns {MemoryLedger | undefined}
     */
    ledger() {
        return this.storage[memoryLedger]?.(this.scope);
    }
    /**
     * @param {ReadonlyMap<number, Lane>} lanes
     * @param {Caller | null} caller
     * @returns {MemoryLedger | false | undefined}
     */
    currentLedger(lanes, caller, lanesEpoch = -1) {
        const ledger = this.storage[memoryLedger]?.(this.scope);
        if (!ledger)
            return;
        if (lanesEpoch >= 0 && ledger === this.verifiedLedger && ledger.epoch === this.verifiedEpoch &&
            lanesEpoch === this.verifiedLanesEpoch && caller === this.verifiedCaller) {
            return ledger;
        }
        for (const { stream } of lanes.values()) {
            const record = ledger.stream(stream);
            if (!record || !sameCaller(record.caller, caller))
                return false;
        }
        if (lanesEpoch >= 0) {
            this.verifiedLedger = ledger;
            this.verifiedEpoch = ledger.epoch;
            this.verifiedLanesEpoch = lanesEpoch;
            this.verifiedCaller = caller;
        }
        return ledger;
    }
    /**
     * @param {ReadonlyMap<number, Lane>} lanes
     * @param {Caller | null} caller
     * @returns {InstallationRows | undefined | Promise<InstallationRows | undefined>}
     */
    currentRows(lanes, caller) {
        const rows = this.storage[readInstallationRows]?.(this.scope);
        if (rows instanceof Promise)
            return rows.then(rows => rows ? this.checkRows(rows, lanes, caller) : this.readRows(lanes, caller));
        if (rows)
            return this.checkRows(rows, lanes, caller);
        return this.readRows(lanes, caller);
    }
    /**
     * @param {InstallationRows} rows
     * @param {ReadonlyMap<number, Lane>} lanes
     * @param {Caller | null} caller
     * @returns {InstallationRows | undefined}
     */
    checkRows(rows, lanes, caller) {
        for (const { stream } of lanes.values()) {
            const record = rows.stream(stream);
            if (!record || !sameCaller(record.caller, caller))
                return;
        }
        return rows;
    }
    /**
     * @param {ReadonlyMap<number, Lane>} lanes
     * @param {Caller | null} caller
     * @returns {Promise<InstallationRows | undefined>}
     */
    async readRows(lanes, caller) {
        const state = await this.current([...lanes.values()].map(lane => lane.stream), caller);
        return state && installationRows(state);
    }
    /**
     * @param {Iterable<string>} streams
     * @param {Caller | null} caller
     * @returns {Promise<Installation | undefined>}
     */
    async current(streams, caller) {
        /**
         * @type {Installation | null}
         */
        let state;
        try {
            state = await this.storage.read();
        }
        catch (error) {
            if (!(error instanceof CorruptState))
                throw error;
            state = null;
        }
        if (!state || !intact(state)) {
            await this.storage.write(fresh(state?.installation));
            return;
        }
        if (state.installation !== this.scope.installation || state.generation !== this.scope.generation)
            return;
        for (const name of streams) {
            const record = state.streams[name];
            if (!record || !sameCaller(record.caller, caller))
                return;
        }
        return state;
    }
    /**
     * @param {Iterable<Lane>} lanes
     * @param {StreamEdits} records
     * @param {Caller | null} caller
     * @returns {StreamState[]}
     */
    streams(lanes, records, caller) {
        /**
         * @type {StreamState[]}
         */
        const streams = [];
        for (const lane of lanes) {
            const record = records[lane.stream];
            if (!record?.id || !sameCaller(record.caller, caller))
                continue;
            const pending = record.pending;
            streams.push({ stream: record.id, next: record.next, retired: record.retired,
                pending: pending ? { tag: 'Some', value: { intent: intentBytes(pending.intent), queue: new Uint8Array(), order: pending.order,
                        entry: pending.want, arguments: pending.args, phase: { tag: pending.inflight ? 'Sent' : 'Persisted', value: pending.p } } }
                    : { tag: 'None' } });
        }
        return streams;
    }
    /**
     * @param {{state: Installation; lease: bigint; streams: StreamState[];
        issue(request: DriverRequest): StepEffect; complete(operation: bigint, completion: Completion): Promise<void>}} input
     * @returns {Promise<void>}
     */
    async commit(input) {
        const { state, lease, streams } = input;
        const effect = input.issue({ tag: 'Storage', value: { tag: 'Persist', value: { lease, streams } } });
        try {
            await this.storage.write(state);
            await input.complete(effect.operation, { tag: 'Done' });
        }
        catch (error) {
            await input.complete(effect.operation, { tag: 'Failed', value: String(error) });
            throw error;
        }
    }
    /**
     * @param {StreamEdits} streams
     * @param {QueueEdits} [queue]
     * @returns {true | Promise<boolean>}
     */
    patch(streams, queue = {}) {
        try {
            const committed = this.storage[patchMemory]?.(this.scope, streams, queue, this.shareRequest);
            if (committed === true)
                return true;
            if (committed === false)
                return this.fenced();
            return Promise.resolve(this.storage.patch(this.scope, streams, queue)).then(ok => ok || this.fenced(), error => this.failed(error));
        }
        catch (error) {
            return this.failed(error);
        }
    }
    /**
     * @param {unknown} error
     * @returns {Promise<boolean>}
     */
    async failed(error) {
        if (!(error instanceof CorruptState))
            throw error;
        await this.storage.write(fresh(this.scope.installation));
        return this.fenced();
    }
    /**
     * @returns {Promise<boolean>}
     */
    async fenced() { await this.fence(); return false; }
}
