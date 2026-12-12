import {
  CorruptState, fresh, installationRows, intact, memoryLedger, patchMemory, readInstallationRows, sameCaller,
  type Installation, type InstallationRows, type InstallationScope, type Lease, type MemoryLedger, type QueueEdits,
  type Storage, type StreamEdits,
} from './persistence.js';
import type {Caller} from './protocol/frame.js';
import {intentBytes} from './publication-driver.js';
import type {Lane} from './lanes.js';
import type {Completion, DriverRequest, StepEffect, StreamState} from './protocol/step.js';

export class RecoveryDriver {
  private verifiedLedger?: MemoryLedger;
  private verifiedEpoch = -1;
  private verifiedLanesEpoch = -1;
  private verifiedCaller?: Caller | null;

  constructor(private readonly storage: Storage, private readonly scope: InstallationScope,
    private readonly fence: () => Promise<void>, readonly shareRequest: boolean) {}

  acquire(wait: boolean): Promise<Lease | null> {
    return this.storage.lock('install', wait);
  }

  ledger(): MemoryLedger | undefined {
    return this.storage[memoryLedger]?.(this.scope);
  }

  currentLedger(lanes: ReadonlyMap<number, Lane>, caller: Caller | null, lanesEpoch = -1): MemoryLedger | false | undefined {
    const ledger = this.storage[memoryLedger]?.(this.scope);
    if (!ledger) return;
    if (lanesEpoch >= 0 && ledger === this.verifiedLedger && ledger.epoch === this.verifiedEpoch &&
        lanesEpoch === this.verifiedLanesEpoch && caller === this.verifiedCaller) {
      return ledger;
    }
    for (const {stream} of lanes.values()) {
      const record = ledger.stream(stream);
      if (!record || !sameCaller(record.caller, caller)) return false;
    }
    if (lanesEpoch >= 0) {
      this.verifiedLedger = ledger;
      this.verifiedEpoch = ledger.epoch;
      this.verifiedLanesEpoch = lanesEpoch;
      this.verifiedCaller = caller;
    }
    return ledger;
  }

  currentRows(lanes: ReadonlyMap<number, Lane>, caller: Caller | null): InstallationRows | undefined | Promise<InstallationRows | undefined> {
    const rows = this.storage[readInstallationRows]?.(this.scope);
    if (rows instanceof Promise) return rows.then(rows => rows ? this.checkRows(rows, lanes, caller) : this.readRows(lanes, caller));
    if (rows) return this.checkRows(rows, lanes, caller);
    return this.readRows(lanes, caller);
  }

  private checkRows(rows: InstallationRows, lanes: ReadonlyMap<number, Lane>, caller: Caller | null): InstallationRows | undefined {
    for (const {stream} of lanes.values()) {
      const record = rows.stream(stream);
      if (!record || !sameCaller(record.caller, caller)) return;
    }
    return rows;
  }

  private async readRows(lanes: ReadonlyMap<number, Lane>, caller: Caller | null): Promise<InstallationRows | undefined> {
    const state = await this.current([...lanes.values()].map(lane => lane.stream), caller);
    return state && installationRows(state);
  }

  async current(streams: Iterable<string>, caller: Caller | null): Promise<Installation | undefined> {
    let state: Installation | null;
    try { state = await this.storage.read(); }
    catch (error) {
      if (!(error instanceof CorruptState)) throw error;
      state = null;
    }
    if (!state || !intact(state)) {
      await this.storage.write(fresh(state?.installation));
      return;
    }
    if (state.installation !== this.scope.installation || state.generation !== this.scope.generation) return;
    for (const name of streams) {
      const record = state.streams[name];
      if (!record || !sameCaller(record.caller, caller)) return;
    }
    return state;
  }

  streams(lanes: Iterable<Lane>, records: StreamEdits, caller: Caller | null): StreamState[] {
    const streams: StreamState[] = [];
    for (const lane of lanes) {
      const record = records[lane.stream];
      if (!record?.id || !sameCaller(record.caller, caller)) continue;
      const pending = record.pending;
      streams.push({stream: record.id, next: record.next, retired: record.retired,
        pending: pending ? {tag: 'Some', value: {intent: intentBytes(pending.intent), queue: new Uint8Array(), order: pending.order,
          entry: pending.want, arguments: pending.args, phase: {tag: pending.inflight ? 'Sent' : 'Persisted', value: pending.p}}}
          : {tag: 'None'}});
    }
    return streams;
  }

  async commit(input: {state: Installation; lease: bigint; streams: StreamState[];
    issue(request: DriverRequest): StepEffect; complete(operation: bigint, completion: Completion): Promise<void>}): Promise<void> {
    const {state, lease, streams} = input;
    const effect = input.issue({tag: 'Storage', value: {tag: 'Persist', value: {lease, streams}}});
    try {
      await this.storage.write(state);
      await input.complete(effect.operation, {tag: 'Done'});
    } catch (error) {
      await input.complete(effect.operation, {tag: 'Failed', value: String(error)});
      throw error;
    }
  }
  patch(streams: StreamEdits, queue: QueueEdits = {}): true | Promise<boolean> {
    try {
      const committed = this.storage[patchMemory]?.(this.scope, streams, queue, this.shareRequest);
      if (committed === true) return true;
      if (committed === false) return this.fenced();
      return Promise.resolve(this.storage.patch(this.scope, streams, queue)).then(ok => ok || this.fenced(), error => this.failed(error));
    } catch (error) { return this.failed(error); }
  }
  private async failed(error: unknown): Promise<boolean> {
    if (!(error instanceof CorruptState)) throw error;
    await this.storage.write(fresh(this.scope.installation));
    return this.fenced();
  }
  private async fenced(): Promise<boolean> { await this.fence(); return false; }
}
