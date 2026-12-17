import type { Option } from './protocol/codec.js';
export interface AppBinding {
    key: string;
    interface: string;
    identity: Uint8Array;
}
/** Select within one authenticated member projection, retaining its offer metadata. */
export declare function selectOffer<T extends AppBinding & {
    member: string;
}>(member: string, offers: readonly T[], wanted: AppBinding): T;
export interface AppScope {
    tenant: string;
    alias: string;
    install_id: Uint8Array;
    revision: Uint8Array;
    root: Uint8Array;
    release: Option<{
        lineage: Uint8Array;
        scoped_name: string;
        version: string;
        mapping: Uint8Array;
    }>;
    member: string;
    birth: bigint;
    activation: bigint;
    generation: bigint;
    digest: Uint8Array;
}
export interface AppGrant {
    issuer: Uint8Array;
    caller: Uint8Array;
    session: Uint8Array;
    grant: Uint8Array;
    until_ms: bigint;
}
export type AppSelection = AppBinding & {
    scope: AppScope;
};
export interface AppIntent {
    grant: AppGrant;
    selection: AppSelection;
    args: Uint8Array;
}
export interface AppJournal {
    /** Atomically insert if absent. Always return the original durable record, even on conflict. */
    begin(operation: Uint8Array, intent: AppIntent): Promise<{
        intent: AppIntent;
        request: Uint8Array | null;
    }>;
    /** Commit before resolving. Refuse replacement of a previously saved request. */
    issued(operation: Uint8Array, request: Uint8Array): Promise<void>;
}
export type AppAsk = {
    tag: 'AppIssueAsk';
    values: [AppGrant, Uint8Array, AppSelection, Uint8Array];
} | {
    tag: 'AppDispatchAsk';
    values: [AppGrant, AppSelection, Uint8Array, Uint8Array];
};
export type AppOperator = (ask: AppAsk) => Promise<{
    tag: 'AppRequestAnswer' | 'AppResultAnswer';
    value: Uint8Array;
}>;
export declare class ConflictClass extends Error {
    constructor();
}
/** Resume with the original operation, including when either reply was lost.
 * The authenticated operator must reject on refusal, conflict or uncertainty. */
export declare function callApp(journal: AppJournal, operator: AppOperator, operation: Uint8Array, intent: AppIntent): Promise<Uint8Array>;
