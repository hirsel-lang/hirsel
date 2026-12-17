import { Fifo } from './fifo.js';
import { Deadlines } from './deadlines.js';
import { type Clock } from './browser.js';
import type { KernelEvent, Transition } from './kernel.js';
import { type Binding, type Lane, type QueuedCall, type Waiter } from './lanes.js';
import type { Outcome } from './outcome.js';
import { type Caller, type Installation, type InstallationRows, type InstallationScope, type MemoryLedger, type Lease, type MemorySlot, type OwedDelivery, type QueueHeader, type QueueEdits, type RetainedOutcome, type Storage, type Stored, type StreamEdits, type StreamRecord } from './persistence.js';
import { type OrderedFrameScratch } from './credit.js';
import type { Frame, SettledCursor, StoreId, Want } from './protocol/frame.js';
import type { PendingIntent } from './protocol/step.js';
import type { Fate } from './publication.js';
export interface Item {
    record: Stored;
    readonly key: string;
    readonly queue: Queue;
    readonly call: QueuedCall;
    readonly once: boolean;
    slotIndex?: number;
    inFlight?: bigint;
    durable: boolean;
    withdrawn?: true;
    issueWhenStored?: true;
    lane?: Lane;
    local?: bigint;
    memorySlot?: MemorySlot;
}
export interface Claim {
    queue: Queue;
    record: StreamRecord & {
        ordered: QueueHeader;
    };
    owned: boolean;
    authLedger?: MemoryLedger;
    authEpoch: number;
    authCaller?: Caller | null;
    authHistory?: StoreId;
    authBranch: number;
    handle?: bigint;
    blocked?: boolean;
    cursor?: bigint;
    reported?: bigint;
    retired?: boolean;
    unconfirmed?: bigint;
    issueStamp: number;
    issueAllocated?: bigint;
    replyStamp: number;
    replyThrough?: bigint;
    dispatched?: Item;
    onceInFlight?: Item;
}
export interface Issued {
    id: bigint;
    claim: Claim;
    item: Item;
    position: bigint;
    bytes: bigint;
    bytesNum?: number;
    once: boolean;
    seenStamp: number;
}
export interface ReplySettlement {
    claim: Claim;
    item: Item;
    outcome: OwedDelivery['outcome'];
    version?: bigint;
    group?: number;
}
export interface AdjacentRow extends ReplySettlement {
    send: Issued;
}
export declare class OrderedSends {
    private readonly indexed;
    private readonly run;
    private head;
    private count;
    private readonly pool;
    private byteCount;
    private bigBytes;
    get bytes(): bigint;
    get size(): number;
    values(): IterableIterator<Issued>;
    clear(): void;
    add(issued: Issued, charge?: bigint | number): void;
    private indexRun;
    get(id: bigint, offset?: number): Issued | undefined;
    take(id: bigint, claim: Claim, item: Item, position: bigint, bytes: number, once: boolean): Issued;
    recycle(issued: Issued): void;
    retireRun(count: number, release?: (issued: Issued) => void): boolean;
    delete(issued: Issued): void;
}
export declare function idle(claim: Claim): boolean;
export interface Queue {
    readonly token: bigint;
    stream?: string;
    bytes?: Uint8Array;
    lease?: Lease;
    readonly items: Fifo<Item>;
    records: number;
    width: number;
    ownKey?: string;
    lane?: Lane;
    heldIndex?: number;
    claim?: Claim;
}
export interface Settlement {
    readonly edits: QueueEdits;
    applied(): void;
}
export interface Adopted {
    readonly edits: QueueEdits;
    readonly restore: PendingIntent[];
    readonly fates: Fate[];
}
export interface OrderedHost {
    readonly queues: Queues;
    readonly managed: boolean;
    canResume(): boolean;
    caller(): Caller | null;
    now(): bigint;
    clock(): number;
    deadline(): number;
    current(): boolean;
    gone(slot: number): boolean;
    shareRequest(): boolean;
    pump(): void;
    releaseLedger(): void;
    transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>;
    rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>;
    acquireLedger(): MemoryLedger | Promise<undefined> | undefined;
    save(state: Installation): Promise<void>;
    patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
    send(frame: Frame): void;
    sendOrdered?: (scratch: OrderedFrameScratch, count: number, cursorCount: number) => void;
    sendOrderedOne?: (handle: bigint, epoch: bigint, key: Uint8Array, position: bigint, slot: number, deadline: number, arg: Uint8Array, once: boolean, cursors: readonly SettledCursor[], cursorCount: number) => void;
    retry(ms: number, fn: () => void): void;
    fail(): Promise<void>;
    fence(): Promise<void>;
    capacity(stream: string, p: bigint, request: bigint, reply: bigint): void;
    recovered(items: readonly Item[]): boolean;
    resubscribe(): Promise<void>;
    undecided(queue: bigint): void;
}
interface Host {
    readonly storage: Storage;
    readonly scope: InstallationScope;
    readonly clock: Clock;
    readonly ageMs: number;
    caller(): Caller | null;
    managedScope(): string | undefined;
    bindingFor(want: Want): Binding | undefined;
    returnedError?: (want: Want, bytes: Uint8Array) => boolean;
    locked<T>(fn: () => T | Promise<T>): T | Promise<T>;
    patch(streams: StreamEdits, queue: QueueEdits): true | Promise<boolean>;
    admitMemory(records: readonly Stored[], slots: (MemorySlot | undefined)[], count?: number): true | undefined;
    admitMemoryLocked(records: readonly Stored[], slots: (MemorySlot | undefined)[], count: number): true | undefined;
    admitMemoryOneLocked(record: Stored): MemorySlot | undefined;
    noteSent?(intent: bigint, position: bigint, row?: PendingIntent): void;
    notePreparing?(intent: bigint, row?: PendingIntent): void;
    reduce(event: KernelEvent): Transition;
    record(delivery: {
        fate: Fate;
        call?: Waiter;
    }): void;
    recordOrdered(call: Waiter, intent: bigint, outcome: Outcome<Uint8Array>, deliveryVersion: bigint, position?: bigint): void;
    withdrawn(): void;
    enqueue(fn: () => void | Promise<void>): Promise<void>;
    enqueueVoid(fn: () => void | Promise<void>): void;
    idle(): boolean;
    expired(item: Item): Promise<void>;
    timeout(call: QueuedCall): Promise<void>;
    pump(): void;
    issue(): void;
    leaseLost(): Promise<void>;
}
export declare class Queues {
    private readonly host;
    private readonly own;
    private readonly held;
    private readonly heldList;
    private readonly scan;
    private active;
    private defaultQueue?;
    private readonly byKey;
    private readonly intents;
    private readonly retained;
    private readonly scratchActive;
    private readonly scratchRecords;
    private readonly scratchSlots;
    private readonly storeQueues;
    private readonly storeItems;
    private storeHead;
    private storeTail;
    private spareItems?;
    private submitQueue?;
    private submitItems?;
    private submitReceipt?;
    private readonly isDefaultClock;
    private readonly memoryRows;
    readonly deadlines: Deadlines;
    constructor(host: Host);
    private addHeld;
    private removeHeld;
    updateScan(queue: Queue): void;
    get allBusy(): boolean;
    collectDispatch(queues: Queue[], needsClaim: Queue[]): Item[] | undefined;
    owned(): readonly Queue[];
    get width(): number;
    private tally;
    queueFor(key: string): Queue & {
        bytes: Uint8Array;
    };
    private readonly drainStore;
    private allIntents;
    submit(call: QueuedCall, queue: Queue, key: string, order: bigint, deadlineMs: number | undefined, signal: AbortSignal | undefined): Promise<void>;
    private watchAbort;
    private enqueueFailure;
    sealSubmissions(): void;
    private finishStore;
    private failStore;
    private writeItems;
    private store;
    private lease;
    private watch;
    adopt(state: Installation, leased: ReadonlySet<string>): Promise<Adopted>;
    private pendingIntent;
    get directDispatch(): boolean;
    dispatchedOne(item: Item): void;
    dispatched(items: readonly Item[], count?: number): void;
    attach(lane: Lane): boolean;
    waitingCalls(calls?: Fifo<QueuedCall>): QueuedCall[];
    item(call: QueuedCall | Waiter | undefined): Item | undefined;
    selectLanes(calls: readonly QueuedCall[], lanes: ReadonlyMap<number, Lane>, selected: (Lane | undefined)[]): void;
    bound(call: QueuedCall, lane: Lane): void;
    sent(item: Item, id: bigint): void;
    dropped(lane: Lane): void;
    private expiry;
    private waiting;
    private schedule;
    sweep(): Promise<void>;
    private detach;
    detachAll(error: unknown): void;
    rejectDispatched(error: Error): void;
    unwait(item: Item): void;
    deadlineAt(call: Waiter | undefined): number | undefined;
    private withdraw;
    private forget;
    settle(edits: Record<string, Stored | null>, key: string | undefined, outcome: Outcome<Uint8Array> | RetainedOutcome, deliveryVersion?: bigint): Item | undefined;
    settleItem(edits: Record<string, Stored | null>, item: Item | undefined, outcome: Outcome<Uint8Array> | RetainedOutcome, deliveryVersion?: bigint): Item | undefined;
    retainedFailure(item: Item, outcome: Outcome<Uint8Array> | RetainedOutcome, deliveryVersion?: bigint): {
        readonly outcome: RetainedOutcome;
        readonly deliveryVersion?: bigint;
    } | null | undefined;
    present(items: readonly Item[], count?: number): void;
    applySettlement(item: Item, edits: QueueEdits): void;
    applyMemorySettlement(item: Item): void;
    forgetMemoryDirect(item: Item): void;
    private returnedError;
    publish(item: Item, outcome: Outcome<Uint8Array>, deliveryVersion: bigint): void;
    finish(ended: ReadonlyArray<readonly [Item, Outcome<Uint8Array> | RetainedOutcome, bigint?]>): Promise<void>;
    refuse(call: QueuedCall, why: string | Outcome<Uint8Array> | RetainedOutcome, deliveryVersion?: bigint): Promise<void>;
    lost(call: QueuedCall): void;
    bind(caller: Caller): Settlement;
    move(caller: Caller): Settlement;
    release(error: unknown): Promise<void>;
    close(): Promise<void>;
    acknowledge(intent: bigint): Promise<void>;
}
export {};
