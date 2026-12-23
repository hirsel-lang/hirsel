import {empty, Fifo, KeyTable} from './fifo.js';
import {Deadlines} from './deadlines.js';
import {defaultClock, type Clock} from './browser.js';
import {ClientError} from './client-api.js';
import type {KernelEvent, Transition} from './kernel.js';
import {deadlineRefused, unrecovered, type Binding, type Lane, type QueuedCall, type Waiter} from './lanes.js';
import type {Outcome} from './outcome.js';
import {memoryLedger, queueKey, queueLock, randomGeneration, sameCaller, type Caller, type Installation, type InstallationRows, type InstallationScope, type MemoryLedger,
  type Lease, type MemorySlot, type OwedDelivery, type QueueHeader, type QueueEdits, type RetainedOutcome, type Storage, type Stored, type StreamEdits, type StreamRecord} from './persistence.js';
import {callsMax, type OrderedFrameScratch} from './credit.js';
import type {Frame, SettledCursor, StoreId, Want} from './protocol/frame.js';
import type {FateOutcome, IntentPhase, PendingIntent} from './protocol/step.js';
import type {Fate} from './publication.js';
import {intentBytes} from './publication-driver.js';

// One stored intent this client holds, waiting, dispatched or retained.
export interface Item {
  record: Stored; readonly key: string; readonly queue: Queue; readonly call: QueuedCall; readonly once: boolean;
  // The submission write has committed. Nothing is dispatched before it.
  slotIndex?: number; inFlight?: bigint; durable: boolean; withdrawn?: true; issueWhenStored?: true;
  // The lane whose stream position the intent is bound to, or the LocalItem id of its one send.
  lane?: Lane; local?: bigint;
  // Direct slot handle in un-overridden MemoryStorage.
  memorySlot?: MemorySlot;
}
class QueueItem implements Item {
  private keyCache?: string;
  slotIndex?: number;
  inFlight?: bigint;
  withdrawn?: true;
  lane?: Lane;
  local?: bigint;
  memorySlot?: MemorySlot;
  constructor(public record: Stored, readonly queue: Queue, readonly call: QueuedCall, public durable: boolean, readonly once: boolean, key?: string) {
    if (key !== undefined) this.keyCache = key;
  }
  get key(): string { return this.keyCache ??= queueKey(this.record.queue, this.record.order); }
}

export interface Claim {
  queue: Queue; record: StreamRecord & {ordered: QueueHeader}; owned: boolean;
  authLedger?: MemoryLedger; authEpoch: number; authCaller?: Caller | null; authHistory?: StoreId; authBranch: number;
  handle?: bigint; blocked?: boolean; cursor?: bigint; reported?: bigint; retired?: boolean; unconfirmed?: bigint;
  issueStamp: number; issueAllocated?: bigint;
  replyStamp: number; replyThrough?: bigint;
  // The last item of the contiguous issued prefix. A retry reopens a hole.
  dispatched?: Item;
  onceInFlight?: Item;
}
export interface Issued {id: bigint; claim: Claim; item: Item; position: bigint; bytes: bigint; bytesNum?: number; once: boolean; seenStamp: number}
export interface ReplySettlement { claim: Claim; item: Item; outcome: OwedDelivery['outcome']; version?: bigint; group?: number }
export interface AdjacentRow extends ReplySettlement {send: Issued}

const callsMask = callsMax - 1;

// A partial reply can retire the front of a batch before more sends arrive.
// Keep the suffix in issue order. Only reordering or overflow needs an index.
export class OrderedSends {
  private readonly indexed = new KeyTable<Issued>();
  private readonly run = new Array<Issued | undefined>(callsMax);
  private head = 0;
  private count = 0;
  private readonly pool: Issued[] = [];
  private byteCount = 0;
  private bigBytes = 0n;

  get bytes(): bigint { return this.bigBytes ? this.bigBytes + BigInt(this.byteCount) : BigInt(this.byteCount); }
  get size(): number { return this.count || this.indexed.size; }
  *values(): IterableIterator<Issued> {
    if (!this.count) return yield* this.indexed.values();
    for (let i = 0; i < this.count; i++) yield this.run[(this.head + i) & callsMask]!;
  }
  clear(): void {
    for (const {item} of this.values()) item.inFlight = undefined;
    this.run.fill(undefined);
    this.head = this.count = 0;
    this.indexed.clear();
    this.byteCount = 0;
    this.bigBytes = 0n;
  }
  add(issued: Issued, charge?: bigint | number): void {
    if (charge === undefined) {
      const n = issued.bytesNum;
      if (n !== undefined) {
        if (this.byteCount <= Number.MAX_SAFE_INTEGER - n) this.byteCount += n;
        else { this.bigBytes += BigInt(this.byteCount) + BigInt(n); this.byteCount = 0; }
      } else if (issued.bytes) this.bigBytes += issued.bytes;
    } else if (typeof charge === 'number') {
      if (charge) {
        if (this.byteCount <= Number.MAX_SAFE_INTEGER - charge) this.byteCount += charge;
        else { this.bigBytes += BigInt(this.byteCount) + BigInt(charge); this.byteCount = 0; }
      }
    } else if (charge) this.bigBytes += charge;
    issued.item.inFlight = issued.id;
    if (this.indexed.size === 0 && this.count < callsMax) {
      this.run[(this.head + this.count++) & callsMask] = issued;
    } else {
      if (this.count) this.indexRun();
      this.indexed.set(issued.id, issued);
    }
  }
  private indexRun(): void {
    for (const issued of this.values()) this.indexed.set(issued.id, issued);
    this.run.fill(undefined);
    this.head = this.count = 0;
  }
  get(id: bigint, offset = 0): Issued | undefined {
    if (this.count) {
      const issued = this.run[(this.head + offset) & callsMask];
      if (issued?.id === id) return issued;
      this.indexRun();
    }
    return this.indexed.get(id, offset);
  }
  take(id: bigint, claim: Claim, item: Item, position: bigint, bytes: number, once: boolean): Issued {
    const slot = this.pool.pop();
    if (!slot) return {id, claim, item, position, bytes: BigInt(bytes), bytesNum: bytes, once, seenStamp: 0};
    slot.id = id; slot.claim = claim; slot.item = item; slot.position = position; slot.once = once; slot.seenStamp = 0;
    if (slot.bytesNum !== bytes) { slot.bytesNum = bytes; slot.bytes = BigInt(bytes); }
    return slot;
  }

