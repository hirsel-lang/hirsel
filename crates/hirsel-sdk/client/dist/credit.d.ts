import type { CallCredit, CallStart, Frame, SettledCursor, WindowWant } from './protocol/frame.js';
import { type Clock } from './browser.js';
export declare const callsMax = 256;
export declare const callHeader = 12;
export declare const defaultFrameMax = 262144;
export declare function startCost(length: number, header: number, frameMax: number): number;
export declare const callItemBytes: (arg: Uint8Array, frameMax?: number) => number;
export declare const localItemBytes: (arg: Uint8Array, frameMax?: number) => number;
export declare function startHeader(start: CallStart): number;
export declare class CallWriter {
    private bytes;
    private view;
    encode(starts: readonly CallStart[], cursors: readonly SettledCursor[]): Uint8Array;
}
export declare class SendWindow {
    readonly epoch: bigint;
    private grant;
    readonly frameMax: number;
    readonly itemMax: number;
    readonly argumentMax: number;
    private want;
    private smallCallFrame;
    private spentCalls;
    private spentBytes;
    constructor(epoch: bigint, grant: CallCredit, frameMax: number, itemMax: number, argumentMax: number, want: WindowWant | undefined);
    apply(epoch: bigint, grant: CallCredit): boolean;
    get nextSend(): bigint;
    refused(): void;
    available(): {
        calls: bigint;
        bytes: bigint;
    };
    frames(starts: CallStart[], cursors?: (limit: number) => SettledCursor[]): Generator<Frame>;
    flush(depth: number, clock: Clock, pump: () => void): void;
    request(want: WindowWant, cursors: (reporting: boolean) => SettledCursor[]): Extract<Frame, {
        tag: 'Window';
    }> | undefined;
}
