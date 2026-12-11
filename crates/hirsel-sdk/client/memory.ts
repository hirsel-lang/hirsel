import {copyWant} from './bindings.js';
import {admitImage, intact, matchesRecords, matchesScope, maxU64, memoryLedger, patchMemory, queueKey, readInstallationRows,
  RECOVERY_VERSION, runMemoryInstallation, sameCaller, tryMemoryLock, unlockMemoryLock, type Caller, type ImageIndex,
  type Installation, type InstallationRows, type InstallationScope, type Lease, type MemoryIssueEntry, type MemoryLedger,
  type MemorySettleEntry, type MemorySlot, type QueueEdits, type RetainedOutcome, type Storage, type Stored,
  type StreamEdits, type StreamRecord} from './persistence.js';

const released = Promise.resolve();
interface LockCell { queue?: Array<() => void> }

function unlock(locks: Map<string, LockCell>, name: string, cell: LockCell): void {
  const next = cell.queue?.shift();
  if (next) next();
  else locks.delete(name);
}

class MemoryLease implements Lease {
  private end?: () => void;
  private loss?: Promise<void>;
  private released = false;
  constructor(private readonly locks: Map<string, LockCell>, private readonly name: string, private readonly cell: LockCell) {}
  get lost(): Promise<void> {
    return this.loss ??= this.released ? released : new Promise(resolve => { this.end = resolve; });
  }
  release(): Promise<void> {
    if (this.released) return released;
    this.released = true;
    this.end?.();
    unlock(this.locks, this.name, this.cell);
    return released;
  }
}

function copyCaller(caller: Caller | null): Caller | null {
  return caller && {issuer: caller.issuer, subject: new Uint8Array(caller.subject)};
}

function copyOutcome<T extends RetainedOutcome>(outcome: T): T {
  if (outcome.tag === 'Returned') return {...outcome, value: new Uint8Array(outcome.value)};
  return structuredClone(outcome);
}

function copyStored(row: Stored | null, shareRequest: boolean): Stored | null {
  if (!row) return null;
  const {delivery, retained} = row;
  const owed = delivery && {...delivery, outcome: copyOutcome(delivery.outcome)};
  return {...row, want: shareRequest ? row.want : copyWant(row.want),
    args: shareRequest ? row.args : new Uint8Array(row.args),
    caller: copyCaller(row.caller),
    ...(owed && {delivery: owed}), ...(retained && {retained: {...retained,
      outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome)}})};
}

function copyStreamRecord(record: StreamRecord, deep: boolean): StreamRecord {
  const {id, ordered, pending} = record;
  const copy: StreamRecord = {
    ...(id && {id: {t: id.t, n: id.n}}),
    ...(ordered && {ordered: {
      token: ordered.token, epoch: ordered.epoch, genesis: ordered.genesis,
      history: {hi: ordered.history.hi, lo: ordered.history.lo}, branch: ordered.branch,
      ...(ordered.settled !== undefined && {settled: ordered.settled}),
      ...(ordered.allocated !== undefined && {allocated: ordered.allocated}),
    }}),
    caller: deep ? copyCaller(record.caller) : record.caller,
    next: record.next,
    retired: record.retired,
    minter: record.minter,
    sent: record.sent,
  };
  if (pending) {
    copy.pending = deep ? {
      ...pending,
      want: copyWant(pending.want),
      args: new Uint8Array(pending.args),
      ...(pending.http && {http: {...pending.http}}),
    } : {...pending};
  }
  return copy;
}

function slotToStored(slot: OwnedSlot): Stored {
  const {delivery, retained} = slot;
  const owed = delivery && {...delivery, outcome: copyOutcome(delivery.outcome)};
  const row: Stored = {
    queue: slot.queue, key: slot.key, order: slot.order, intent: slot.intent,
    caller: copyCaller(slot.caller), want: copyWant(slot.want), args: new Uint8Array(slot.args),
    at: slot.at,
    ...(slot.deadlineMs !== undefined && {deadlineMs: slot.deadlineMs}),
    ...(slot.position !== undefined && {position: slot.position}),
    ...(slot.sent !== undefined && {sent: slot.sent}),
    ...(owed && {delivery: owed}),
    ...(retained && {retained: {...retained,
      outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome)}}),
  };
  return row;
}