  recycle(issued: Issued): void {
    if (this.pool.length >= callsMax) return;
    issued.id = issued.position = 0n;
    issued.claim = undefined as unknown as Claim;
    issued.item = undefined as unknown as Item;
    this.pool.push(issued);
  }

  // Successful offset lookups prove a prefix unless a mismatch built the
  // index. Retire only after the caller has committed all distinct replies.
  retireRun(count: number, release?: (issued: Issued) => void): boolean {
    if (!count || count > this.count) return false;
    let head = this.head;
    const partial = count < this.count;
    if (!partial) { this.byteCount = 0; this.bigBytes = 0n; }
    for (let i = 0; i < count; i++) {
      const row = this.run[head]!;
      if (partial) {
        if (row.bytesNum !== undefined) this.byteCount -= row.bytesNum;
        else this.bigBytes -= row.bytes;
      }
      this.run[head] = undefined;
      head = (head + 1) & callsMask;
      release?.(row);
    }
    this.count -= count;
    this.head = this.count ? head : 0;
    return true;
  }
  delete(issued: Issued): void {
    if (this.run[this.head] === issued) {
      this.run[this.head] = undefined;
      this.head = --this.count ? (this.head + 1) & callsMask : 0;
      if (!this.count) { this.byteCount = 0; this.bigBytes = 0n; }
      else if (issued.bytesNum !== undefined) this.byteCount -= issued.bytesNum;
      else this.bigBytes -= issued.bytes;
    } else {
      if (this.count) this.indexRun();
      this.indexed.delete(issued.id);
      if (this.indexed.size === 0) { this.byteCount = 0; this.bigBytes = 0n; }
      else if (issued.bytesNum !== undefined) this.byteCount -= issued.bytesNum;
      else this.bigBytes -= issued.bytes;
    }
  }
}

// A replacement claim can still have a head in flight under the previous claim.
export function idle(claim: Claim): boolean {
  const {items} = claim.queue, first = items.first;
  return first !== undefined && first.inFlight !== undefined &&
    (items.size === 1 || (claim.dispatched === undefined && first.once));
}

// A queue this client owns or has adopted (CLIENT-SPEC §6 "Queues"). `items` are its unsettled
// intents in order. `lane` is the stream it keeps while it holds one.
export interface Queue { readonly token: bigint; stream?: string; bytes?: Uint8Array; lease?: Lease; readonly items: Fifo<Item>; records: number; width: number; ownKey?: string; lane?: Lane; heldIndex?: number; claim?: Claim }
export interface Settlement { readonly edits: QueueEdits; applied(): void }
export interface Adopted { readonly edits: QueueEdits; readonly restore: PendingIntent[]; readonly fates: Fate[] }

export interface OrderedHost {
  readonly queues: Queues;
  readonly managed: boolean;
  canResume(): boolean;
  caller(): Caller | null; now(): bigint; clock(): number; deadline(): number; current(): boolean;
  gone(slot: number): boolean; shareRequest(): boolean; pump(): void; releaseLedger(): void;
  transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>;
  rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>;
  acquireLedger(): MemoryLedger | Promise<undefined> | undefined;
  save(state: Installation): Promise<void>;
  patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
  send(frame: Frame): void;
  sendOrdered?: (scratch: OrderedFrameScratch, count: number, cursorCount: number) => void;
  sendOrderedOne?: (handle: bigint, epoch: bigint, key: Uint8Array, position: bigint, slot: number,
    deadline: number, arg: Uint8Array, once: boolean, cursors: readonly SettledCursor[], cursorCount: number) => void;
  retry(ms: number, fn: () => void): void; fail(): Promise<void>; fence(): Promise<void>;
  capacity(stream: string, p: bigint, request: bigint, reply: bigint): void;
  recovered(items: readonly Item[]): boolean; resubscribe(): Promise<void>;
  undecided(queue: bigint): void;
}

interface Host {
  readonly storage: Storage; readonly scope: InstallationScope; readonly clock: Clock; readonly ageMs: number;
  caller(): Caller | null;
  managedScope(): string | undefined;
  bindingFor(want: Want): Binding | undefined;
  returnedError?: (want: Want, bytes: Uint8Array) => boolean;
  // Runs under the installation lock.
  locked<T>(fn: () => T | Promise<T>): T | Promise<T>;
  // One atomic write. False when the installation was fenced.
  patch(streams: StreamEdits, queue: QueueEdits): true | Promise<boolean>;
  admitMemory(records: readonly Stored[], slots: (MemorySlot | undefined)[], count?: number): true | undefined;
  admitMemoryLocked(records: readonly Stored[], slots: (MemorySlot | undefined)[], count: number): true | undefined;
  admitMemoryOneLocked(record: Stored): MemorySlot | undefined;
  noteSent?(intent: bigint, position: bigint, row?: PendingIntent): void;
  notePreparing?(intent: bigint, row?: PendingIntent): void;
  reduce(event: KernelEvent): Transition;
  record(delivery: {fate: Fate; call?: Waiter}): void;
  recordOrdered(call: Waiter, intent: bigint, outcome: Outcome<Uint8Array>, deliveryVersion: bigint, position?: bigint): void;
  // A waiting intent left the queue with no Fate.
  withdrawn(): void;
  enqueue(fn: () => void | Promise<void>): Promise<void>;
  enqueueVoid(fn: () => void | Promise<void>): void;
  // No host operation that a submission write must follow is queued or running.
  idle(): boolean;
  // The own deadline of a dispatched, unsettled intent passed.
  expired(item: Item): Promise<void>;
  timeout(call: QueuedCall): Promise<void>;
  pump(): void;
  issue(): void;
  leaseLost(): Promise<void>;
}

