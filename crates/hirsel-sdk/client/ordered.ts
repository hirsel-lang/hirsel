import type {BatchFrame} from './image.js';
import {WindowRefused} from './client-api.js';
import {callHeader, callsMax, startCost, startHeader, type SendWindow} from './credit.js';
import {mintStream, unrecovered} from './lanes.js';
import {emptyStream, maxU64, sameCaller, streamHex, type Caller, type Installation, type OwedDelivery, type QueueHeader,
  type Stored, type StreamRecord} from './persistence.js';
import {intentBytes} from './publication-driver.js';
import type {Item, Queue, Queues} from './queues.js';
import type {CallStart, Frame, QueueBinding, QueueLimits, QueueReply, SettledCursor, StoreId, Want, WindowWant} from './protocol/frame.js';
import type {Option} from './protocol/codec.js';

type Ready = Extract<Frame, {tag: 'QueueReady'}>;
type Incoming = Ready | Extract<Frame, {tag: 'Revoked'}>;
interface Host {
  readonly queues: Queues;
  caller(): Caller | null;
  now(): bigint;
  clock(): number;
  deadline(): number;
  current(): boolean;
  gone(slot: number): boolean;
  transact<T>(fn: (state: Installation) => Promise<T>): Promise<T | undefined>;
  save(state: Installation): Promise<void>;
  patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
  send(frame: Frame): void;
  pump(): void;
  retry(ms: number, fn: () => void): void;
  fail(): Promise<void>;
  fence(state: Installation): Promise<void>;
  capacity(stream: string, p: bigint, request: bigint, reply: bigint): void;
  recovered(items: readonly Item[]): boolean;
  resubscribe(): Promise<void>;
}
interface Claim {
  queue: Queue;
  record: StreamRecord & {ordered: QueueHeader};
  handle?: bigint;
  blocked?: boolean;
  cursor?: bigint;
  retired?: boolean;
}
interface Issued {claim: Claim; item: Item; position: bigint}
interface Settlement {
  claim: Claim;
  item: Item;
  outcome: OwedDelivery['outcome'];
  version?: bigint;
  group?: number;
}
const opt = (value?: bigint): Option<bigint> => value === undefined ? {tag: 'None'} : {tag: 'Some', value};
const numberOf = (value: Option<bigint>) => value.tag === 'Some' ? value.value : -1n;
const sequence = (value?: bigint) => (value ?? -1n) + 1n;
const sameStore = (x: StoreId, y: StoreId) => x.hi === y.hi && x.lo === y.lo;
const fixedId = (id: bigint) => Array.from(intentBytes(id)) as QueueBinding['token'];

// Runner entry keys join identity and both fingerprints with one recovery byte.
function entryKey(want: Want): Uint8Array {
  const end = want.identity.length, key = new Uint8Array(end + 17);
  key.set(want.identity);
  const view = new DataView(key.buffer);
  view.setBigUint64(end, want.args_fp, true);
  view.setBigUint64(end + 8, want.result_fp, true);
  key[end + 16] = want.recovery.tag === 'None' ? 0 :
    want.recovery.value.tag === 'Recovered' ? 1 : want.recovery.value.tag === 'Unrecovered' ? 2 : 3;
  return key;
}

export class OrderedDispatch {
  private history?: StoreId;
  private branch = 0;
  private limits?: QueueLimits;
  private readonly owners = new Map<Queue, Claim>();
  private readonly sends = new Map<bigint, Issued>();
  private claiming?: Claim;
  private opening = new Set<Queue>();
  private staged: Item[] = [];
  private mismatch?: Issued;
  constructor(private readonly host: Host) {}

  open(history: StoreId, branch: number, limits: QueueLimits): void {
    this.history = history; this.branch = branch; this.limits = limits;
  }
  close(): void {
    for (const {item} of this.sends.values()) item.inFlight = undefined;
    this.staged = []; this.mismatch = undefined; this.sends.clear(); this.owners.clear(); this.opening.clear(); this.claiming = undefined;
    this.history = this.limits = undefined;
  }

