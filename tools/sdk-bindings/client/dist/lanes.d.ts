import type { HttpReply } from './delivery.js';
import type { Clock } from './browser.js';
import type { Deadlines } from './deadlines.js';
import { type EntryKind, type Options } from './client-api.js';
import type { FindWant } from './bindings.js';
import { type HttpRequest, type Installation, type Lease, type Pending, type Storage, type StreamId, type StreamRecord } from './persistence.js';
import { type SendWindow } from './credit.js';
import type { CallItem, CallStart, Done, LocalDone, LocalItem, Want, WindowWant } from './protocol/frame.js';
import type { Outcome } from './outcome.js';
import type { PendingCall } from './publication.js';
import type { PendingIntent, RecoveryIdentity, Scope } from './protocol/step.js';
import { type Phase } from './state.js';
export interface Waiter {
    resolve: (outcome: Outcome<Uint8Array>) => void;
    reject: (error: unknown) => void;
    intent: bigint;
    order: bigint;
    deadlineAt?: number;
    validate?: (bytes: Uint8Array) => unknown;
}
export interface Binding {
    readonly slot: number;
    readonly kind: EntryKind;
    readonly once: boolean;
    readonly entryKey: Uint8Array;
}
export type Leased = readonly [stream: string, lease: Lease, binding?: Binding];
export interface QueuedCall extends Waiter {
    want: Want;
    args: Uint8Array;
    binding?: Binding;
    http?: HttpRequest;
    slotIndex?: number;
    alarmAt?: number;
    alarmIndex?: number;
    queueItem?: import('./queues.js').Item;
    pendingRow?: PendingIntent;
    failed?: (bytes: Uint8Array) => boolean;
}
export declare function refused<R>(intent: bigint, error: unknown): PendingCall<Outcome<R>>;
export declare class TypedCall<R> implements QueuedCall {
    readonly intent: bigint;
    readonly pendingRow: PendingIntent;
    readonly binding: Binding | undefined;
    readonly http: HttpRequest | undefined;
    private readonly decode;
    get want(): Want;
    get args(): Uint8Array;
    get order(): bigint;
    readonly answer: PendingCall<Outcome<R>>;
    slotIndex?: number;
    alarmAt?: number;
    alarmIndex?: number;
    deadlineAt?: number;
    queueItem?: import('./queues.js').Item;
    private accept;
    reject: (error: unknown) => void;
    private bytes?;
    private decodedValue?;
    private isError;
    constructor(intent: bigint, pendingRow: PendingIntent, binding: Binding | undefined, http: HttpRequest | undefined, decode: (bytes: Uint8Array) => R);
    private read;
    validate(bytes: Uint8Array): void;
    failed(bytes: Uint8Array): boolean;
    resolve(outcome: Outcome<Uint8Array>): void;
}
export interface Lane {
    readonly id: number;
    stream: string;
    record: StreamRecord;
    lease: Lease;
    call?: Waiter;
    binding?: Binding;
    abort?: AbortController;
    retry?: unknown;
    forbidden?: boolean;
}
export interface Completion {
    lane: Lane;
    outcome: Outcome<Uint8Array>;
    advance: boolean;
    retire?: boolean;
    http?: HttpReply;
    deliveryVersion?: bigint;
}
export declare function rejectLaneCall(lane: Lane, error: Error): void;
export declare function indexBindings(findWant: FindWant, kinds: readonly EntryKind[], wants: readonly Want[]): (want: Want) => Binding | undefined;
export type FindBinding = ReturnType<typeof indexBindings>;
export declare function readInstallation(storage: Storage): Promise<{
    state: Installation;
    reset: boolean;
}>;
export declare function loadLanes(options: Options, bindingFor: FindBinding, leased: Array<[string, Lease]>, state: Installation, reset: boolean): Promise<{
    lanes: Leased[];
    lost: (bigint | undefined)[];
}>;
export declare function recoverLanes(state: Installation, leased: readonly Leased[], bindingFor: FindBinding, onLost: (intent: bigint) => void): {
    changed: boolean;
    lanes: Leased[];
};
export declare const unrecovered: (w: Want) => boolean;
export declare const callSize: (call: QueuedCall, frameMax: number) => number;
export declare function callDemandInto(out: WindowWant, pending: PendingLanes, lanes: ReadonlyMap<number, Lane>, local: ReadonlyMap<bigint, QueuedCall>, queue: {
    readonly size: number;
    [Symbol.iterator](): IterableIterator<QueuedCall>;
}): WindowWant;
export declare function callDemand(pending: PendingLanes, lanes: Iterable<Lane>, local: Iterable<QueuedCall>, queue: Iterable<QueuedCall>): WindowWant;
export declare class CallSelection {
    readonly ready: Lane[];
    readonly stored: QueuedCall[];
    readonly local: QueuedCall[];
    readonly free: (Lane | undefined)[];
    select(recovery: Iterable<Lane>, waiting: readonly QueuedCall[], window: SendWindow, phase: Extract<Phase, {
        tag: 'Ready';
    }>): void;
    takeLanes(lanes: Iterable<Lane>): void;
    needsDirectory(installation: bigint, now: bigint, age: bigint): boolean;
    clear(): void;
}
export declare function needsRemint({ id, sent, minter }: StreamRecord, installation: bigint, now: bigint, age: bigint): boolean;
export declare function callStarts(calls: CallItem[], local: LocalItem[]): CallStart[];
export declare const deadlineRefused: Outcome<Uint8Array>;
export declare const expired: (call: Waiter | undefined, now: number) => boolean;
export declare function watchWaiter(clock: Clock, deadlines: Deadlines, call: QueuedCall, signal: AbortSignal | undefined, deadlineMs: number | undefined, drop: (why: {
    error?: unknown;
}) => void): void;
export declare class PendingLanes {
    frameMax: number;
    reprice(frameMax: number, lanes: Iterable<Lane>): void;
    wireCalls: number;
    wireBytes: number;
    unsent: number;
    readonly candidates: Set<Lane>;
    private readonly pending;
    private readonly laneHttpKey;
    add(lane: Lane, record?: StreamRecord): void;
    remove(lane: Lane): void;
    replace(lane: Lane, record: StreamRecord): void;
    find(want: Want, request: HttpRequest): Lane | undefined;
}
export declare function owedRecoveries(lanes: Iterable<Lane>, scope: Scope | undefined): RecoveryIdentity[];
export declare class LeasedStreams {
    private readonly lanes;
    private key;
    has(name: string): boolean;
    set(name: string, lane: Lane): void;
    delete(name: string): void;
    get(id: StreamId): Lane | undefined;
}
export declare function owner(lanes: LeasedStreams, row: Done): Lane | undefined;
export declare const pendingFor: (record: StreamRecord, call: QueuedCall, installation: bigint) => Pending;
export declare function settledRecord({ lane, advance, retire }: Completion): StreamRecord;
export declare const transientKey: (stream: StreamId) => bigint;
export declare function inspectOutcomes(lanes: LeasedStreams, local: ReadonlyMap<bigint, QueuedCall>, done: readonly Done[], replies: readonly LocalDone[]): ReadonlyMap<bigint, number> | undefined;
export declare function collectAnswers(lanes: LeasedStreams, rows: readonly Done[], deliveryVersion: bigint, seen: Set<Lane>, complete: Completion[], validate: boolean): void;
export declare class KeyedTime {
    private readonly clock;
    at: bigint;
    retention: bigint;
    private atClock;
    constructor(clock: Clock);
    sample(at: bigint, retention?: bigint): void;
    now(): bigint;
}
export declare function mintStream(t: bigint): StreamId;
