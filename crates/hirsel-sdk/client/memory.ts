import {copyWant} from './bindings.js';
import {admitImage, matchesRecords, matchesScope, RECOVERY_VERSION, type Installation, type InstallationScope,
  type ImageIndex, type Lease, type QueueEdits, type Storage, type StreamEdits} from './persistence.js';

interface LockCell { held: boolean; queue: Array<() => void> }

class MemoryLease implements Lease {
  private end?: () => void;
  private loss?: Promise<void>;
  private released = false;
  constructor(private readonly locks: Map<string, LockCell>, private readonly name: string, private readonly cell: LockCell) {}
  get lost(): Promise<void> {
    return this.loss ??= this.released ? Promise.resolve() : new Promise(resolve => { this.end = resolve; });
  }
  async release(): Promise<void> {
    if (this.released) return;
    this.released = true;
    this.end?.();
    const next = this.cell.queue.shift();
    if (next) next();
    else {
      this.cell.held = false;
      this.locks.delete(this.name);
    }
  }
}

export class MemoryStorage implements Storage {
  readonly version = RECOVERY_VERSION;
  private installation: Installation | null = null;
  private readonly locks = new Map<string, LockCell>();
  private readonly images = new Map<string, Uint8Array>();
  private index: ImageIndex = {seq: 0, entries: {}};

  async lock(name: string, wait: boolean): Promise<Lease | null> {
    const existing = this.locks.get(name);
    const cell = existing ?? {held: false, queue: []};
    if (!existing) this.locks.set(name, cell);
    if (!cell.held) {
      cell.held = true;
      return new MemoryLease(this.locks, name, cell);
    }
    if (!wait) return null;
    return new Promise(resolve => cell.queue.push(() => resolve(new MemoryLease(this.locks, name, cell))));
  }

  async read(): Promise<Installation | null> {
    return structuredClone(this.installation);
  }

  async write(state: Installation): Promise<void> {
    this.installation = structuredClone(state);
  }

  async patch(scope: InstallationScope, streams: StreamEdits, queue: QueueEdits): Promise<boolean> {
    const state = this.installation;
    if (!state || !matchesScope(state, scope) || !matchesRecords(state, streams)) return false;
    // Prepare the owned queue values before changing the committed installation.
    const keys = Object.keys(queue), writes: Array<QueueEdits[string]> = [];
    for (const key of keys) {
      const row = queue[key];
      writes.push(row === null ? null : {...row, want: copyWant(row.want), args: new Uint8Array(row.args),
        caller: row.caller && {...row.caller, subject: new Uint8Array(row.caller.subject)},
        ...(row.retained && {retained: structuredClone(row.retained)})});
    }
    for (const name of Object.keys(streams)) {
      const record = streams[name];
      state.streams[name] = {...record, ...(record.pending && {pending: {...record.pending}})};
    }
    for (let i = 0; i < keys.length; i++) {
      const row = writes[i];
      if (row === null) delete state.queue[keys[i]];
      else state.queue[keys[i]] = row;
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