  private async claim(queue: Queue, window: SendWindow): Promise<void> {
    const history = this.history, caller = this.host.caller();
    if (!history || !caller) return;
    const prepared = await this.host.transact(async state => {
      if (!sameCaller(state.caller, caller) || !queue.lease) return;
      const name = queue.stream;
      let record: StreamRecord, stream: string;
      if (name) {
        stream = name;
        record = state.streams[stream];
        if (!record?.ordered || record.ordered.token !== queue.token || !sameCaller(record.caller, caller)) return;
      } else {
        const id = mintStream(this.host.now());
        stream = streamHex(id);
        if (Object.hasOwn(state.streams, stream)) throw new Error('queue stream collision');
        record = {...emptyStream(caller), id, minter: state.installation,
          ordered: {token: queue.token, epoch: 0n, genesis: true, history, branch: this.branch}};
      }
      const header = record.ordered!;
      if (header.epoch === maxU64) return;
      const differentHistory = !sameStore(header.history, history) || header.branch !== this.branch;
      if (differentHistory || record.retired) {
        const claim: Claim = {queue, record: {...record, ordered: header}, retired: true};
        this.owners.set(queue, claim);
        return {claim};
      }
      let next = sequence(header.settled);
      const pending = [];
      for (const item of queue.items) {
        const stored = state.queue[item.key];
        if (!stored || !sameCaller(stored.caller, caller) || stored.queue !== queue.token) return;
        if (stored.delivery) {
          const owed = stored.delivery;
          if (owed.stream !== stream || owed.epoch > header.epoch || (stored.position !== undefined &&
              (header.settled === undefined || stored.position > header.settled))) return;
          continue;
        }
        if (stored.position === undefined) continue;
        if (stored.position !== next++) return;
        pending.push({slot: item.call.binding?.slot ?? 0xffffffff, argument_bytes: stored.args.length, request_bytes: BigInt(this.cost(item, window))});
      }
      if (next !== sequence(header.allocated) || pending.length > 64) return;
      const ordered = {...header, epoch: header.epoch + 1n};
      const installed = {...record, ordered};
      if (!name) {
        state.directory.push(stream); state.streams[stream] = installed;
        await this.host.save(state);
      } else if (!await this.host.patch({[name]: installed}, {})) return;
      queue.stream = stream;
      const claim: Claim = {queue, record: installed};
      const frame: Frame = {tag: 'QueueResume', value: {stream: record.id!, history, branch: this.branch,
        binding: {generation: fixedId(state.generation), token: fixedId(queue.token)}, epoch: ordered.epoch,
        settled: opt(ordered.settled), allocated: opt(ordered.allocated), genesis: ordered.genesis, pending}};
      return {claim, frame};
    });
    if (!this.host.current()) return;
    if (!prepared) { await this.host.fail(); return; }
    if (!prepared.frame) {
      await this.retire(prepared.claim);
      return;
    }
    this.claiming = prepared.claim;
    this.owners.set(queue, prepared.claim);
    this.host.send(prepared.frame);
  }
  private cost(item: Item, window: SendWindow): number {
    return startCost(item.record.args.length, 69 + item.record.want.identity.length, window.frameMax);
  }
  private *eligible(claim: Claim): Generator<Item> {
    if (claim.handle === undefined || claim.blocked || !this.limits) return;
    const h = claim.record.ordered;
    let available = BigInt(Math.min(64, this.limits.positions)) - (sequence(h.allocated) - sequence(h.settled));
    for (const item of claim.queue.items) {
      if (!item.durable || item.record.delivery || item.record.retained) break;
      if (unrecovered(item.record.want)) {
        if (item === claim.queue.items.first && item.inFlight === undefined && !item.record.sent) yield item;
        break;
      }
      if (item.inFlight !== undefined) continue;
      if (item.record.position === undefined && available-- <= 0n) break;
      yield item;
    }
  }
  demand(want: WindowWant, window?: SendWindow): WindowWant {
    if (!window) return want;
    let {calls, byte_count, head_bytes} = want;
    // The target covers outstanding sends as well as work waiting for credit.
    for (const {item} of this.sends.values()) {
      if (calls >= callsMax) break;
      calls++;
      byte_count += BigInt(this.cost(item, window));
    }
    // Request backing while the Place is admitting fresh handles. The grant
    // and all ownership checks still precede allocation and numbering.
    for (const queue of this.opening) {
      if (this.owners.get(queue)?.handle !== undefined || this.owners.get(queue)?.blocked) continue;
      const item = queue.items.first;
      if (!item?.durable || item.record.retained || item.record.delivery || calls >= callsMax) continue;
      const size = this.cost(item, window);
      const room = window.available();
      if (item.record.args.length > window.argumentMax || size > window.itemMax) continue;
      calls++;
      byte_count += BigInt(size);
      if (room.calls < BigInt(calls) || room.bytes < byte_count) head_bytes ||= size;
    }
    for (const claim of this.owners.values()) for (const item of this.eligible(claim)) {
      if (calls >= callsMax) break;
      const size = this.cost(item, window);
      if (item.record.args.length > window.argumentMax || size > window.itemMax) break;
      calls++; byte_count += BigInt(size); head_bytes ||= size;
    }
    return {calls, byte_count, head_bytes};
  }
  cursors(limit = 64): SettledCursor[] {
    const out: SettledCursor[] = [];
    for (const claim of this.owners.values()) if (out.length < limit && claim.handle !== undefined && claim.cursor !== undefined) {
      out.push({epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor});
      claim.cursor = undefined;
    }
    return out;
  }