const silent = () => {};
const storedNow = Promise.resolve();
const unknown: {tag: 'LocallyUnknown'} = {tag: 'LocallyUnknown'};
const refusal = (value: string): RetainedOutcome => ({tag: 'LocalRefusal', value});

function incompatibleQuota(outcome?: RetainedOutcome): boolean {
  if (outcome?.tag !== 'Refused' || outcome.value.tag !== 'RoomMembershipQuota') return false;
  const payload = outcome.value.value;
  return !payload || !Object.hasOwn(payload, 'limit') || !Number.isInteger(payload.limit)
    || payload.limit < 0 || payload.limit > 0xffffffff;
}

function heldForSchema(record: Stored): boolean {
  const outcome = record.retained?.outcome;
  return outcome?.tag === 'LocalRefusal' && outcome.value === 'SavedRefusalSchema';
}

function fateOutcome(retained: NonNullable<Stored['retained']>): FateOutcome {
  const {outcome, deliveryVersion} = retained;
  return outcome.tag === 'LocallyUnknown' ? {tag: 'LocallyUnknown'}
    : outcome.tag === 'LocalRefusal' ? {tag: 'LocalRefusal', value: outcome.value}
    : deliveryVersion !== undefined ? {tag: 'Runner', values: [outcome, deliveryVersion]}
    : {tag: 'LocalRefusal', value: outcome.tag};
}
// A local refusal reads as the wire refusal nearest to it, and `localRefusal` names it.
function fateOf(record: Stored): Fate {
  const {outcome, deliveryVersion} = record.retained!;
  if (outcome.tag !== 'LocalRefusal') return {intent: record.intent, outcome, ...(deliveryVersion !== undefined && {deliveryVersion})};
  const visible: Outcome<Uint8Array> = outcome.value === 'Deadline' || outcome.value === 'QueueAge' ? deadlineRefused
    : {tag: 'Refused', value: {tag: outcome.value === 'NoEntry' ? 'NoEntry' : 'Overloaded'}};
  return {intent: record.intent, outcome: visible, localRefusal: outcome.value};
}

export class Queues {
  private readonly own = new Map<string, Queue>();
  private readonly held = new Set<Queue>();
  private readonly heldList: Queue[] = [];
  private readonly scan: number[] = [];
  private active = 0;
  private defaultQueue?: Queue;
  private readonly byKey = new Map<string, Item>();
  // Stored calls use their free FIFO slot for submission order across queues.
  private readonly intents = new Fifo<QueuedCall>();
  private readonly retained = new Map<bigint, Item>();
  private readonly scratchActive: Item[] = [];
  private readonly scratchRecords: Stored[] = [];
  private readonly scratchSlots: (MemorySlot | undefined)[] = [];
  private readonly storeQueues: (Queue | undefined)[] = [];
  private readonly storeItems: (Item[] | undefined)[] = [];
  private storeHead = 0;
  private storeTail = 0;
  private spareItems?: Item[];
  private submitQueue?: Queue;
  private submitItems?: Item[];
  private submitReceipt?: Promise<void>;
  private readonly isDefaultClock: boolean;
  private readonly memoryRows: boolean;
  readonly deadlines: Deadlines;

  constructor(private readonly host: Host) {
    this.isDefaultClock = host.clock === defaultClock;
    this.memoryRows = memoryLedger in host.storage;
    this.deadlines = new Deadlines(host.clock, () => { host.enqueueVoid(() => this.sweep()); });
  }

  private addHeld(queue: Queue): void {
    if (!this.held.has(queue)) {
      this.held.add(queue);
      queue.heldIndex = this.heldList.length;
      this.heldList.push(queue);
      this.updateScan(queue);
      this.active += queue.width;
    }
  }

  private removeHeld(queue: Queue): void {
    if (this.held.delete(queue)) {
      this.active -= queue.width;
      const idx = queue.heldIndex!, last = this.heldList.pop()!;
      queue.heldIndex = undefined;
      const end = this.heldList.length;
      if ((end & 31) === 0) this.scan.pop();
      else this.scan[end >>> 5] &= ~(1 << end);
      if (idx < end) {
        this.heldList[idx] = last;
        last.heldIndex = idx;
        this.updateScan(last);
      }
    }
  }

  // One bit per held queue in dispatch order. An outstanding once send blocks even new arrivals.
  updateScan(queue: Queue): void {
    const index = queue.heldIndex;
    if (index === undefined) return;
    if (queue.claim?.onceInFlight) this.scan[index >>> 5] &= ~(1 << index);
    else this.scan[index >>> 5] |= 1 << index;
  }
  get allBusy(): boolean {
    for (let i = 0; i < this.scan.length; i++) if (this.scan[i]) return false;
    return true;
  }
  collectDispatch(queues: Queue[], needsClaim: Queue[]): Item[] | undefined {
    let owed: Item[] | undefined;
    const words = this.scan, owned = this.heldList;
    for (let w = 0; w < words.length; w++) {
      for (let bits = words[w]; bits; bits &= bits - 1) {
        const queue = owned[w * 32 + 31 - Math.clz32(bits & -bits)], claim = queue.claim;
        const first = queue.items.first;
        if (first?.durable && !(claim && !claim.retired && idle(claim))) {
          queues.push(queue);
          if (!claim || claim.retired) needsClaim.push(queue);
        }
        if (first?.record.delivery) { owed ??= []; for (const item of queue.items) { if (!item.record.delivery) break; owed.push(item); } }
      }
    }
    return owed;
  }
  owned(): readonly Queue[] { return this.heldList; }

  // Numbered queues pipeline durable calls. A once-only head blocks successors until Fate publication.
  get width(): number { return this.active; }