function parseQueueKey(key: string): [bigint, bigint] | undefined {
  if (key.length !== 49 || key.charCodeAt(32) !== 45) return;
  for (let i = 0; i < 49; i++) {
    if (i === 32) continue;
    const c = key.charCodeAt(i);
    if (!((c >= 48 && c <= 57) || (c >= 97 && c <= 102))) return;
  }
  return [BigInt('0x' + key.slice(0, 32)), BigInt('0x' + key.slice(33))];
}

interface OwnedSlot extends MemorySlot {
  readonly ledger: QueueLedger;
  index: number;
}

class QueueLedger {
  readonly slots: (OwnedSlot | undefined)[] = [];
  private readonly free: number[] = [];
  count = 0;
  private byOrder?: Map<bigint, OwnedSlot>;

  insert(slot: OwnedSlot): void {
    const index = this.free.length > 0 ? this.free.pop()! : this.slots.length;
    slot.index = index;
    slot.live = true;
    this.slots[index] = slot;
    this.count++;
    this.byOrder?.set(slot.order, slot);
  }

  remove(slot: OwnedSlot): void {
    if (!slot.live) return;
    slot.live = false;
    this.slots[slot.index] = undefined;
    this.free.push(slot.index);
    this.count--;
    this.byOrder?.delete(slot.order);
    if (this.count === 0) {
      this.byOrder = undefined;
      if (this.slots.length > 64) {
        this.slots.length = 0;
        this.free.length = 0;
      }
    }
  }

  find(order: bigint): OwnedSlot | undefined {
    if (this.byOrder) return this.byOrder.get(order);
    if (this.count > 16) {
      const index = new Map<bigint, OwnedSlot>();
      for (let i = 0; i < this.slots.length; i++) {
        const row = this.slots[i];
        if (row) index.set(row.order, row);
      }
      this.byOrder = index;
      return index.get(order);
    }
    for (let i = 0; i < this.slots.length; i++) {
      const row = this.slots[i];
      if (row && row.order === order) return row;
    }
  }

  invalidateAll(): void {
    for (let i = 0; i < this.slots.length; i++) {
      const row = this.slots[i];
      if (row) row.live = false;
    }
    this.slots.length = 0;
    this.free.length = 0;
    this.count = 0;
    this.byOrder = undefined;
  }
}

export class MemoryStorage implements Storage {
  readonly version = RECOVERY_VERSION;
  private installation: Installation | null = null;
  private readonly locks = new Map<string, LockCell>();
  private readonly images = new Map<string, Uint8Array>();
  private index: ImageIndex = {seq: 0, entries: {}};
  private readonly ledgers = new Map<bigint, QueueLedger>();
  private extraQueue?: Map<string, Stored>;
  private ledgerEpoch = 0;
  private isIntact?: boolean;
  private rows?: InstallationRows;
  private deliveryCount = 0;
  private deliveryNext = 0n;
  private readonly fastCell: LockCell = {};
  private readonly ledgerApi: MemoryLedger;

  constructor() {
    const storage = this;
    this.ledgerApi = {
      get caller(): Caller | null { return storage.installation!.caller; },
      stream: name => this.installation!.streams[name],
      nextDeliveryUnit: lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
        ? this.deliveryNext : this.scanNextDeliveryUnit(),
      slot: (queue, order, cached) => {
        if (cached && cached.live && cached.epoch === this.ledgerEpoch) return cached;
        return this.findSlot(queue, order);
      },
      admit: (records, slots, shareRequest, count = records.length) => this.admitSlots(records, slots, shareRequest, count),
      commitIssue: (entries, count = entries.length) => this.applyIssue(entries, count),
      commitSettle: (entries, settledStreams, settledPositions, shareRequest, retiring, entryCount = entries.length, settledCount = settledStreams.length) =>
        this.applySettle(entries, settledStreams, settledPositions, shareRequest, retiring, entryCount, settledCount),
      commitReceipt: (slots, count = slots.length) => this.applyReceipt(slots, count),
    };
  }

  private unoverridden(): boolean {
    return this.lock === memoryLock && this.read === memoryRead && this.write === memoryWrite && this.patch === memoryPatch;
  }

