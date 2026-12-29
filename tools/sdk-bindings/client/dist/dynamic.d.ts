export { decodeDescribe, type Describe, type DescribeEntry, type DescribeHook, type DescribeHostEntry, type DescribeHttpBinding, type DescribeRetention, type DescribeSchema, type DescribeSlot } from './describe.js';
import type { EventTransport } from './client-api.js';
import type { Describe } from './describe.js';
import { type CallOptions, type Subscription } from './image.js';
import type { Outcome } from './outcome.js';
import type { PendingCall } from './publication.js';
import { type Option } from './protocol/codec.js';
import type { LiveRoom, RoomHandlers } from './room.js';
export interface DynamicRow {
    readonly slot: string;
    readonly key: unknown;
    readonly value: Option<unknown>;
}
type Rows = Record<string, DynamicRow>;
type Keys = Record<string, unknown>;
export interface DynamicBindings {
    call(key: string, args: unknown, options?: CallOptions): PendingCall<Outcome<unknown>>;
    subscribe(key: string, args: unknown): Subscription<unknown, Rows, Keys>;
    room(key: string, args: unknown, handlers?: RoomHandlers<unknown, unknown>): LiveRoom<unknown, unknown, unknown, Rows, Keys>;
}
/** Bind by canonical export key (escaped module path, slash, escaped entry name). */
export declare function bindDynamic(description: Describe, client: EventTransport): DynamicBindings;