  private tally(queue: Queue): void {
    const head = queue.items.first;
    const width = head?.durable ? (head.once ? 1 : queue.items.size) : 0;
    if (queue.heldIndex !== undefined) this.active += width - queue.width;
    queue.width = width;
  }

  // The queue the host names `key`, minted at its first intent, with its token bytes.
  queueFor(key: string): Queue & {bytes: Uint8Array} {
    let queue: Queue | undefined;
    if (key === '') {
      queue = this.defaultQueue;
      if (!queue) {
        queue = {token: randomGeneration(), items: new Fifo<Item>(), records: 0, width: 0, ownKey: ''};
        this.defaultQueue = queue;
        this.own.set('', queue);
        this.addHeld(queue);
      }
    } else {
      queue = this.own.get(key);
      if (!queue) {
        this.own.set(key, queue = {token: randomGeneration(), items: new Fifo<Item>(), records: 0, width: 0, ownKey: key});
        this.addHeld(queue);
      }
    }
    queue.bytes ??= intentBytes(queue.token);
    return queue as Queue & {bytes: Uint8Array};
  }

  private readonly drainStore = (): void | Promise<void> => {
    const i = this.storeHead++;
    const queue = this.storeQueues[i]!, items = this.storeItems[i]!;
    this.storeQueues[i] = undefined;
    this.storeItems[i] = undefined;
    if (this.storeHead === this.storeTail) this.storeHead = this.storeTail = 0;
    return this.store(queue, items);
  };

  private *allIntents(): IterableIterator<Item> {
    for (const call of this.intents) yield call.queueItem!;
  }

  // Stores an intent the kernel accepted. `stored` settles when its record is durable.
  submit(call: QueuedCall, queue: Queue, key: string, order: bigint, deadlineMs: number | undefined, signal: AbortSignal | undefined): Promise<void> {
    const at = this.isDefaultClock ? Date.now() : Math.max(0, Math.floor(this.host.clock.now()));
    // Memory dispatch fills these fields in place. Keep the row layout stable
    // through issue and settlement, and keep absent fields out of storage patches.
    const record: Stored = deadlineMs === undefined
      ? this.memoryRows
        ? {queue: queue.token, key, order, intent: call.intent, caller: this.host.caller(), want: call.want, args: call.args, at,
          position: undefined, sent: undefined, delivery: undefined}
        : {queue: queue.token, key, order, intent: call.intent, caller: this.host.caller(), want: call.want, args: call.args, at}
      : {queue: queue.token, key, order, intent: call.intent, caller: this.host.caller(), want: call.want, args: call.args, at, deadlineMs};
    const managedScope = this.host.managedScope();
    const once = call.binding ? call.binding.once : unrecovered(call.want);
    const item = new QueueItem(managedScope === undefined ? record : {...record, managedScope}, queue, call, false, once);
    call.queueItem = item;
    queue.records++;
    queue.items.add(item);
    if (queue.items.first !== item) this.tally(queue);
    this.intents.add(call);
    if (signal) this.watchAbort(item, signal);
    if (this.submitQueue === queue) {
      this.submitItems!.push(item);
      return this.submitReceipt!;
    }
    // With no host operation queued ahead of it (a queued write is one), an intent the memory ledger
    // admits now is durable at once, in the order a queued write would have given it.
    if (queue.lease && this.host.idle()) {
      let slot: MemorySlot | undefined;
      try {
        slot = this.host.admitMemoryOneLocked(item.record);
      } catch (error) {
        return this.enqueueFailure(item, error);
      }
      if (slot !== undefined) {
        item.memorySlot = slot;
        item.durable = true;
        // A successor already contributed to the width on insertion. Only
        // making the head durable can change it again.
        if (queue.items.first === item) this.tally(queue);
        this.schedule(item);
        const head = queue.items.first;
        if (head && this.waiting(head)) this.host.issue();
        return storedNow;
      }
    }
    const items = this.spareItems ?? [];
    this.spareItems = undefined;
    items[0] = item;
    const tail = this.storeTail++;
    this.storeQueues[tail] = queue;
    this.storeItems[tail] = items;
    const receipt = this.host.enqueue(this.drainStore);
    this.submitQueue = queue; this.submitItems = items; this.submitReceipt = receipt;
    return receipt;
  }

  private watchAbort(item: Item, signal: AbortSignal): void {
    const {call} = item, {resolve, reject} = call;
    const abort = () => { this.host.enqueueVoid(() => this.withdraw(item, signal.reason)); };
    signal.addEventListener('abort', abort, {once: true});
    call.resolve = outcome => { signal.removeEventListener('abort', abort); resolve.call(call, outcome); };
    call.reject = error => { signal.removeEventListener('abort', abort); reject(error); };
  }
  private enqueueFailure(item: Item, error: unknown): Promise<void> {
    return this.host.enqueue(() => this.failStore([item], error));
  }

  // A queued host operation is an ordering boundary between submission writes.
  sealSubmissions(): void { this.submitQueue = undefined; this.submitItems = undefined; this.submitReceipt = undefined; }

  private finishStore(queue: Queue, items: Item[], ok: boolean): void {
    if (!ok) this.failStore(items, new ClientError('Fenced'));
    let resume = false;
    for (let i = 0; i < items.length; i++) {
      const item = items[i];
      if (!item.withdrawn) {
        item.durable = true;
        if (item.issueWhenStored) resume = true;
        this.schedule(item);
      }
    }
    this.tally(queue);
    const head = queue.items.first;
    if (resume || head && this.waiting(head)) this.host.issue();
  }

  private failStore(items: Item[], error: unknown): never {
    for (let i = 0; i < items.length; i++) if (!items[i].durable) this.detach(items[i], error);
    throw error;
  }