  [tryMemoryLock](): boolean {
    if (this.lock !== memoryLock || this.locks.has('install')) return false;
    this.locks.set('install', this.fastCell);
    return true;
  }

  [unlockMemoryLock](): void {
    unlock(this.locks, 'install', this.fastCell);
  }

  [runMemoryInstallation]<T>(work: () => T | Promise<T>): {value: T | Promise<T>} | undefined {
    if (this.lock !== memoryLock || this.locks.has('install')) return;
    this.locks.set('install', this.fastCell);
    let pending = false;
    try {
      const value = work();
      if (value instanceof Promise) {
        pending = true;
        return {value: value.finally(() => unlock(this.locks, 'install', this.fastCell))};
      }
      return {value};
    } finally {
      if (!pending) unlock(this.locks, 'install', this.fastCell);
    }
  }

  async lock(name: string, wait: boolean): Promise<Lease | null> {
    const cell = this.locks.get(name);
    if (!cell) {
      const owned: LockCell = {};
      this.locks.set(name, owned);
      return new MemoryLease(this.locks, name, owned);
    }
    if (!wait) return null;
    return new Promise(resolve => (cell.queue ??= []).push(() => resolve(new MemoryLease(this.locks, name, cell))));
  }

  async read(): Promise<Installation | null> {
    const state = this.installation;
    if (!state) return null;
    const streams: Record<string, StreamRecord> = {};
    for (const name in state.streams) if (Object.hasOwn(state.streams, name)) {
      streams[name] = copyStreamRecord(state.streams[name], true);
    }
    const queue: Record<string, Stored> = {};
    for (const ledger of this.ledgers.values()) {
      for (let i = 0; i < ledger.slots.length; i++) {
        const slot = ledger.slots[i];
        if (slot) queue[queueKey(slot.queue, slot.order)] = slotToStored(slot);
      }
    }
    if (this.extraQueue) {
      for (const [key, row] of this.extraQueue) queue[key] = copyStored(row, false)!;
    }
    return {
      version: state.version,
      installation: state.installation,
      generation: state.generation,
      caller: copyCaller(state.caller),
      directory: [...state.directory],
      streams,
      queue,
    };
  }

  async write(state: Installation): Promise<void> {
    const snapshot = structuredClone(state);
    this.clearLedgers();
    const rawQueue = snapshot.queue;
    snapshot.queue = {};
    this.installation = snapshot;
    this.isIntact = undefined;
    this.rows = undefined;
    this.deliveryCount = 0;
    this.deliveryNext = 0n;
    if (rawQueue && typeof rawQueue === 'object' && !Array.isArray(rawQueue)) {
      for (const key in rawQueue) if (Object.hasOwn(rawQueue, key)) {
        const row = rawQueue[key];
        const parsed = parseQueueKey(key);
        if (parsed && row && row.queue === parsed[0] && row.order === parsed[1]) {
          this.putSlot(row, true);
        } else {
          (this.extraQueue ??= new Map()).set(key, row);
          if (row?.delivery) this.noteDelivery(row.delivery.unit);
        }
      }
    }
  }

  [readInstallationRows](scope: InstallationScope): InstallationRows | undefined {
    const state = this.installation;
    if (!this.unoverridden() || !state || !matchesScope(state, scope)) return;
    if (this.isIntact === undefined) this.isIntact = intact(state);
    if (!this.isIntact) return;
    return this.rows ??= {
      caller: state.caller,
      stream: name => state.streams[name],
      intent: key => this.findByKey(key),
      nextDeliveryUnit: lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
        ? this.deliveryNext : this.scanNextDeliveryUnit(),
    };
  }

  [memoryLedger](scope: InstallationScope): MemoryLedger | undefined {
    const state = this.installation;
    if (!this.unoverridden() || !state || !matchesScope(state, scope)) return;
    if (this.isIntact === undefined) this.isIntact = intact(state);
    if (!this.isIntact) return;
    return this.ledgerApi;
  }

  async patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean> {
    this.rows = undefined;
    return this.commitPatch(scope, streams, queue, false);
  }

  [patchMemory](scope: InstallationScope, streams: StreamEdits, queue: QueueEdits, shareRequest: boolean): boolean | undefined {
    if (this.unoverridden()) return this.commitPatch(scope, streams, queue, shareRequest);
  }

