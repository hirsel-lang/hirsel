import type { Codec } from './protocol/codec.js';
import { Frame } from './protocol/frame.js';
type Batch = Extract<Frame, {
    tag: 'Batch';
}>;
export declare function replyBytes(frame: Batch): number | undefined;
interface Receive {
    schedule: (drain: () => void | Promise<void>) => void;
    frame: (frame: Frame) => void | Promise<void>;
    credit?: (epoch: bigint, calls: bigint, byteCount: bigint, shareCalls: number, shareBytes: bigint) => boolean;
    settle: (frames: readonly Batch[]) => void | Promise<void>;
    invalid: () => void | Promise<void>;
    capacity: (bytes: bigint) => void;
}
export declare class Inbox {
    private tail?;
    private buffered;
    private bufferedNum;
    private endedAttempt?;
    private assembling?;
    private recordLimit;
    seal(): void;
    receiver(attempt: number, codec: Codec<Frame>, limit: bigint, record: number, receive: Receive): ({ data }: {
        data: unknown;
    }) => void;
    private drain;
    private invalid;
    private resume;
    private resumeFrame;
    private resumeCredit;
    private assemble;
}
export {};
