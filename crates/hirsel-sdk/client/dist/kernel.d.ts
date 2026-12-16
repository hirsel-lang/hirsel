import { Fifo } from './fifo.js';
import { type FindWant } from './bindings.js';
import { Frame, type StorePosition, type StreamId, type Want, type WindowWant } from './protocol/frame.js';
import type { Budget, Capability, Completion, DriverRequest, EndReason, IntentPhase, Open, PendingIntent, Publication, RecoveryIdentity, Scope, StepEffect, StepInput, StepOutput, StreamState } from './protocol/step.js';
import { type Action, type Event, type Phase, type StepContext } from './state.js';
export { Frame } from './protocol/frame.js';
export { Fate, HostCommand, Publication, PullResult, StepEffect, StepInput, StepOutput, clientContractDigest } from './protocol/step.js';
export type { Budget, Capability, Completion, DriverRequest, EndReason, Open, PendingIntent, StoreRequest } from './protocol/step.js';
interface Head {
    slotIndex?: number;
    readonly unit: Publication;
    readonly cost: Budget;
    readonly fates?: readonly {
        intent: bigint;
    }[];
}
interface Operation {
    readonly request: DriverRequest;
    readonly epoch: number;
}
type IntentKey = bigint | string;
type PendingRow = PendingIntent & {
    sentPosition?: bigint;
    directSlot?: number;
};
declare class PendingTable {
    private readonly keys;
    private readonly slots;
    private singleKey?;
    private singleRow?;
    private count;
    private readonly rows;
    get size(): number;
    snapshotEntries(): Array<readonly [IntentKey, PendingRow]>;
    get(key: IntentKey): PendingRow | undefined;
    add(key: IntentKey, row: PendingRow): void;
    addDirect(key: bigint, row: PendingRow, slot: number): void;
    hasDirect(key: bigint, slot: number): boolean;
    private insert;
    remove(key: IntentKey, keepRetained?: boolean): PendingRow | undefined;
    removeDirect(key: bigint, row?: PendingRow): PendingRow | undefined;
    clear(): void;
}
declare class StoredUsage {
    count: number;
    private size;
    get work(): bigint;
    get bytes(): bigint;
    admit(length: number, bounds?: Budget): boolean;
    remove(length: number): void;
}
export interface KernelState {
    readonly bindings: StepContext;
    readonly identity: Pick<Scope, 'place' | 'history'>;
    readonly capabilities: readonly Capability['tag'][];
    phase: Phase;
    positionDomain?: Omit<StorePosition, 'version'>;
    bookmark?: StorePosition;
    readonly queue: Fifo<Head>;
    readonly held: Map<bigint, Budget>;
    charged: Budget;
    page: bigint;
    operation: bigint;
    readonly operations: Map<bigint, Operation>;
    attempt?: bigint;
    lease?: bigint;
    scope?: Scope;
    streams: readonly StreamState[];
    open?: Open;
    ended: boolean;
    order: bigint;
    readonly wants: Want[];
    readonly findWant: FindWant;
    demand: WindowWant;
    readonly handles: Map<number, {
        id?: number;
        slot: number;
        args: Uint8Array;
    }>;
    nextWire: number;
    readonly pending: PendingTable;
    pendingBytes: bigint;
    stored: StoredUsage;
    readonly bounds: Budget;
    latest?: StreamId;
}
export declare const defaultQueueBounds: Budget;
export declare function initialState(bindings: StepContext, capabilities: readonly Capability['tag'][], wants?: Want[], identity?: Pick<Scope, 'place' | 'history'>, bounds?: Budget): KernelState;
export type KernelEvent = StepInput | {
    tag: 'Phase';
    event: Event;
} | {
    tag: 'Request';
    request: DriverRequest;
} | {
    tag: 'Demand';
    value: WindowWant;
} | {
    tag: 'RetireInstances';
} | {
    tag: 'IntentPhases';
    updates: readonly {
        intent: bigint;
        phase: IntentPhase;
    }[];
} | {
    tag: 'Restore';
    intent: PendingIntent;
} | {
    tag: 'Forget';
    intents?: readonly bigint[];
} | {
    tag: 'Offer';
    unit: Publication;
    fates?: readonly {
        intent: bigint;
    }[];
    frame?: Frame;
    owed?: RecoveryIdentity[];
} | {
    tag: 'Overflow';
    required: Budget;
    owed?: RecoveryIdentity[];
};
export type SessionAction = (Action & {
    readonly effect?: StepEffect;
}) | {
    tag: 'ReadWelcomeClock';
    effect: StepEffect;
};
export interface Transition extends StepOutput {
    readonly state: KernelState;
    readonly actions: readonly SessionAction[];
    readonly completed?: Completion;
}
/** The largest Batch carrying a Complete a connection offers in its Hello: the largest record
 * whose frames, sent back to back, fit the receiver's room. A record past the frame floor may
 * arrive as Pieces, each adding its header. */
export declare function recordOffer({ hard, reserve }: Open): number;
export declare function frameCost(frame: Frame): Budget;
export declare function frameFits(state: KernelState, frame: Frame): boolean;
export declare function frameFitCost(state: KernelState, frame: Frame): number;
export declare function pendingIntents(state: KernelState, includeArguments: boolean): ({
    intent: Uint8Array<ArrayBufferLike>;
    queue: Uint8Array<ArrayBuffer>;
    order: bigint;
    entry: Want;
    phase: IntentPhase;
} | {
    arguments: Uint8Array<ArrayBuffer>;
    intent: Uint8Array<ArrayBufferLike>;
    queue: Uint8Array<ArrayBuffer>;
    order: bigint;
    entry: Want;
    phase: IntentPhase;
})[];
export declare function admitCallDirect(state: KernelState, key: bigint, entry: Want, copyEntry: boolean, args: Uint8Array, queue: Uint8Array, slotHint?: number): PendingIntent | 'Malformed' | 'Capacity';
export declare function setPreparingPhase(state: KernelState, intent: bigint, row?: PendingIntent): void;
export declare function setSentPhase(state: KernelState, intent: bigint, position: bigint, row?: PendingIntent): void;
export declare function forgetDirect(state: KernelState, key: bigint, row?: PendingIntent): void;
export declare function publishBatchDirect(state: KernelState, frame: Frame | undefined, deliveries: readonly {
    readonly fate: {
        readonly intent: bigint;
    };
}[], withObservers: boolean, precomputedBytes?: number): true | Budget | undefined;
export declare function releaseBatchDirect(state: KernelState, cost: Budget): void;
export declare function openRefusal(capabilities: KernelState['capabilities'], { required, hard, reserve }: Open): EndReason | undefined;
/** Advance the owned session in place. Effects and publications outlive the step. */
export declare function step(state: KernelState, input: KernelEvent, callKey?: bigint): Transition;