  private commitPatch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits, shareRequest: boolean): boolean {
    const state = this.installation;
    if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams)) return false;
    // Prepare the owned queue values before changing the committed installation.
    const keys = Object.keys(queue), values = new Array<Stored | null>(keys.length);
    for (let i = 0; i < keys.length; i++) values[i] = copyStored(queue[keys[i]], shareRequest);
    for (const name in streams) if (Object.hasOwn(streams, name)) {
      const record = streams[name];
      const owned = state.streams[name];
      if (!shareRequest) {
        state.streams[name] = copyStreamRecord(record, true);
      } else {
        const previous = owned.pending;
        Object.assign(owned, record);
        if (record.ordered) owned.ordered = {...record.ordered, history: {...record.ordered.history}};
        if (record.pending) owned.pending = previous && previous.intent === record.pending.intent
          && previous.queue === record.pending.queue && previous.http === record.pending.http
          ? Object.assign(previous, record.pending) : {...record.pending};
        else if (!Object.hasOwn(record, 'pending')) delete owned.pending;
        if (!Object.hasOwn(record, 'id')) Reflect.deleteProperty(owned, 'id');
      }
      if (record.caller === null && (record.next !== 0n || record.pending)) {
        this.isIntact = undefined;
        this.rows = undefined;
      }
    }
    for (let i = 0; i < keys.length; i++) this.setRow(keys[i], values[i]);
    return true;
  }

  private clearLedgers(): void {
    this.ledgerEpoch++;
    for (const ledger of this.ledgers.values()) ledger.invalidateAll();
    this.ledgers.clear();
    this.extraQueue = undefined;
  }

  private getLedger(queue: bigint): QueueLedger {
    let ledger = this.ledgers.get(queue);
    if (!ledger) this.ledgers.set(queue, ledger = new QueueLedger());
    return ledger;
  }

  private findSlot(queue: bigint, order: bigint): OwnedSlot | undefined {
    return this.ledgers.get(queue)?.find(order);
  }

  private findByKey(key: string): Stored | undefined {
    const parsed = parseQueueKey(key);
    if (parsed) {
      const slot = this.findSlot(parsed[0], parsed[1]);
      if (slot) return slot;
    }
    return this.extraQueue?.get(key);
  }

  private noteDelivery(unit: bigint): void {
    this.deliveryCount++;
    if (unit >= this.deliveryNext) this.deliveryNext = unit + 1n;
  }

  private dropDelivery(): void {
    this.deliveryCount--;
    if (this.deliveryCount === 0) this.deliveryNext = 0n;
  }

  private scanNextDeliveryUnit(): bigint {
    let next = 0n;
    for (const ledger of this.ledgers.values()) {
      for (let i = 0; i < ledger.slots.length; i++) {
        const row = ledger.slots[i];
        if (row?.delivery && row.delivery.unit >= next) next = row.delivery.unit + 1n;
      }
    }
    if (this.extraQueue) {
      for (const row of this.extraQueue.values()) {
        if (row.delivery && row.delivery.unit >= next) next = row.delivery.unit + 1n;
      }
    }
    return next;
  }

  private ownedCaller(caller: Caller | null): Caller | null {
    if (caller === null) return null;
    const bound = this.installation!.caller;
    return sameCaller(caller, bound) ? bound : copyCaller(caller);
  }

  private putSlot(row: Stored, ownBuffers: boolean): OwnedSlot {
    const ledger = this.getLedger(row.queue);
    const existing = ledger.find(row.order);
    if (existing) {
      if (existing.delivery) this.dropDelivery();
      ledger.remove(existing);
    }
    const slot: OwnedSlot = {
      queue: row.queue, key: row.key, order: row.order, intent: row.intent,
      caller: ownBuffers ? this.ownedCaller(row.caller) : copyCaller(row.caller),
      want: ownBuffers ? row.want : copyWant(row.want),
      args: ownBuffers ? row.args : new Uint8Array(row.args),
      at: row.at,
      deadlineMs: row.deadlineMs,
      position: row.position,
      sent: row.sent,
      delivery: row.delivery,
      retained: row.retained,
      ledger, index: -1, epoch: this.ledgerEpoch, live: true,
    };
    ledger.insert(slot);
    if (slot.delivery) this.noteDelivery(slot.delivery.unit);
    return slot;
  }

  private setRow(key: string, row: Stored | null): void {
    const parsed = parseQueueKey(key);
    if (row && parsed && row.queue === parsed[0] && row.order === parsed[1]) {
      this.putSlot(row, true);
      return;
    }
    if (!row && parsed) {
      const ledger = this.ledgers.get(parsed[0]);
      const existing = ledger?.find(parsed[1]);
      if (existing) {
        if (existing.delivery) this.dropDelivery();
        ledger!.remove(existing);
        if (ledger!.count === 0 && this.ledgers.size > 64) this.ledgers.delete(parsed[0]);
        return;
      }
    }
    const prior = this.extraQueue?.get(key);
    if (prior?.delivery) this.dropDelivery();
    if (row) {
      (this.extraQueue ??= new Map()).set(key, row);
      if (row.delivery) this.noteDelivery(row.delivery.unit);
    } else this.extraQueue?.delete(key);
  }

  private admitSlots(records: readonly Stored[], slots: (MemorySlot | undefined)[], shareRequest: boolean, count: number): void {
    for (let i = 0; i < count; i++) {
      slots[i] = this.putSlot(records[i], shareRequest);
    }
  }

  private applyIssue(entries: readonly MemoryIssueEntry[], count: number): void {
    const streams = this.installation!.streams;
    for (let i = 0; i < count; i++) {
      const {stream, slot, position, once, allocate} = entries[i];
      const owned = streams[stream]!;
      owned.sent = true;
      if (once) slot.sent = true;
      else {
        slot.position = position;
        if (allocate) owned.ordered!.allocated = position;
      }
    }
  }

  private applySettle(entries: readonly MemorySettleEntry[], settledStreams: readonly string[], settledPositions: readonly bigint[],
    shareRequest: boolean, retiring: string | undefined, entryCount: number, settledCount: number): void {
    const streams = this.installation!.streams;
    if (retiring !== undefined) streams[retiring]!.retired = true;
    for (let i = 0; i < settledCount; i++) {
      streams[settledStreams[i]]!.ordered!.settled = settledPositions[i];
    }
    for (let i = 0; i < entryCount; i++) {
      const {slot, delivery, retained} = entries[i];
      if (retained) {
        const copiedDelivery = copyOutcome(delivery.outcome);
        const copiedRetained = retained.outcome === delivery.outcome ? copiedDelivery : copyOutcome(retained.outcome);
        slot.retained = retained.deliveryVersion !== undefined
          ? {outcome: copiedRetained, deliveryVersion: retained.deliveryVersion}
          : {outcome: copiedRetained};
        slot.delivery = {...delivery, outcome: copiedDelivery};
      } else {
        slot.delivery = shareRequest ? delivery : {...delivery, outcome: copyOutcome(delivery.outcome)};
      }
      this.noteDelivery(delivery.unit);
    }
  }

  private applyReceipt(slots: readonly MemorySlot[], count: number): void {
    for (let i = 0; i < count; i++) {
      const slot = slots[i] as OwnedSlot;
      if (slot.delivery) this.dropDelivery();
      if (slot.retained) slot.delivery = undefined;
      else {
        slot.ledger.remove(slot);
        if (slot.ledger.count === 0 && this.ledgers.size > 64) this.ledgers.delete(slot.queue);
      }
    }
  }

  async image(key: string): Promise<Uint8Array | null> {
    return this.images.get(key)?.slice() ?? null;
  }

  async putImage(key: string, snapshot: Uint8Array, bytesMax: number): Promise<void> {
    const {store, evict} = admitImage(this.index, key, snapshot.length, bytesMax);
    for (const name of evict) this.images.delete(name);
    if (store) this.images.set(key, snapshot.slice());
  }

  async clearImages(): Promise<void> {
    this.images.clear();
    this.index = {seq: 0, entries: {}};
  }
}

const memoryPatch = MemoryStorage.prototype.patch;
const memoryRead = MemoryStorage.prototype.read;
const memoryWrite = MemoryStorage.prototype.write;
const memoryLock = MemoryStorage.prototype.lock;
