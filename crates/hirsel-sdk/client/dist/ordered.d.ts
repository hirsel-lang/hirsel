import type { BatchFrame } from './image.js';
import { type SendWindow } from './credit.js';
import { type Caller, type Installation, type Stored, type StreamRecord } from './persistence.js';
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
    save(state: Installation): Promise<void>;
    patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
    send(frame: Frame): void;
    pump(): void;
    retry(ms: number, fn: () => void): void;
    fail(): Promise<void>;
    fence(state: Installation): Promise<void>;
    capacity(stream: string, p: bigint, request: bigint, reply: bigint): void;
    recovered(items: readonly Item[]): boolean;
    resubscribe(): Promise<void>;
}
export declare class OrderedDispatch {
    private readonly host;
    private history?;
    private branch;
    private limits?;
    private readonly owners;
    private readonly sends;
    private claiming?;
    private opening;
    private staged;
    private mismatch?;
    constructor(host: Host);
    open(history: StoreId, branch: number, limits: QueueLimits): void;
    close(): void;
    private claim;
    private cost;
    private eligible;
    demand(want: WindowWant, window?: SendWindow): WindowWant;
    cursors(limit?: number): SettledCursor[];
    pump(window: SendWindow): Promise<void>;
    private issue;
    private authority;
    control(frame: Incoming): Promise<void>;
    private retire;
    adjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => Promise<boolean>): Promise<boolean | undefined>;
    answers(rows: readonly QueueReply[], version: bigint): Promise<boolean>;
    private settle;
    handoff(publish: () => boolean): Promise<boolean>;
    private receipt;
}
export {};