  private writeItems(items: Item[]): true | Promise<boolean> {
    const active = this.scratchActive, records = this.scratchRecords, slots = this.scratchSlots;
    let count = 0;
    for (let i = 0; i < items.length; i++) {
      const item = items[i];
      if (!item.withdrawn) {
        active[count] = item;
        records[count] = item.record;
        slots[count] = undefined;
        count++;
      }
    }
    try {
      if (this.host.admitMemory(records, slots, count) === true) {
        for (let i = 0; i < count; i++) active[i].memorySlot = slots[i];
        return true;
      }
      const writes: Record<string, Stored> = Object.create(null);
      for (let i = 0; i < count; i++) {
        const item = active[i], record = records[i];
        if (this.memoryRows && record.deadlineMs === undefined) {
          const {position, sent, delivery, ...stored} = record;
          item.record = stored;
        }
        writes[item.key] = item.record;
      }
      return this.host.patch({}, writes);
    } finally {
      empty(active); empty(records); empty(slots);
    }
  }

  private store(queue: Queue, items: Item[]): void | Promise<void> {
    if (this.submitItems === items) this.sealSubmissions();
    if (items.length === 1) {
      const item = items[0];
      if (item.withdrawn) {
        empty(items);
        this.spareItems = items;
        return;
      }
      if (queue.lease) {
        let slot: MemorySlot | undefined;
        try {
          slot = this.host.admitMemoryOneLocked(item.record);
        } catch (error) {
          this.failStore(items, error);
        }
        if (slot !== undefined) {
          item.memorySlot = slot;
          this.finishStore(queue, items, true);
          empty(items);
          this.spareItems = items;
          return;
        }
      }
    } else {
      let count = 0;
      const active = this.scratchActive, records = this.scratchRecords, slots = this.scratchSlots;
      for (let i = 0; i < items.length; i++) {
        const item = items[i];
        if (!item.withdrawn) {
          active[count] = item;
          records[count] = item.record;
          slots[count] = undefined;
          count++;
        }
      }
      if (count === 0) {
        empty(items);
        this.spareItems = items;
        return;
      }
      if (queue.lease) {
        let admitted = false;
        try {
          if (this.host.admitMemoryLocked(records, slots, count) === true) {
            for (let i = 0; i < count; i++) active[i].memorySlot = slots[i];
            admitted = true;
          }
        } catch (error) {
          empty(active); empty(records); empty(slots);
          this.failStore(items, error);
        } finally {
          empty(active); empty(records); empty(slots);
        }
        if (admitted) {
          this.finishStore(queue, items, true);
          empty(items);
          this.spareItems = items;
          return;
        }
      } else {
        empty(active); empty(records); empty(slots);
      }
    }
    try {
      const committed = this.host.locked(() => queue.lease ? this.writeItems(items) : this.lease(queue).then(lease => {
        queue.lease = lease;
        return this.writeItems(items);
      }));
      if (committed === true) { this.finishStore(queue, items, true); return; }
      if (committed === false) { this.finishStore(queue, items, false); return; }
      return committed.then(ok => this.finishStore(queue, items, ok), error => this.failStore(items, error));
    } catch (error) { this.failStore(items, error); }
  }

  private async lease(queue: Queue): Promise<Lease> {
    const lease = await this.host.storage.lock(queueLock(this.host.scope, queue.token), false);
    if (!lease) throw new ClientError('StorageUnavailable');
    this.watch(queue, lease);
    return lease;
  }
  private watch(queue: Queue, lease: Lease): void {
    void lease.lost.then(() => { if (this.held.has(queue) && queue.lease === lease) {
      queue.lease = undefined;
      this.host.enqueueVoid(() => this.host.leaseLost());
    } });
  }

