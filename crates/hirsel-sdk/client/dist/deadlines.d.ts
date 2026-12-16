import type { Clock } from './browser.js';
import type { QueuedCall } from './lanes.js';
export declare class Deadlines {
    private readonly clock;
    private readonly wake;
    private readonly buckets;
    private readonly first;
    private next;
    private ageNext;
    private armed;
    private count;
    private timer?;
    constructor(clock: Clock, wake: () => void);
    due(now: number): boolean;
    dueClock(clock: Clock): boolean;
    watchAge(at: number): void;
    takeAge(now: number): boolean;
    resetAge(at: number): void;
    remove(call: QueuedCall): void;
    set(call: QueuedCall, at: number): void;
    private fire;
    private arm;
    take(now: number): QueuedCall[];
    clear(): void;
}
