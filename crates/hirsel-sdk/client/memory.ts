import {copyWant} from './bindings.js';
import {admitImage, matchesRecords, matchesScope, patchMemory, RECOVERY_VERSION, runMemoryInstallation, type Installation, type InstallationScope,
  type ImageIndex, type Lease, type QueueEdits, type Storage, type Stored, type StreamEdits} from './persistence.js';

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

function copyStored(row: Stored | null): Stored | null {
  return row && {...row, want: copyWant(row.want), args: new Uint8Array(row.args),
    caller: row.caller && {...row.caller, subject: new Uint8Array(row.caller.subject)},
    ...(row.delivery && {delivery: structuredClone(row.delivery)}),
    ...(row.retained && {retained: structuredClone(row.retained)})};
}

export class MemoryStorage implements Storage {
  readonly version = RECOVERY_VERSION;
  private installation: Installation | null = null;
  private readonly locks = new Map<string, LockCell>();
  private readonly images = new Map<string, Uint8Array>();
  private index: ImageIndex = {seq: 0, entries: {}};

  private readonly fastCell: LockCell = {};

  [runMemoryInstallation]<T>(work: () => T | Promise<T>): Promise<T> | undefined {
    if (this.lock !== MemoryStorage.prototype.lock || this.locks.has('install')) return;
    this.locks.set('install', this.fastCell);
    return this.runOwned(work);
  }

  private async runOwned<T>(work: () => T | Promise<T>): Promise<T> {
    try { return await work(); }
    finally { unlock(this.locks, 'install', this.fastCell); }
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
    this.installation = structuredClone(state);
  }

  async patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean> {
    return this.commitPatch(scope, streams, queue);
  }

  [patchMemory](scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): boolean | undefined {
    if (this.patch === memoryPatch) return this.commitPatch(scope, streams, queue);
  }

  private commitPatch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): boolean {
    const state = this.installation;
    if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams)) return false;
    // Prepare the owned queue values before changing the committed installation.
    let first: string | undefined, value: Stored | null = null, rest: Record<string, Stored | null> | undefined;
    for (const key in queue) if (Object.hasOwn(queue, key)) {
      if (first === undefined) { first = key; value = copyStored(queue[key]); }
      else (rest ??= Object.create(null))[key] = copyStored(queue[key]);
    }
    for (const name in streams) if (Object.hasOwn(streams, name)) {
      const record = streams[name];
      const owned = state.streams[name];
      const previous = owned.pending;
      Object.assign(owned, record);
      if (record.pending) owned.pending = previous && previous.intent === record.pending.intent
        && previous.queue === record.pending.queue && previous.http === record.pending.http
        ? Object.assign(previous, record.pending) : {...record.pending};
      else if (!Object.hasOwn(record, 'pending')) delete owned.pending;
      if (!Object.hasOwn(record, 'id')) Reflect.deleteProperty(owned, 'id');
    }
    if (first !== undefined) {
      if (value) state.queue[first] = value;
      else delete state.queue[first];
      for (const key in rest) {
        const row = rest[key];
        if (row) state.queue[key] = row;
        else delete state.queue[key];
      }
    }
    return true;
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
