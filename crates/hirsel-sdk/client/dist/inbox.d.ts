import type { Codec } from './protocol/codec.js';
import { Frame } from './protocol/frame.js';
type Batch = Extract<Frame, {
    tag: 'Batch';
}>;
interface Receive {
    schedule: (drain: () => void | Promise<void>) => void;
    frame: (frame: Frame) => void | Promise<void>;
    settle: (frames: readonly Batch[]) => void | Promise<void>;
    invalid: () => void | Promise<void>;
    capacity: (bytes: bigint) => void;
}
export declare class Inbox {
    private tail?;
    private buffered;
    private endedAttempt?;
    private activePool?;
    seal(): void;
    receiver(attempt: number, codec: Codec<Frame>, limit: bigint, receive: Receive): ({ data }: {
        data: unknown;
    }) => void;
    private drain;
}
export {};
