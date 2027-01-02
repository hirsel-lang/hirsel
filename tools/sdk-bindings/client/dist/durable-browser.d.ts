import { type Storage, type Installation, type InstallationScope, type Lease, type QueueEdits, type StreamEdits } from './persistence.js';
import { type KeptDriver, type OfflinePolicy } from './kept.js';
import type { Caller } from './persistence.js';
export declare const BROWSER_STORAGE_VERSION = 4;
export declare function eraseBrowserStorage(name?: string): Promise<void>;
export declare class BrowserStorage implements Storage {
    private name;
    readonly version = 8;
    readonly durability: "crash";
    private db?;
    private persisted?;
    readonly kept?: BrowserKept;
    constructor(name?: string, options?: {
        codeBytesMax?: number;
    });
    lock(name: string, wait: boolean): Promise<Lease | null>;
    private database;
    read(): Promise<Installation | null>;
    write(state: Installation): Promise<void>;
    patch(scope: InstallationScope, streams: StreamEdits, intents: QueueEdits): Promise<boolean>;
    image(key: string): Promise<Uint8Array | null>;
    putImage(key: string, snapshot: Uint8Array, bytesMax: number): Promise<void>;
    clearImages(): Promise<void>;
    close(): void;
}
export declare class BrowserKept implements KeptDriver {
    private readonly db;
    readonly codeBytesMax: number;
    private sizesReady;
    constructor(db: () => Promise<IDBDatabase>, codeBytesMax: number);
    /** @internal */
    resetSizes(): void;
    /** @internal Ensures the byte-size metadata index exists in `kept-policy` without loading blobs on fresh DBs. */
    ensureSizes(): Promise<void>;
    header(key: string): Promise<Uint8Array | null>;
    headers(): Promise<Array<[string, Uint8Array]>>;
    swap(key: string, expect: Uint8Array | null, next: Uint8Array | null): Promise<boolean>;
    private put;
    private get;
    private has;
    private sizes;
    private delete;
    putContent(digest: Uint8Array, bytes: Uint8Array): Promise<void>;
    content(digest: Uint8Array): Promise<Uint8Array | null>;
    hasContent(digest: Uint8Array): Promise<boolean>;
    contents(): Promise<Map<string, number>>;
    deleteContent(digest: string): Promise<void>;
    putCode(digest: Uint8Array, bytes: Uint8Array): Promise<void>;
    code(digest: Uint8Array): Promise<Uint8Array | null>;
    hasCode(digest: Uint8Array): Promise<boolean>;
    codes(): Promise<Map<string, number>>;
    deleteCode(digest: string): Promise<void>;
    evictOrdinary(keep: number): Promise<void>;
    policy(caller: Caller): Promise<OfflinePolicy>;
    setPolicy(caller: Caller, policy: OfflinePolicy): Promise<void>;
}
