export interface Slotted {
    slotIndex?: number;
}
export declare class Fifo<T extends Slotted> {
    private slots;
    private head;
    private span;
    private count;
    get first(): T | undefined;
    add(item: T): void;
    delete(item: T): boolean;
    clear(): void;
    appendTo(out: T[]): void;
    [Symbol.iterator](): IterableIterator<T>;
}