  // Takes the lease of every queue of the last bound Caller whose owner holds none. `leased`
  // names the streams this client holds: a queue bound to a stream held elsewhere has an owner.
  async adopt(state: Installation, leased: ReadonlySet<string>): Promise<Adopted> {
    const groups = new Map<bigint, Stored[]>(), bound = new Map<string, string>();
    for (const [name, {pending, retired}] of Object.entries(state.streams)) {
      if (pending?.queue && !retired) bound.set(pending.queue, name);
    }
    const scope = this.host.managedScope(), caller = this.host.caller();
    for (const record of Object.values(state.queue)) {
      if (record.managedScope !== scope || (record.caller !== null && !sameCaller(record.caller, caller))) continue;
      const group = groups.get(record.queue);
      if (group) group.push(record); else groups.set(record.queue, [record]);
    }
    const edits: Record<string, Stored> = {}, restore: PendingIntent[] = [], fates: Fate[] = [];
    for (const [token, records] of groups) {
      if ([...this.held].some(queue => queue.token === token)) continue;
      if (scope !== undefined && records.some(record => !this.host.bindingFor(record.want))) continue;
      if (records.some(record => { const stream = bound.get(queueKey(token, record.order)); return stream !== undefined && !leased.has(stream); })) continue;
      const lease = await this.host.storage.lock(queueLock(state, token), false);
      if (!lease) continue;
      const owed = records.find(record => record.delivery)?.delivery;
      const stream = owed?.stream ?? state.directory.find(name => state.streams[name]?.ordered?.token === token && !state.streams[name].retired);
      const queue: Queue = {token, stream, lease, items: new Fifo<Item>(), records: 0, width: 0};
      this.addHeld(queue);
      this.watch(queue, lease);
      records.sort((a, b) => a.order < b.order ? -1 : 1);
      for (let record of records) {
        const key = queueKey(token, record.order);
        if (incompatibleQuota(record.retained?.outcome) || incompatibleQuota(record.delivery?.outcome)) {
          // Keep the original in storage until the application acknowledges the intent.
          record = {...record, delivery: undefined, retained: {outcome: refusal('SavedRefusalSchema')}};
          fates.push(fateOf(record));
        } else if (record.caller === null && caller !== null) record = edits[key] = {...record, caller};
        const binding = this.host.bindingFor(record.want);
        const call: QueuedCall = {want: record.want, args: record.args, intent: record.intent, order: record.order,
          binding, queue: key, resolve: silent, reject: silent};
        const item = new QueueItem(record, queue, call, true, binding ? binding.once : unrecovered(record.want), key);
        call.queueItem = item;
        queue.records++;
        this.byKey.set(key, item);
        this.intents.add(call);
        if (record.retained) this.retained.set(record.intent, item);
        if (record.delivery || !record.retained) { queue.items.add(item); this.tally(queue); this.schedule(item); }
        const pending = state.streams[bound.get(key) ?? '']?.pending;
        restore.push(this.pendingIntent(item, record.position ?? pending?.p, record.position !== undefined || !!pending?.inflight));
      }
    }
    return {edits, restore, fates};
  }
  // A durable position is written at dispatch, so the intent it names may be on the wire already.
  private pendingIntent({record}: Item, p: bigint | undefined, dispatched: boolean): PendingIntent {
    const phase: IntentPhase = !record.delivery && record.retained ? {tag: 'Retained', value: fateOutcome(record.retained)}
      : p === undefined ? record.sent ? {tag: 'Preparing'} : {tag: 'Queued'} : dispatched || record.sent ? {tag: 'Sent', value: p} : {tag: 'Persisted', value: p};
    return {intent: intentBytes(record.intent), queue: intentBytes(record.queue), order: record.order, entry: record.want,
      arguments: record.args, phase};
  }
  get directDispatch(): boolean { return !!this.host.noteSent && !!this.host.notePreparing; }
  dispatchedOne(item: Item): void {
    const {noteSent, notePreparing} = this.host, {record} = item;
    if (noteSent && notePreparing && (record.position !== undefined || record.sent)) {
      if (record.position !== undefined) noteSent(record.intent, record.position, item.call.pendingRow);
      else notePreparing(record.intent, item.call.pendingRow);
      if (record.deadlineMs !== undefined) this.schedule(item);
      return;
    }
    this.dispatched([item], 1);
  }
  dispatched(items: readonly Item[], count = items.length): void {
    const {noteSent, notePreparing} = this.host;
    if (noteSent && notePreparing) {
      for (let i = 0; i < count; i++) {
        const item = items[i], {record} = item;
        if (record.position !== undefined) noteSent(record.intent, record.position, item.call.pendingRow);
        else if (record.sent) notePreparing(record.intent, item.call.pendingRow);
        if (record.deadlineMs !== undefined) this.schedule(item);
      }
      return;
    }
    const updates: Array<{intent: bigint; phase: IntentPhase}> = [];
    for (let i = 0; i < count; i++) {
      const {record} = items[i];
      if (record.position === undefined) { if (record.sent) updates.push({intent: record.intent, phase: {tag: 'Preparing'}}); }
      else updates.push({intent: record.intent, phase: {tag: 'Sent', value: record.position}});
    }
    this.host.reduce({tag: 'IntentPhases', updates});
    for (let i = 0; i < count; i++) if (items[i].record.deadlineMs !== undefined) this.schedule(items[i]);
  }
  // Attaches a recovered lane to the intent its position is bound to.
  attach(lane: Lane): boolean {
    const item = this.byKey.get(lane.record.pending?.queue ?? '');
    if (!item || item.record.retained) return false;
    item.lane = item.queue.lane = lane;
    lane.call = item.call;
    this.schedule(item);
    return true;
  }

  // The head of each queue that can be dispatched now.
  waitingCalls(calls?: Fifo<QueuedCall>): QueuedCall[] {
    const heads: QueuedCall[] = [];
    for (const {items} of this.held) {
      const head = items.first;
      if (head?.durable && !head.lane && head.local === undefined) heads.push(head.call);
    }
    calls?.appendTo(heads);
    return heads;
  }
  item(call: QueuedCall | Waiter | undefined): Item | undefined {
    const item = (call as QueuedCall | undefined)?.queueItem;
    return item?.call === call ? item : undefined;
  }
  selectLanes(calls: readonly QueuedCall[], lanes: ReadonlyMap<number, Lane>, selected: (Lane | undefined)[]): void {
    selected.length = calls.length;
    let pool: IterableIterator<Lane> | undefined, reserved: Set<Lane> | undefined;
    for (let i = 0; i < calls.length; i++) {
      const own = this.item(calls[i])?.queue.lane;
      if (own && !own.record.pending) { selected[i] = own; continue; }
      selected[i] = undefined;
      if (!pool) {
        pool = lanes.values();
        reserved = new Set();
        for (const queue of this.held) if (queue.lane) reserved.add(queue.lane);
      }
      for (let row = pool.next(); !row.done; row = pool.next()) {
        const lane = row.value;
        if (!lane.record.pending && !lane.call && !reserved!.has(lane)) { selected[i] = lane; break; }
      }
    }
  }
  bound(call: QueuedCall, lane: Lane): void {
    const item = this.item(call);
    if (item) {
      item.lane = item.queue.lane = lane;
      this.byKey.set(item.key, item);
      this.schedule(item);
    }
  }
  sent(item: Item, id: bigint): void {
    item.local = id;
    this.schedule(item);
  }
  dropped(lane: Lane): void {
    for (const queue of this.held) if (queue.lane === lane) queue.lane = undefined;
  }

