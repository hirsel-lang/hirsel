import type { SendWindow } from './credit.js';
import { type InstallationRows } from './persistence.js';
import type { SettledCursor } from './protocol/frame.js';
import type { Claim, Issued, Item, OrderedHost, OrderedSends, ReplySettlement } from './queues.js';
export interface StoredOrderedAccess {
    readonly host: OrderedHost;
    readonly sends: OrderedSends;
    authority(state: Pick<InstallationRows, 'caller' | 'stream'>, claim: Claim, localRetirement?: boolean): boolean;
    key(item: Item): Uint8Array;
    setOnce(claim: Claim, item: Item | undefined): void;
    cursors(limit: number, defer: boolean): SettledCursor[];
    markCursors(): void;
    takeMismatch(): Issued | undefined;
    peekMismatch(): Issued | undefined;
}
export declare function issueStored(access: StoredOrderedAccess, claims: readonly Claim[], items: readonly Item[], prices: readonly number[], count: number, window: SendWindow): boolean | Promise<boolean>;
export declare function settleStored(access: StoredOrderedAccess, rows: readonly ReplySettlement[], through: Map<Claim, bigint>, version: bigint | undefined, retiring: Claim | undefined, count?: number): boolean | Promise<boolean>;
export declare function receiptStored(access: StoredOrderedAccess, savedItems: readonly Item[], publish: () => boolean): boolean | Promise<boolean>;
