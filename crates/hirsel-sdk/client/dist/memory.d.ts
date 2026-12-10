import { patchMemory, runMemoryInstallation, type Installation, type InstallationScope, type Lease, type QueueEdits, type Storage, type StreamEdits } from './persistence.js';
export declare class MemoryStorage implements Storage {
    readonly version = 7;
    private installation;
    private readonly locks;
    private readonly images;
    private index;
    private readonly fastCell;
    [runMemoryInstallation]<T>(work: () => T | Promise<T>): Promise<T> | undefined;
    private runOwned;
    lock(name: string, wait: boolean): Promise<Lease | null>;
    read(): Promise<Installation | null>;
    write(state: Installation): Promise<void>;
    patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean>;
    [patchMemory](scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): boolean | undefined;
    private commitPatch;
    image(key: string): Promise<Uint8Array | null>;
    putImage(key: string, snapshot: Uint8Array, bytesMax: number): Promise<void>;
    clearImages(): Promise<void>;
}
