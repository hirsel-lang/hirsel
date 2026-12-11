import { patchMemory, readInstallationRows, runMemoryInstallation, type Installation, type InstallationRows, type InstallationScope, type Lease, type QueueEdits, type Storage, type StreamEdits } from './persistence.js';
export declare class MemoryStorage implements Storage {
    readonly version = 8;
    private installation;
    private readonly locks;
    private readonly images;
    private index;
    private rows?;
    private deliveryCount;
    private deliveryNext;
    private readonly fastCell;
    [runMemoryInstallation]<T>(work: () => T | Promise<T>): {
        value: T | Promise<T>;
    } | undefined;
    lock(name: string, wait: boolean): Promise<Lease | null>;
    read(): Promise<Installation | null>;
    write(state: Installation): Promise<void>;
    [readInstallationRows](scope: InstallationScope): InstallationRows | undefined;
    patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean>;
    [patchMemory](scope: InstallationScope, streams: StreamEdits, queue: QueueEdits, shareRequest: boolean): boolean | undefined;
    private commitPatch;
    private setRow;
    image(key: string): Promise<Uint8Array | null>;
    putImage(key: string, snapshot: Uint8Array, bytesMax: number): Promise<void>;
    clearImages(): Promise<void>;
}
