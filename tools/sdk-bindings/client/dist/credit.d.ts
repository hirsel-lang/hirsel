import type { CallCredit, CallStart, Frame, SettledCursor, Want, WindowWant } from './protocol/frame.js';
import { type Clock } from './browser.js';
export declare function entryKey(want: Want): Uint8Array;
export declare const queueHeader: (want: Want) => number;
export declare const callsMax = 256;
export declare const callHeader = 12;
export declare const defaultFrameMax = 262144;
export declare function startCost(length: number, header: number, frameMax: number): number;
export declare const callItemBytes: (arg: Uint8Array, frameMax?: number) => number;
export declare const localItemBytes: (arg: Uint8Array, frameMax?: number) => number;
export declare function startHeader(start: CallStart): number;
export declare class OrderedFrameScratch {
    readonly entries: {
        sendId: bigint;
        position: bigint;
        once: boolean;
        handle: bigint;
        epoch: bigint;
        key: Uint8Array;
        binding: number;
        deadline: number;
        arg: Uint8Array;
    }[];
    readonly cursors: SettledCursor[];
    size: number;
    clearRefs(count: number): void;
}
export declare class CallWriter {
    private bytes;
    private view;
    private lastSize;
    private lastSlice?;
    private ensure;
    private viewOf;
    encode(starts: readonly CallStart[], cursors: readonly SettledCursor[]): Uint8Array;
    encodeOrderedOne(handle: bigint, epoch: bigint, key: Uint8Array, position: bigint, slot: number, deadline: number, arg: Uint8Array, once: boolean, cursors: readonly SettledCursor[], cursorCount: number): Uint8Array;
    encodeOrdered(scratch: OrderedFrameScratch, count: number, cursorCount: number): Uint8Array;
    encodeWindow(epoch: bigint, calls: number, byteCount: bigint, headBytes: number, spentCalls: bigint, spentBytes: bigint, cursors: readonly SettledCursor[], cursorCount?: number): Uint8Array;
}
export declare class SendWindow {
    readonly epoch: bigint;
    readonly frameMax: number;
    readonly itemMax: number;
    readonly argumentMax: number;
    private smallCallFrame;
    private spentCalls;
    private spentBytes;
    private grantCalls;
    private grantBytes;
    private shareCalls;
    private shareBytes;
    private hasWant;
    private wantCalls;
    private wantBytes;
    private wantHead;
    constructor(epoch: bigint, grant: CallCredit, frameMax: number, itemMax: number, argumentMax: number, want: WindowWant | undefined);
    apply(epoch: bigint, grant: CallCredit): boolean;
    applyRaw(epoch: bigint, grantCalls: bigint, grantBytes: bigint, shareCalls: number, shareBytes: bigint): boolean;
    get nextSend(): bigint;
    get spentByteCount(): bigint;
    get availableCalls(): bigint;
    get availableBytes(): bigint;
    get availableCallsNum(): number;
    get availableBytesNum(): number;
    refused(): void;
    available(): {
        calls: bigint;
        bytes: bigint;
    };
    spendOrdered(count: number, cost: number): void;
    frames(starts: CallStart[], cursors?: (limit: number) => SettledCursor[]): Generator<Frame>;
    get canIdleAfterRefill(): boolean;
    flush(depth: number, clock: Clock, pump: () => void): void;
    planWindow(want: WindowWant, fillCursors: (reporting: boolean) => number): number;
    request(want: WindowWant, cursors: (reporting: boolean) => SettledCursor[]): Extract<Frame, {
        tag: 'Window';
    }> | undefined;
}
