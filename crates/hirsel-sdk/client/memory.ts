import {copyWant} from './bindings.js';
import {admitImage, installationRows, intact, matchesRecords, matchesScope, maxU64, nextDeliveryUnit, patchMemory, readInstallationRows, RECOVERY_VERSION,
  runMemoryInstallation, type Installation, type InstallationRows, type InstallationScope, type ImageIndex, type Lease,
  type QueueEdits, type RetainedOutcome, type Storage, type Stored, type StreamEdits} from './persistence.js';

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
    caller: row.caller && {...row.caller, subject: new Uint8Array(row.caller.subject)},
    ...(owed && {delivery: owed}), ...(retained && {retained: {...retained,
      outcome: owed && retained.outcome === delivery?.outcome ? owed.outcome : copyOutcome(retained.outcome)}})};
}

export class MemoryStorage implements Storage {
  readonly version = RECOVERY_VERSION;
  private installation: Installation | null = null;
  private readonly locks = new Map<string, LockCell>();
  private readonly images = new Map<string, Uint8Array>();
  private index: ImageIndex = {seq: 0, entries: {}};
  private rows?: InstallationRows;
  private deliveryCount = 0;
  private deliveryNext = 0n;
  private readonly fastCell: LockCell = {};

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
    return structuredClone(this.installation);
  }

  async write(state: Installation): Promise<void> {
    const snapshot = structuredClone(state);
    this.installation = snapshot;
    this.rows = undefined;
  }

  [readInstallationRows](scope: InstallationScope): InstallationRows | undefined {
    const state = this.installation;
    if (this.lock !== memoryLock || this.read !== memoryRead || this.write !== memoryWrite || this.patch !== memoryPatch ||
        !state || !matchesScope(state, scope)) return;
    if (!this.rows) {
      if (!intact(state)) return;
      this.deliveryCount = 0;
      this.deliveryNext = 0n;
      for (const row of Object.values(state.queue)) if (row.delivery) {
        this.deliveryCount++;
        if (row.delivery.unit >= this.deliveryNext) this.deliveryNext = row.delivery.unit + 1n;
      }
      this.rows = installationRows(state, lastGroup => this.deliveryNext + BigInt(lastGroup) <= maxU64
        ? this.deliveryNext : nextDeliveryUnit(state.queue));
    }
    return this.rows;
  }

  async patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean> {
    this.rows = undefined;
    return this.commitPatch(scope, streams, queue);
  }

  [patchMemory](scope: InstallationScope, streams: StreamEdits, queue: QueueEdits, shareRequest: boolean): boolean | undefined {
    if (this.patch === memoryPatch) return this.commitPatch(scope, streams, queue, shareRequest);
  }

  private commitPatch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits, shareRequest = false): boolean {
    const state = this.installation;
    if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams)) return false;
    // Prepare the owned queue values before changing the committed installation.
    const keys = Object.keys(queue), values = new Array<Stored | null>(keys.length);
    for (let i = 0; i < keys.length; i++) values[i] = copyStored(queue[keys[i]], shareRequest);
    for (const name in streams) if (Object.hasOwn(streams, name)) {
      const record = streams[name];
      const owned = state.streams[name];
      const previous = owned.pending;
      Object.assign(owned, record);
      if (record.caller === null && (record.next !== 0n || record.pending)) this.rows = undefined;
      if (record.pending) owned.pending = previous && previous.intent === record.pending.intent
        && previous.queue === record.pending.queue && previous.http === record.pending.http
        ? Object.assign(previous, record.pending) : {...record.pending};
      else if (!Object.hasOwn(record, 'pending')) delete owned.pending;
      if (!Object.hasOwn(record, 'id')) Reflect.deleteProperty(owned, 'id');
    }
    for (let i = 0; i < keys.length; i++) this.setRow(state.queue, keys[i], values[i]);
    return true;
  }

  private setRow(queue: Installation['queue'], key: string, row: Stored | null): void {
    if (this.rows) {
      if (queue[key]?.delivery) this.deliveryCount--;
      if (row?.delivery) {
        this.deliveryCount++;
        if (row.delivery.unit >= this.deliveryNext) this.deliveryNext = row.delivery.unit + 1n;
      }
      if (!this.deliveryCount) this.deliveryNext = 0n;
    }
    if (row) queue[key] = row;
    else delete queue[key];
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
