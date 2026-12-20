// Empties a reused scratch array in place. Unlike `length = 0`, which drops the
// backing store, popping keeps it, so refilling the array does not reallocate it.
export function empty(list: unknown[]): void { while (list.length !== 0) list.pop(); }

type TableKey = bigint | string;
const shrinkFloor = 4096;
const hashKey = (key: TableKey): number => {
  if (typeof key === 'bigint') {
    const n = Number(key);
    return Math.imul(Number.isSafeInteger(n) ? n : Number(BigInt.asUintN(32, key)), 0x9e3779b1) >>> 2;
  }
  let h = 0x811c9dc5;
  for (let i = 0; i < key.length; i++) h = Math.imul(h ^ key.charCodeAt(i), 0x01000193);
  return Math.imul(h, 0x9e3779b1) >>> 2;
};

// An insertion-ordered Map for churning keys. A long-lived Map's superseded tables stay linked
// to its new ones and keep their copied values alive through minor GCs; this table reuses its arrays.
export class KeyTable<V> {
  private keys: (TableKey | undefined)[] = new Array(16);
  private items: (V | undefined)[] = new Array(16);
  private hashes = new Int32Array(16);
  private head = 0;
  private span = 0;
  private count = 0;
  private index = new Int32Array(16);
  private shift = 26;

  get size(): number { return this.count; }
  has(key: TableKey): boolean { return this.count !== 0 && this.find(key, hashKey(key)) >= 0; }
  get(key: TableKey, offset = 0): V | undefined {
    if (this.count === 0) return undefined;
    // A reply run often follows insertion order. Holes or reordering just miss the hint.
    const expected = (this.head + offset) & (this.keys.length - 1);
    if (this.keys[expected] === key) return this.items[expected];
    const at = this.find(key, hashKey(key));
    return at < 0 ? undefined : this.items[this.index[at] - 1];
  }
  set(key: TableKey, value: V): void {
    const hash = hashKey(key), at = this.find(key, hash);
    if (at >= 0) { this.items[this.index[at] - 1] = value; return; }
    const capacity = this.index.length;
    if (2 * this.count >= capacity || this.span === capacity || (capacity > shrinkFloor && 8 * this.count < capacity)) {
      let size = 2 * this.count >= capacity ? 2 * capacity : capacity;
      while (size > shrinkFloor && 8 * this.count < size) size /= 2;
      this.resize(size);
      this.append(key, value, hash, ~this.find(key, hash));
    } else this.append(key, value, hash, ~at);
  }
  private append(key: TableKey, value: V, hash: number, at: number): void {
    const entry = (this.head + this.span++) & (this.index.length - 1);
    this.keys[entry] = key;
    this.items[entry] = value;
    this.hashes[entry] = hash;
    this.index[at] = entry + 1;
    this.count++;
  }
  delete(key: TableKey): boolean {
    if (this.count === 0) return false;
    const at = this.find(key, this.keys[this.head] === key ? this.hashes[this.head] : hashKey(key));
    if (at < 0) return false;
    this.removeAt(at);
    return true;
  }
  take(key: TableKey, keep?: (value: V) => boolean): V | undefined {
    if (this.count === 0) return;
    const at = this.find(key, this.keys[this.head] === key ? this.hashes[this.head] : hashKey(key));
    if (at < 0) return;
    const value = this.items[this.index[at] - 1]!;
    if (keep?.(value)) return;
    this.removeAt(at);
    return value;
  }
  private removeAt(at: number): void {
    const entry = this.index[at] - 1;
    this.keys[entry] = this.items[entry] = undefined;
    this.count--;
    const index = this.index, mask = index.length - 1;
    if (entry === this.head) {
      do {
        this.head = (this.head + 1) & mask;
        this.span--;
      } while (this.span && this.keys[this.head] === undefined);
    }
    let hole = at;
    for (let next = (at + 1) & mask; index[next] !== 0; next = (next + 1) & mask) {
      const home = this.hashes[index[next] - 1] >>> this.shift;
      if (((next - home) & mask) >= ((next - hole) & mask)) { index[hole] = index[next]; hole = next; }
    }
    index[hole] = 0;
  }
  clear(): void {
    this.head = this.span = this.count = 0;
    this.resize(16);
  }
  snapshotEntries(): Array<readonly [TableKey, V]> {
    const out: Array<readonly [TableKey, V]> = [];
    for (let offset = 0; offset < this.span; offset++) {
      const i = (this.head + offset) & (this.index.length - 1), key = this.keys[i];
      if (key !== undefined) out.push([key, this.items[i]!]);
    }
    return out;
  }
  *values(): Generator<V> {
    for (let offset = 0; offset < this.span; offset++) {
      const i = (this.head + offset) & (this.index.length - 1);
      if (this.keys[i] !== undefined) yield this.items[i]!;
    }
  }

