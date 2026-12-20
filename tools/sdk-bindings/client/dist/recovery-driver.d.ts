import { type Installation, type InstallationRows, type InstallationScope, type Lease, type MemoryLedger, type QueueEdits, type Storage, type StreamEdits } from './persistence.js';
import type { Caller } from './protocol/frame.js';
import type { Lane } from './lanes.js';
import type { Completion, DriverRequest, StepEffect, StreamState } from './protocol/step.js';
export declare class RecoveryDriver {
    private readonly storage;
    private readonly scope;
    private readonly fence;
    readonly shareRequest: boolean;
    private verifiedLedger?;
    private verifiedEpoch;
    private verifiedLanesEpoch;
    private verifiedCaller?;
    constructor(storage: Storage, scope: InstallationScope, fence: () => Promise<void>, shareRequest: boolean);
    acquire(wait: boolean): Promise<Lease | null>;
    ledger(): MemoryLedger | undefined;
    currentLedger(lanes: ReadonlyMap<number, Lane>, caller: Caller | null, lanesEpoch?: number): MemoryLedger | false | undefined;
    currentRows(lanes: ReadonlyMap<number, Lane>, caller: Caller | null): InstallationRows | undefined | Promise<InstallationRows | undefined>;
    private checkRows;
    private readRows;
    current(streams: Iterable<string>, caller: Caller | null): Promise<Installation | undefined>;
    streams(lanes: Iterable<Lane>, records: StreamEdits, caller: Caller | null): StreamState[];
    commit(input: {
        state: Installation;
        lease: bigint;
        streams: StreamState[];
        issue(request: DriverRequest): StepEffect;
        complete(operation: bigint, completion: Completion): Promise<void>;
    }): Promise<void>;
    patch(streams: StreamEdits, queue?: QueueEdits): true | Promise<boolean>;
    private failed;
    private fenced;
}
