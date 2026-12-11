import type { BatchFrame } from './image.js';
import { type SendWindow } from './credit.js';
import { type Caller, type Installation, type InstallationRows, type MemoryLedger, type Stored, type StreamRecord } from './persistence.js';
import type { Item, Queues } from './queues.js';
import type { Frame, QueueLimits, QueueReply, SettledCursor, StoreId, WindowWant } from './protocol/frame.js';
type Ready = Extract<Frame, {
    tag: 'QueueReady';
}>;
type Incoming = Ready | Extract<Frame, {
    tag: 'Revoked';
}>;
interface Host {
    readonly queues: Queues;
    caller(): Caller | null;
    now(): bigint;
    clock(): number;
    deadline(): number;
    current(): boolean;
    gone(slot: number): boolean;
    transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>;
    rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>;
    ledger<T>(fn: (ledger: MemoryLedger) => T | Promise<T>): {
        value: T | undefined | Promise<T | undefined>;
    } | undefined;
    shareRequest(): boolean;
    save(state: Installation): Promise<void>;
    patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
    send(frame: Frame): void;
    pump(): void;
    retry(ms: number, fn: () => void): void;
    fail(): Promise<void>;
    fence(): Promise<void>;
    capacity(stream: string, p: bigint, request: bigint, reply: bigint): void;
    recovered(items: readonly Item[]): boolean;
    resubscribe(): Promise<void>;
}
export declare class OrderedDispatch {
    private readonly host;
    private readonly nativeCodec;
    private history?;
    private branch;
    private limits?;
    private readonly owners;
    private readonly sends;
    private readonly entryKeys;
    private sentBytes;
    private claiming?;
    private opening;
    private staged;
    private mismatch?;
    constructor(host: Host, nativeCodec: boolean);
    get inFlight(): number;
    open(history: StoreId, branch: number, limits: QueueLimits): void;
    close(): void;
    private claim;
    private cost;
    private key;
    private eligible;
    demand(want: WindowWant, window?: SendWindow): WindowWant;
    cursors(limit: number, defer: boolean): SettledCursor[];
    pump(window: SendWindow): void | Promise<void>;
    private pumpOwed;
    private pumpQueues;
    private pumpRefuse;
    private pumpContinue;
    private issue;
    private authority;
    control(frame: Incoming): Promise<void>;
    private retire;
    adjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => boolean | Promise<boolean>): boolean | undefined | Promise<boolean | undefined>;
    answers(rows: readonly QueueReply[], version: bigint): Promise<boolean>;
    private forgetSend;
    private settle;
    handoff(publish: () => boolean): boolean | Promise<boolean>;
    private receipt;
}
export {};