  async pump(window: SendWindow): Promise<void> {
    const owed = [...this.host.queues.owned()].flatMap(queue => {
      const prefix: Item[] = [];
      for (const item of queue.items) {
        if (!item.record.delivery) break;
        prefix.push(item);
      }
      return prefix;
    });
    if (owed.length) {
      for (const {queue} of owed) {
        const owner = this.owners.get(queue);
        if (owner?.retired || owner?.handle !== undefined) continue;
        if (!owner && !this.claiming) await this.claim(queue, window);
        return;
      }
      owed.sort((a, b) => {
        const x = a.record.delivery!, y = b.record.delivery!;
        return x.unit === y.unit ? x.index - y.index : x.unit < y.unit ? -1 : 1;
      });
      const unit = owed.filter(item => item.record.delivery!.unit === owed[0].record.delivery!.unit);
      if (!await this.receipt(unit, () => this.host.recovered(unit))) await this.host.fail();
      else { await this.host.resubscribe(); this.host.pump(); }
      return;
    }
    const queues = [...this.host.queues.owned()].filter(queue => queue.items.first?.durable);
    for (const queue of queues) if (this.owners.get(queue)?.retired) {
      this.owners.delete(queue);
      queue.stream = undefined;
    }
    // Place a bounded group of new queues together. Already placed queues can
    // spend their grant while these control exchanges are in flight.
    if (!this.opening.size) {
      for (const queue of queues) {
        if (!this.owners.has(queue)) this.opening.add(queue);
        if (this.opening.size === 64) break;
      }
    }
    if (!this.claiming) {
      const next = [...this.opening].find(queue => queues.includes(queue) && !this.owners.has(queue));
      if (next) await this.claim(next, window);
      else this.opening.clear();
    }
    let batch: Array<{claim: Claim; item: Item}> = [], size = 0;
    for (const queue of queues) {
      const claim = this.owners.get(queue);
      if (!claim || this.opening.has(queue)) continue;
      for (const item of this.eligible(claim)) {
        const slot = item.call.binding?.slot;
        if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
          if (item !== queue.items.first) break;
          await this.host.queues.refuse(item.call, {tag: 'Failed', value: {tag: 'Gone'}});
          break;
        }
        const price = this.cost(item, window);
        const length = item.record.args.length;
        if (length > window.argumentMax || price > window.itemMax) {
          if (item.record.position === undefined) {
            item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
              new WindowRefused(price, window.itemMax));
            await this.host.queues.refuse(item.call, 'WindowRefused');
          }
          break;
        }
        if (batch.length && (size + price + callHeader > window.frameMax || batch.length === callsMax)) {
          if (!await this.issue(batch, window)) return;
          batch = []; size = 0;
        }
        const {calls, bytes} = window.available();
        if (BigInt(batch.length + 1) > calls || BigInt(size + price) > bytes) break;
        batch.push({claim, item}); size += price;
      }
    }
    if (batch.length) await this.issue(batch, window);
    if (!this.opening.size && !this.claiming && queues.some(queue => !this.owners.has(queue))) this.host.pump();
  }
  private async issue(batch: Array<{claim: Claim; item: Item}>, window: SendWindow): Promise<boolean> {
    const saved = await this.host.transact(async state => {
      const edits: Record<string, Stored> = {}, records: Record<string, Claim['record']> = {};
      const starts: CallStart[] = [], issued: Issued[] = [];
      const id = window.nextSend;
      for (const [index, {claim, item}] of batch.entries()) {
        const name = claim.queue.stream!;
        if (!records[name]) {
          if (!this.authority(state, claim)) return;
          records[name] = {...claim.record, sent: true, ordered: {...claim.record.ordered}};
        }
        const ordered = records[name].ordered, r = item.record, once = unrecovered(r.want);
        const position = once ? id + BigInt(index) : r.position ?? sequence(ordered.allocated);
        if (position > maxU64 || !state.queue[item.key]) return;
        if (!once && r.position === undefined) ordered.allocated = position;
        edits[item.key] = once ? {...r, sent: true} : {...r, position};
        const remaining = r.deadlineMs === undefined ? this.host.deadline() :
          Math.max(0, Math.min(this.host.deadline(), r.at + r.deadlineMs - this.host.clock()));
        starts.push({tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
          handle: claim.handle!, epoch: ordered.epoch, key: entryKey(r.want), position, slot: item.call.binding?.slot ?? 0xffffffff,
          deadline_ms: remaining, arg: r.args, trace: {tag: 'None'}}]});
        issued.push({claim, item, position});
      }
      if (!await this.host.patch(records, edits)) return;
      for (const [index, entry] of issued.entries()) {
        const {item, claim} = entry, send = id + BigInt(index);
        claim.record = records[claim.queue.stream!];
        item.record = edits[item.key]; item.inFlight = send;
        this.sends.set(send, entry);
      }
      this.host.queues.dispatched(issued.map(row => row.item));
      return starts;
    });
    if (!this.host.current()) return false;
    if (!saved) { await this.host.fail(); return false; }
    for (const frame of window.frames(saved)) {
      if (frame.tag === 'Call') {
        const used = frame.values[0].reduce((n, start) => n + startHeader(start) + start.values[1].arg.length, callHeader);
        frame.values[1] = this.cursors(Math.min(64, Math.floor((window.frameMax - used) / 24)));
      }
      this.host.send(frame);
    }
    return true;
  }
  private authority(state: Installation, claim: Claim, localRetirement = false): boolean {
    const current = state.streams[claim.queue.stream!];
    if (!this.host.current() || !this.history || !current?.ordered || !claim.queue.lease) return false;
    const historyMatches = sameStore(this.history, current.ordered.history) && current.ordered.branch === this.branch;
    return (localRetirement && claim.retired || historyMatches && !current.retired) &&
      sameCaller(state.caller, this.host.caller()) && sameCaller(current.caller, state.caller) &&
      current.ordered.token === claim.queue.token && current.ordered.epoch === claim.record.ordered.epoch &&
      this.owners.get(claim.queue) === claim;
  }
  async control(frame: Incoming): Promise<void> {
    if (frame.tag === 'Revoked') {
      const issued = this.sends.get(frame.value);
      if (!issued) { await this.host.fail(); return; }
      this.sends.delete(frame.value);
      if (issued.item.inFlight === frame.value) issued.item.inFlight = undefined;
      if (this.owners.get(issued.claim.queue) === issued.claim) this.owners.delete(issued.claim.queue);
      this.host.pump(); return;
    }
    const claim = this.claiming;
    const [stream, epoch, status] = frame.values;
    if (!claim || streamHex(stream) !== claim.queue.stream || epoch !== claim.record.ordered.epoch) { await this.host.fail(); return; }
    this.claiming = undefined;
    if (status.tag === 'QueueFull' || status.tag === 'TooEarly') {
      claim.blocked = true;
      this.host.retry(status.tag === 'TooEarly' ? Math.max(1, Number(status.value - this.host.now())) : 25, () => {
        if (this.owners.get(claim.queue) === claim) this.owners.delete(claim.queue);
        this.host.pump();
      });
    } else if (status.tag === 'HistoryMissing') {
      claim.retired = true;
      await this.retire(claim, claim.record.ordered.genesis);
    } else if (status.tag === 'QueueCapacity') {
      const [position, request, reply] = status.values;
      if (position <= (claim.record.ordered.settled ?? -1n) || position > (claim.record.ordered.allocated ?? -1n)) {
        await this.host.fail(); return;
      }
      claim.blocked = true;
      this.host.capacity(claim.queue.stream!, position, request, reply);
    } else if (status.tag === 'Owned') {
      const [handle, c, q] = status.values, h = claim.record.ordered;
      if (numberOf(c) !== (h.settled ?? -1n) || numberOf(q) < numberOf(c) || numberOf(q) > (h.allocated ?? -1n)) {
        await this.host.fail(); return;
      }
      const installed = await this.host.transact(async state => {
        if (!this.authority(state, claim)) return false;
        const record = {...claim.record, ordered: {...h, genesis: false}};
        if (!await this.host.patch({[claim.queue.stream!]: record}, {})) return false;
        claim.record = record; claim.handle = handle; return true;
      });
      if (!installed) { await this.host.fail(); return; }
      const head = claim.queue.items.first;
      if (head?.record.sent && !head.record.delivery && head.inFlight === undefined) {
        const applied = await this.settle([{claim, item: head, outcome: {tag: 'LocallyUnknown'}}], new Map());
        if (!applied) { await this.host.fail(); return; }
      }
    } else { await this.host.fail(); return; }
    this.host.pump();
  }

  private async retire(claim: Claim, genesisRefused = false): Promise<void> {
    const ambiguous: Array<{claim: Claim; item: Item; outcome: OwedDelivery['outcome']}> = [];
    for (const item of claim.queue.items) {
      if (item.record.delivery) continue;
      if (!item.record.sent && item.record.position === undefined) {
        if (genesisRefused) ambiguous.push({claim, item, outcome: {tag: 'Refused', value: {tag: 'HistoryUnavailable'}}});
        break;
      }
      ambiguous.push({claim, item, outcome: {tag: 'LocallyUnknown'}});
    }
    if (!await this.settle(ambiguous, new Map(), undefined, claim)) { await this.host.fail(); return; }
    this.host.pump();
  }

  // Each wire unit keeps its version and receipt boundary. Only its first
  // durable write is shared with the adjacent, independently validated units.
  async adjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => Promise<boolean>): Promise<boolean | undefined> {
    const through = new Map<Claim, bigint>(), seen = new Set<bigint>();
    const rows: Settlement[] = [], units: Settlement[][] = [];
    for (const [group, frame] of frames.entries()) {
      const unit: Settlement[] = [];
      for (const row of frame.values[6]) {
        const send = this.sends.get(row.send_id);
        if (!send || seen.has(row.send_id) || row.result.tag !== 'Decided') return undefined;
        const {claim, item, position} = send, outcome = row.result.value;
        if (unrecovered(item.record.want) || this.owners.get(claim.queue) !== claim ||
            row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== position ||
            position !== sequence(through.get(claim) ?? claim.record.ordered.settled) ||
            (outcome.tag !== 'Returned' && outcome.tag !== 'Failed')) return undefined;
        try { if (outcome.tag === 'Returned') item.call.validate?.(outcome.value); }
        catch { return undefined; }
        seen.add(row.send_id);
        through.set(claim, position);
        const settlement = {claim, item, outcome, version: frame.values[0], group};
        unit.push(settlement);
        rows.push(settlement);
      }
      units.push(unit);
    }
    if (!await this.settle(rows, through)) return false;
    for (const id of seen) {
      this.sends.get(id)!.item.inFlight = undefined;
      this.sends.delete(id);
    }
    for (const [i, unit] of units.entries()) {
      for (const {item, outcome, version} of unit) this.host.queues.publish(item, outcome, version!);
      this.staged = unit.map(row => row.item);
      if (!await publish(frames[i])) return false;
    }
    return true;
  }

  async answers(rows: readonly QueueReply[], version: bigint): Promise<boolean> {
    const through = new Map<Claim, bigint>(), retired = new Set<bigint>(), ambiguous = new Set<Claim>();
    const terminal: Array<{claim: Claim; item: Item; outcome: OwedDelivery['outcome']}> = [];
    this.staged = [];
    try {
      for (const row of rows) {
        const send = this.sends.get(row.send_id);
        if (!send || retired.has(row.send_id)) return false;
        retired.add(row.send_id);
        const {item, claim} = send, result = row.result;
        if (row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== send.position) return false;
        if (this.owners.get(claim.queue) !== claim) continue;
        const once = unrecovered(item.record.want);
        if (result.tag === 'Settled') {
          if (once || row.position > (claim.record.ordered.settled ?? -1n) || row.position > result.value) return false;
          continue;
        }
        if ((result.tag === 'RetryOnce' || result.tag === 'OnceDecided') !== once) return false;
        if (result.tag === 'RetryNumbered') {
          if (result.value.tag === 'Refused' && result.value.value.tag === 'RequestMismatch') {
            if (this.mismatch) return false;
            this.mismatch = send;
          }
          continue;
        }
        const outcome = result.value;
        if (once && (result.tag === 'RetryOnce' || outcome.tag === 'InDoubt' || outcome.tag === 'Abandoned')) {
          ambiguous.add(claim);
          continue;
        }
        if (outcome.tag === 'InDoubt' || outcome.tag === 'Abandoned') return false;
        if (!once) {
          const settled = through.get(claim) ?? claim.record.ordered.settled;
          if (settled !== undefined && row.position <= settled) continue;
          if (row.position !== sequence(settled)) return false;
          through.set(claim, row.position);
        }
        if (outcome.tag === 'Returned') item.call.validate?.(outcome.value);
        terminal.push({claim, item, outcome});
      }
    } catch { return false; }
    if (terminal.length && !await this.settle(terminal, through, version)) return false;
    this.staged = terminal.map(({item}) => item);
    for (const {item, outcome} of terminal) this.host.queues.publish(item, outcome, version);
    if (this.mismatch) this.host.queues.publish(this.mismatch.item, {tag: 'Refused', value: {tag: 'RequestMismatch'}}, version);
    for (const id of retired) {
      const {item} = this.sends.get(id)!;
      if (item.inFlight === id) item.inFlight = undefined;
      this.sends.delete(id);
    }
    for (const claim of ambiguous) this.owners.delete(claim.queue);
    if (!terminal.length) this.host.pump();
    return true;
  }

  private async settle(rows: readonly Settlement[],
    through: Map<Claim, bigint>, version?: bigint, retiring?: Claim): Promise<boolean> {
    return !!await this.host.transact(async state => {
      const edits: Record<string, Stored | null> = {}, records: Record<string, StreamRecord> = {};
      if (retiring) {
        if (!this.authority(state, retiring, true)) return false;
        records[retiring.queue.stream!] = {...retiring.record, retired: true};
      }
      let unit = 0n;
      for (const row of Object.values(state.queue)) if (row.delivery && row.delivery.unit >= unit) unit = row.delivery.unit + 1n;
      if (unit > maxU64) return false;
      let lastGroup = 0, index = 0;
      for (const {claim, item, outcome, group = 0, version: frameVersion = version} of rows) {
        if (group !== lastGroup) { index = 0; lastGroup = group; }
        if (unit + BigInt(group) > maxU64) return false;
        const stored = state.queue[item.key];
        if (!this.authority(state, claim, claim === retiring) || !stored || stored.delivery || stored.intent !== item.record.intent ||
            !sameCaller(stored.caller, state.caller) || !this.host.queues.settle(edits, item.key, outcome, frameVersion)) return false;
        edits[item.key] = {...(edits[item.key] ?? stored), delivery: {unit: unit + BigInt(group), index: index++, version: frameVersion, outcome,
          stream: claim.queue.stream!, epoch: claim.record.ordered.epoch}};
      }
      for (const [claim, settled] of through) records[claim.queue.stream!] = {...claim.record, ordered: {...claim.record.ordered, settled}};
      if (!await this.host.patch(records, edits)) return false;
      if (retiring) retiring.record = records[retiring.queue.stream!] as Claim['record'];
      for (const [claim, settled] of through) { claim.record = records[claim.queue.stream!] as Claim['record']; claim.cursor = settled; }
      for (const {item} of rows) item.record = edits[item.key]!;
      return true;
    });
  }

  async handoff(publish: () => boolean): Promise<boolean> {
    const items = this.staged;
    this.staged = [];
    return items.length || this.mismatch ? this.receipt(items, publish) : publish();
  }

  private async receipt(items: readonly Item[], publish: () => boolean): Promise<boolean> {
    return !!await this.host.transact(async state => {
      const edits: Record<string, Stored | null> = {};
      for (const item of items) {
        const claim = this.owners.get(item.queue), stored = state.queue[item.key], debt = stored?.delivery;
        if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(state, claim, true) || !debt ||
            stored.intent !== item.record.intent || !sameCaller(stored.caller, state.caller) ||
            debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
            debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index) return false;
        const {delivery, ...retained} = stored;
        edits[item.key] = stored.retained ? retained : null;
      }
      const mismatch = this.mismatch;
      if (mismatch && (!this.authority(state, mismatch.claim) ||
          state.queue[mismatch.item.key]?.position !== mismatch.position)) return false;
      this.host.queues.present(items);
      if (!publish()) return false;
      if (mismatch) {
        this.mismatch = undefined;
        await this.host.fence(state);
        return true;
      }
      if (!await this.host.patch({}, edits)) return false;
      for (const item of items) this.host.queues.applySettlement(item, edits);
      this.host.pump();
      return true;
    });
  }
}