  // Why a waiting intent ends now: its own deadline, or the age bound (CLIENT-SPEC §6).
  private expiry({record}: Item, now: number): 'Deadline' | 'QueueAge' | undefined {
    if (record.deadlineMs !== undefined && now >= record.at + record.deadlineMs) return 'Deadline';
    if (now >= record.at + this.host.ageMs) return 'QueueAge';
  }
  private waiting(item: Item): boolean {
    return item.durable && !item.lane && item.local === undefined && item.record.position === undefined && !item.record.sent && !item.record.retained;
  }
  private schedule(item: Item): void {
    const {call, record} = item;
    const waiting = this.waiting(item);
    if (record.deadlineMs === undefined) {
      if (waiting) this.deadlines.watchAge(record.at + this.host.ageMs);
      return;
    }
    const own = waiting || call.resolve !== silent ? record.at + record.deadlineMs : Infinity;
    this.deadlines.set(call, Math.min(own, waiting ? record.at + this.host.ageMs : Infinity));
  }
  // Ends every waiting intent whose deadline or age has passed, in one write.
  async sweep(): Promise<void> {
    const now = this.host.clock.now();
    const ageDue = this.deadlines.takeAge(now);
    const due = this.deadlines.take(now);
    if (ageDue) {
      let nextAge = Infinity;
      for (const call of this.intents) {
        const item = call.queueItem!;
        if (item.record.deadlineMs === undefined && this.waiting(item)) {
          const at = item.record.at + this.host.ageMs;
          if (at <= now) due.push(call);
          else if (at < nextAge) nextAge = at;
        }
      }
      this.deadlines.resetAge(nextAge);
    }
    due.sort((a, b) => a.order < b.order ? -1 : a.order > b.order ? 1 : 0);
    const ended: Array<[Item, RetainedOutcome]> = [], late: Item[] = [];
    for (const call of due) {
      const item = this.item(call);
      if (!item) { await this.host.timeout(call); continue; }
      const why = this.expiry(item, now);
      if (why && this.waiting(item)) ended.push([item, refusal(why)]);
      else if (why === 'Deadline' && !item.record.retained && item.durable) late.push(item);
    }
    if (ended.length) await this.finish(ended);
    for (const item of late) await this.host.expired(item);
  }

  private detach(item: Item, error: unknown, outcome?: Outcome<Uint8Array>): void {
    const {call} = item;
    if (outcome) call.resolve(outcome); else call.reject(error);
    call.resolve = call.reject = silent;
  }
  // The session ended. Every intent stays stored. A caller whose intent holds a stream position
  // gets that lane's outcome from the session, one whose single send left may have run, and one
  // that still waits is refused with `error`.
  detachAll(error: unknown): void {
    for (const item of this.allIntents()) {
      // An intent whose submission write is still running is refused by that write.
      if (item.record.retained || item.lane || !item.durable) continue;
      if (item.local !== undefined || item.record.sent || item.record.position !== undefined) this.detach(item, undefined, unknown);
      else this.detach(item, error);
    }
  }
  rejectDispatched(error: Error): void {
    for (const item of this.allIntents()) {
      if (!item.record.retained && (item.record.position !== undefined || item.record.sent)) this.detach(item, error);
    }
  }
  // A caller whose deadline passes after the send stops waiting. The queue still waits.
  unwait(item: Item): void { this.detach(item, undefined, unknown); }
  // The clock time at which a stored intent's own deadline ends, when the host gave one.
  deadlineAt(call: Waiter | undefined): number | undefined {
    const record = this.item(call)?.record;
    return record?.deadlineMs === undefined ? undefined : record.at + record.deadlineMs;
  }

  // A signal aborted: before dispatch the intent is withdrawn and nothing is retained.
  private async withdraw(item: Item, reason: unknown): Promise<void> {
    if (item.call.slotIndex === undefined || item.record.retained) return;
    if (!item.durable) item.withdrawn = true;
    else if (!this.waiting(item)) { this.detach(item, reason); return; }
    else if (!await this.host.locked(() => this.host.patch({}, {[item.key]: null}))) return;
    this.forget(item);
    this.host.reduce({tag: 'Forget', intents: [item.record.intent]});
    this.host.withdrawn();
    this.detach(item, reason);
    this.host.pump();
  }
  private forget(item: Item, remove = !item.record.retained): void {
    const {queue} = item;
    queue.items.delete(item);
    this.tally(queue);
    if (item.record.deadlineMs !== undefined) this.deadlines.remove(item.call);
    item.lane = undefined;
    if (remove) {
      if (this.byKey.size) this.byKey.delete(item.key);
      if (item.record.retained) this.retained.delete(item.record.intent);
      if (this.intents.delete(item.call)) queue.records--;
    } else this.retained.set(item.record.intent, item);
    if (queue.items.first) return;
    queue.lane = undefined;
    if (queue.records !== 0 || (queue.stream && queue.ownKey !== undefined)) return;
    this.removeHeld(queue);
    if (queue.ownKey !== undefined) {
      this.own.delete(queue.ownKey);
      if (queue === this.defaultQueue) this.defaultQueue = undefined;
    }
    void queue.lease?.release();
  }

