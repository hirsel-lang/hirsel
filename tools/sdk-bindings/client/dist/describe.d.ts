import { type Codec } from './protocol/codec.js';
import type { Want } from './protocol/frame.js';
import type { EntryKind, Identity } from './client-api.js';
import type { SlotDescriptor } from './local-domain.js';
export interface DescribeSchema extends Codec<unknown> {
    readonly root: unknown[];
    readonly definitions: unknown[];
    readonly key: boolean;
}
export interface DescribeSlot extends SlotDescriptor {
    readonly key: DescribeSchema;
    readonly keyJson: DescribeSchema;
    readonly row: DescribeSchema;
}
export type DescribeRetention = {
    readonly tag: 'Volatile';
} | {
    readonly tag: 'Cached';
} | {
    readonly tag: 'Pinnable';
    readonly maxBytes: bigint;
};
interface Query {
    readonly slots: readonly DescribeSlot[];
    readonly retention: DescribeRetention;
}
type Binding = {
    readonly kind: 'compute' | 'granted' | 'transact';
} | Query & {
    readonly kind: 'query';
    readonly reads: {
        tag: 'Primary';
    } | {
        tag: 'Follower';
        value: bigint;
    };
} | Query & {
    readonly kind: 'event';
    readonly payload: DescribeSchema;
} | Query & {
    readonly kind: 'room';
    readonly room: {
        state: DescribeSchema;
        message: DescribeSchema;
        peers: number;
        spokes: number;
        stateMax: number;
        messageMax: number;
    };
};
export type DescribeEntry = Binding & {
    readonly index: number;
    readonly module: readonly string[];
    readonly name: string;
    readonly key: string;
    readonly want: Want;
    readonly replyMax: bigint;
    readonly revision: Uint8Array;
    readonly args: DescribeSchema;
    readonly result: DescribeSchema;
};
export interface DescribeHttpBinding {
    readonly op: string;
    readonly method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
    readonly path: string;
    readonly entry: Uint8Array;
    readonly fields: readonly {
        name: string;
        source: 'path' | 'query' | 'body' | 'form';
    }[];
    readonly mode: 'read' | 'subscribe' | 'stream' | 'keyed';
    readonly okStatus: number;
    readonly errorStatus: number;
    readonly bodyMax: bigint;
    readonly argMax: bigint;
    readonly deadlineMs: bigint;
    readonly steps: bigint;
    readonly defaults: readonly {
        definition: bigint;
        field: string;
        payload: Uint8Array;
    }[];
}
export interface DescribeHook {
    readonly role: 'connect' | 'disconnect';
    readonly identity: Uint8Array;
    readonly revision: Uint8Array;
    readonly byteLimit: bigint;
    readonly stepLimit: bigint;
}
export interface DescribeHostEntry {
    readonly name: string;
    readonly key: Uint8Array;
    readonly args: Uint8Array;
    readonly result: Uint8Array;
    readonly bytesMax: bigint;
    readonly steps: bigint;
    readonly replyMax: bigint;
    readonly revision: Uint8Array;
}
export interface Describe {
    readonly identity: Identity;
    readonly revision: Uint8Array;
    readonly wants: Want[];
    readonly kinds: readonly EntryKind[];
    readonly stubs: readonly DescribeEntry[];
    readonly tables: readonly {
        name: string;
        id: number;
        owner: number;
        kind: 'table' | 'index' | 'cell' | 'log' | 'blobs' | 'seqtable';
    }[];
    readonly bindings: readonly DescribeHttpBinding[];
    readonly hooks: readonly DescribeHook[];
    readonly hostEntries: readonly DescribeHostEntry[];
    readonly sizing?: Uint8Array;
}
/** Decode one complete Describe v14. The returned identity, wants, kinds and stubs fit Client.open. */
export declare function decodeDescribe(bytes: Uint8Array): Describe;
export {};