  private find(key: TableKey, hash: number): number {
    const index = this.index, mask = index.length - 1;
    for (let at = hash >>> this.shift; ; at = (at + 1) & mask) {
      const entry = index[at];
      if (entry === 0) return ~at;
      if (this.hashes[entry - 1] === hash && this.keys[entry - 1] === key) return at;
    }
  }
  // FIFO replies free the front of the ring. Only holes behind a delayed
  // reply can fill it before the index itself needs to grow.
  private resize(capacity: number): void {
    const {keys, items, hashes, head, span} = this;
    this.keys = new Array(capacity);
    this.items = new Array(capacity);
    this.hashes = new Int32Array(capacity);
    this.index = new Int32Array(capacity);
    this.shift = 30 - Math.log2(capacity);
    this.count = this.head = this.span = 0;
    for (let offset = 0; offset < span; offset++) {
      const i = (head + offset) & (keys.length - 1), key = keys[i];
      if (key !== undefined) this.append(key, items[i]!, hashes[i], ~this.find(key, hashes[i]));
    }
  }
}

// Items carry their slot so abort and settlement can remove any item in O(1).
export interface Slotted { slotIndex?: number }

export class Fifo<T extends Slotted> {
  private slots: (T | undefined)[] = new Array(8);
  private head = 0;
  private span = 0;
  private count = 0;

  get first(): T | undefined { return this.slots[this.head]; }
  get size(): number { return this.count; }

  add(item: T): void {
    if (this.span === this.slots.length) {
      const capacity = this.count * 2 > this.slots.length ? this.slots.length * 2 : this.slots.length;
      const slots = new Array<T | undefined>(capacity);
      let index = 0;
      for (const row of this) { row.slotIndex = index; slots[index++] = row; }
      this.slots = slots;
      this.head = 0;
      this.span = index;
    }
    const index = (this.head + this.span++) & (this.slots.length - 1);
    this.slots[index] = item;
    item.slotIndex = index;
    this.count++;
  }
  delete(item: T): boolean {
    const index = item.slotIndex;
    if (index === undefined || this.slots[index] !== item) return false;
    this.slots[index] = undefined;
    item.slotIndex = undefined;
    if (--this.count === 0) { this.span = 0; return true; }
    if (index === this.head) {
      do {
        this.head = (this.head + 1) & (this.slots.length - 1);
        this.span--;
      } while (this.span && !this.first);
    }
    return true;
  }
  clear(): void {
    for (const row of this) row.slotIndex = undefined;
    this.slots.fill(undefined);
    this.count = this.head = this.span = 0;
  }
  appendTo(out: T[]): void {
    for (let offset = 0; offset < this.span; offset++) {
      const row = this.slots[(this.head + offset) & (this.slots.length - 1)];
      if (row) out.push(row);
    }
  }
  *[Symbol.iterator](): IterableIterator<T> {
    for (let offset = 0; offset < this.span; offset++) {
      const row = this.slots[(this.head + offset) & (this.slots.length - 1)];
      if (row) yield row;
    }
  }

  next(previous?: T): T | undefined {
    const index = previous?.slotIndex;
    if (index === undefined || this.slots[index] !== previous) return this.first;
    const start = ((index - this.head) & (this.slots.length - 1)) + 1;
    for (let offset = start; offset < this.span; offset++) {
      const row = this.slots[(this.head + offset) & (this.slots.length - 1)];
      if (row) return row;
    }
  }
}