  // Stage all outcomes in the same patch. Only commit the in-memory items after storage succeeds.
  settle(edits: Record<string, Stored | null>, key: string | undefined, outcome: Outcome<Uint8Array> | RetainedOutcome,
    deliveryVersion?: bigint): Item | undefined {
    const item = key === undefined ? undefined : this.byKey.get(key);
    return this.settleItem(edits, item, outcome, deliveryVersion);
  }
  settleItem(edits: Record<string, Stored | null>, item: Item | undefined, outcome: Outcome<Uint8Array> | RetainedOutcome,
    deliveryVersion?: bigint): Item | undefined {
    const retained = item ? this.retainedFailure(item, outcome, deliveryVersion) : undefined;
    if (!item || retained === undefined) return;
    edits[item.key] = retained === null ? null : {...item.record, retained};
    return item;
  }
  retainedFailure(item: Item, outcome: Outcome<Uint8Array> | RetainedOutcome,
    deliveryVersion?: bigint): {readonly outcome: RetainedOutcome; readonly deliveryVersion?: bigint} | null | undefined {
    if (item.record.retained || outcome.tag === 'Abandoned' || outcome.tag === 'InDoubt') return undefined;
    const success = outcome.tag === 'Returned' && !this.returnedError(item, outcome.value);
    return success ? null : {outcome, ...(deliveryVersion !== undefined && {deliveryVersion})};
  }
  present(items: readonly Item[], count = items.length): void {
    let updates: Array<{intent: bigint; phase: IntentPhase}> | undefined;
    for (let i = 0; i < count; i++) {
      const {record} = items[i];
      if (record.retained) {
        (updates ??= []).push({intent: record.intent, phase: {tag: 'Retained', value: fateOutcome(record.retained)}});
      }
    }
    if (updates) this.host.reduce({tag: 'IntentPhases', updates});
  }
  applySettlement(item: Item, edits: QueueEdits): void {
    const record = edits[item.key];
    if (record) {
      item.record = record;
      this.host.reduce({tag: 'IntentPhases', updates: [{intent: record.intent, phase: {tag: 'Retained', value: fateOutcome(record.retained!)}}]});
    }
    item.local = undefined;
    this.forget(item);
  }
  applyMemorySettlement(item: Item): void {
    const {retained} = item.record;
    item.memorySlot = undefined;
    (item.record as {delivery?: Stored['delivery']}).delivery = undefined;
    if (retained) {
      this.host.reduce({tag: 'IntentPhases', updates: [{intent: item.record.intent, phase: {tag: 'Retained', value: fateOutcome(retained)}}]});
    }
    item.local = undefined;
    this.forget(item);
  }
  forgetMemoryDirect(item: Item): void {
    item.memorySlot = undefined;
    item.local = undefined;
    this.forget(item, true);
  }
  private returnedError({call, record}: Item, bytes: Uint8Array): boolean {
    return call.failed ? call.failed(bytes) : this.host.returnedError?.(record.want, bytes) ?? false;
  }
  publish(item: Item, outcome: Outcome<Uint8Array>, deliveryVersion: bigint): void {
    this.host.recordOrdered(item.call, item.record.intent, outcome, deliveryVersion, item.record.position);
  }
  // Settles intents that hold no stream position, in one write, and publishes their Fates.
  async finish(ended: ReadonlyArray<readonly [Item, Outcome<Uint8Array> | RetainedOutcome, bigint?]>): Promise<void> {
    const edits: Record<string, Stored | null> = Object.create(null);
    const settled = ended.filter(([item, outcome, version]) => this.settleItem(edits, item, outcome, version));
    if (settled.length === 0 || !await this.host.locked(() => this.host.patch({}, edits))) return;
    for (const [item, outcome, version] of settled) {
      this.applySettlement(item, edits);
      const fate: Fate = item.record.retained ? fateOf(item.record)
        : {intent: item.record.intent, outcome: outcome as Outcome<Uint8Array>, ...(version !== undefined && {deliveryVersion: version})};
      this.host.record({call: item.call, fate});
    }
    this.host.pump();
  }
  // Ends one intent that holds no stream position, with a local refusal or the Place's answer.
  refuse(call: QueuedCall, why: string | Outcome<Uint8Array> | RetainedOutcome, deliveryVersion?: bigint): Promise<void> {
    const item = this.item(call);
    if (item) item.local = undefined;
    return item ? this.finish([[item, typeof why === 'string' ? refusal(why) : why, deliveryVersion]]) : Promise.resolve();
  }

  // The reply to a LocalItem was lost with its connection.
  lost(call: QueuedCall): void {
    const item = this.item(call);
    if (!item) return;
    item.local = undefined;
    this.host.enqueueVoid(() => this.finish([[item, unknown]]));
  }

  // Unbound intents take the Caller of the first Welcome in the write that records it.
  bind(caller: Caller): Settlement {
    const edits: Record<string, Stored> = {};
    const updated: Array<[Item, Stored]> = [];
    for (const item of this.allIntents()) if (item.record.caller === null && !heldForSchema(item.record)) {
      const record = edits[item.key] = {...item.record, caller};
      updated.push([item, record]);
    }
    return {edits, applied: () => { for (const [item, record] of updated) item.record = record; }};
  }
  // One anonymous Caller replaced another: each waiting intent moves to the new Caller and
  // each dispatched, unsettled intent ends LocallyUnknown.
  move(caller: Caller): Settlement {
    const edits: Record<string, Stored> = {}, ended: Item[] = [], updated: Array<[Item, Stored]> = [];
    for (const item of this.allIntents()) {
      if (heldForSchema(item.record)) continue;
      if (item.record.retained || this.waiting(item) || !item.durable) {
        const record = edits[item.key] = {...item.record, caller};
        updated.push([item, record]);
      } else {
        this.settleItem(edits, item, unknown);
        const record = edits[item.key] = {...edits[item.key], caller};
        updated.push([item, record]);
        ended.push(item);
      }
    }
    return {edits, applied: () => {
      for (const queue of this.held) queue.stream = undefined;
      for (const item of ended) {
        const ordered = item.record.position !== undefined || item.record.sent;
        this.applySettlement(item, edits);
        if (ordered) this.host.record({fate: {intent: item.record.intent, outcome: unknown}, call: item.call});
      }
      for (const [item, record] of updated) {
        item.record = item.record.retained ? {...item.record, caller} : record;
      }
    }};
  }
  // The session's Caller changed: this client stops serving the queues it held. Their records
  // stay in storage untouched for a later session of that Caller.
  async release(error: unknown): Promise<void> {
    this.deadlines.clear();
    this.detachAll(error);
    for (const item of this.allIntents()) {
      if (!item.durable && !item.record.retained) this.detach(item, error);
      item.withdrawn = true;
    }
    const held = [...this.held];
    for (const queue of held) queue.heldIndex = undefined;
    this.held.clear(); this.heldList.length = this.scan.length = 0; this.active = 0; this.defaultQueue = undefined; this.own.clear(); this.byKey.clear();
    this.intents.clear(); this.retained.clear();
    for (const {lease} of held) await lease?.release();
  }
  close(): Promise<void> { return this.release(new ClientError('Closed')); }

  // Deletes a retained intent in one write.
  async acknowledge(intent: bigint): Promise<void> {
    const item = this.retained.get(intent);
    if (!item?.record.retained) throw new ClientError('NotRetained');
    if (!await this.host.locked(() => this.host.patch({}, {[item.key]: null}))) throw new ClientError('Fenced');
    this.forget(item, true);
    this.host.reduce({tag: 'Host', value: {tag: 'Acknowledge', value: intentBytes(intent)}});
  }
}
