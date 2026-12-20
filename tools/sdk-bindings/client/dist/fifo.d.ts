export declare function empty(list: unknown[]): void;
type TableKey = bigint | string;
export declare class KeyTable<V> {
    private keys;
    private items;
    private hashes;
    private head;
    private span;
    private count;
    private index;
    private shift;
    get size(): number;
    has(key: TableKey): boolean;
    get(key: TableKey, offset?: number): V | undefined;
    set(key: TableKey, value: V): void;
    private append;
    delete(key: TableKey): boolean;
    take(key: TableKey, keep?: (value: V) => boolean): V | undefined;
    private removeAt;
    clear(): void;
    snapshotEntries(): Array<readonly [TableKey, V]>;
    values(): Generator<V>;
    private find;
    private resize;
}
export interface Slotted {
    slotIndex?: number;
}
export declare class Fifo<T extends Slotted> {
    private slots;
    private head;
    private span;
    private count;
    get first(): T | undefined;
    get size(): number;
    add(item: T): void;
    delete(item: T): boolean;
    clear(): void;
    appendTo(out: T[]): void;
    [Symbol.iterator](): IterableIterator<T>;
    next(previous?: T): T | undefined;
}
export {};
