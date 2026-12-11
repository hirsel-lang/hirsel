import type {BatchFrame} from './image.js';
import {WindowRefused} from './client-api.js';
import {callHeader, callsMax, entryKey, OrderedFrameScratch, startCost, type SendWindow} from './credit.js';
import {mintStream, unrecovered, type Binding} from './lanes.js';
import {emptyStream, maxU64, sameCaller, streamHex, type Caller, type Installation, type InstallationRows, type MemoryIssueEntry,
  type MemoryLedger, type MemorySettleEntry, type MemorySlot, type OwedDelivery, type QueueHeader, type Stored,
  type StreamRecord} from './persistence.js';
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
  rows<T>(fn: (state: InstallationRows) => T | Promise<T>): T | undefined | Promise<T | undefined>;
  acquireLedger(): MemoryLedger | Promise<undefined> | undefined;
  releaseLedger(): void;
  shareRequest(): boolean;
  save(state: Installation): Promise<void>;
  patch(records: Record<string, StreamRecord>, intents: Record<string, Stored | null>): true | Promise<boolean>;
  send(frame: Frame): void;
  sendOrdered?: (scratch: OrderedFrameScratch, count: number, cursorCount: number) => void;
  pump(): void;
  retry(ms: number, fn: () => void): void;
  fail(): Promise<void>;
  fence(): Promise<void>;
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
  reported?: bigint;
  retired?: boolean;
  // The last item of the contiguous issued prefix. A retry reopens a hole.
  dispatched?: Item;
}
interface Issued {claim: Claim; item: Item; position: bigint; bytes: bigint}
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

export class OrderedDispatch {
  private history?: StoreId;
  private branch = 0;
  private limits?: QueueLimits;
  private readonly owners = new Map<Queue, Claim>();
  private readonly sends = new Map<bigint, Issued>();
  private readonly entryKeys = new WeakMap<Binding, Uint8Array>();
  private sentBytes = 0n;
  private claiming?: Claim;
  private opening = new Set<Queue>();
  private readonly stagedItems: Item[] = [];
  private stagedCount = 0;
  private mismatch?: Issued;
  // Reusable scratch buffers strictly bounded to a single synchronous pump/settle/receipt turn.
  private readonly scratchQueues: Queue[] = [];
  private readonly scratchCandidates: Item[] = [];
  private readonly scratchBatchClaims: Claim[] = [];
  private readonly scratchBatchItems: Item[] = [];
  private readonly scratchBatchPrices: number[] = [];
  private readonly scratchIssueEntries: MemoryIssueEntry[] = [];
  private readonly frameScratch = new OrderedFrameScratch();
  private readonly scratchAllocated = new Map<Claim, bigint | undefined>();
  private readonly scratchThrough = new Map<Claim, bigint>();
  private readonly scratchSeen = new Set<bigint>();
  private readonly scratchRows: Settlement[] = [];
  private readonly scratchUnits: Settlement[][] = [];
  private readonly scratchSettleEntries: MemorySettleEntry[] = [];
  private readonly scratchSettledStreams: string[] = [];
  private readonly scratchSettledPositions: bigint[] = [];
  private readonly scratchReceiptSlots: MemorySlot[] = [];
  private readonly issuedPool: Issued[] = [];
  constructor(private readonly host: Host, private readonly nativeCodec: boolean) {}

  private takeIssued(claim: Claim, item: Item, position: bigint, bytes: bigint): Issued {
    const slot = this.issuedPool.pop();
    if (slot) { slot.claim = claim; slot.item = item; slot.position = position; slot.bytes = bytes; return slot; }
    return {claim, item, position, bytes};
  }

  get inFlight(): number { return this.sends.size; }
  get cursorBuffer(): readonly SettledCursor[] { return this.frameScratch.cursors; }

  open(history: StoreId, branch: number, limits: QueueLimits): void {
    this.history = history; this.branch = branch; this.limits = limits;
  }
  close(): void {
    for (const {item} of this.sends.values()) item.inFlight = undefined;
    this.stagedItems.length = this.stagedCount = 0;
    this.mismatch = undefined; this.sends.clear(); this.owners.clear(); this.opening.clear(); this.claiming = undefined;
    this.sentBytes = 0n;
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
      const claim: Claim = {queue, record: installed, reported: header.settled};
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

  private key(item: Item): Uint8Array {
    const binding = item.call.binding;
    if (!this.nativeCodec || !binding) return entryKey(item.record.want);
    let key = this.entryKeys.get(binding);
    if (!key) this.entryKeys.set(binding, key = entryKey(item.record.want));
    return key;
  }
  private eligible(claim: Claim, out: Item[], limit: number): void {
    const {items} = claim.queue;
    if (claim.handle === undefined || claim.blocked || !this.limits || items.first?.record.delivery) return;
    const h = claim.record.ordered;
    let available = BigInt(Math.min(64, this.limits.positions)) - (sequence(h.allocated) - sequence(h.settled));
    for (let item = items.next(claim.dispatched); item && out.length < limit; item = items.next(item)) {
      if (!item.durable || item.record.delivery || item.record.retained) break;
      if (unrecovered(item.record.want)) {
        if (item === items.first && item.inFlight === undefined && !item.record.sent) out.push(item);
        break;
      }
      if (item.inFlight !== undefined) continue;
      if (item.record.position === undefined && available-- <= 0n) break;
      out.push(item);
    }
  }
  demandInto(want: WindowWant, window?: SendWindow): WindowWant {
    if (!window) return want;
    let {calls, byte_count, head_bytes} = want;
    // The target covers outstanding sends as well as work waiting for credit.
    if (calls + this.sends.size <= callsMax) {
      calls += this.sends.size;
      byte_count += this.sentBytes;
    } else for (const {bytes} of this.sends.values()) {
      if (calls === callsMax) break;
      calls++;
      byte_count += bytes;
    }
    // Request backing while the Place is admitting fresh handles. The grant
    // and all ownership checks still precede allocation and numbering.
    if (this.opening.size) {
      const availCalls = window.availableCalls, availBytes = window.availableBytes;
      for (const queue of this.opening) {
        const claim = this.owners.get(queue);
        if (claim?.handle !== undefined || claim?.blocked) continue;
        const item = queue.items.first;
        if (!item?.durable || item.record.retained || item.record.delivery || calls >= callsMax) continue;
        const size = this.cost(item, window);
        if (item.record.args.length > window.argumentMax || size > window.itemMax) continue;
        calls++;
        byte_count += BigInt(size);
        if (availCalls < BigInt(calls) || availBytes < byte_count) head_bytes ||= size;
      }
    }
    const candidates = this.scratchCandidates;
    candidates.length = 0;
    try {
      for (const claim of this.owners.values()) {
        if (calls >= callsMax) break;
        this.eligible(claim, candidates, callsMax - calls);
        for (let i = 0; i < candidates.length; i++) {
          const item = candidates[i];
          const size = this.cost(item, window);
          if (item.record.args.length > window.argumentMax || size > window.itemMax) break;
          calls++; byte_count += BigInt(size); head_bytes ||= size;
        }
        candidates.length = 0;
      }
    } finally {
      candidates.length = 0;
    }
    want.calls = calls;
    want.byte_count = byte_count;
    want.head_bytes = head_bytes;
    return want;
  }

  demand(want: WindowWant, window?: SendWindow): WindowWant {
    return this.demandInto({calls: want.calls, byte_count: want.byte_count, head_bytes: want.head_bytes}, window);
  }

  fillCursors(limit: number, defer: boolean): number {
    const out = this.frameScratch.cursors;
    let count = 0;
    for (const claim of this.owners.values()) if (count < limit && claim.handle !== undefined && claim.cursor !== undefined) {
      // The next Call can take this cursor while the queue is still running.
      // Release it on drain or before the reported position range fills.
      const span = (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n);
      if (defer && claim.dispatched?.inFlight !== undefined && span < Math.min(64, this.limits!.positions)) continue;
      if (count < out.length) {
        const slot = out[count];
        slot.epoch = claim.record.ordered.epoch; slot.handle = claim.handle; slot.through = claim.cursor;
      } else out.push({epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor});
      count++;
      claim.reported = claim.cursor;
      claim.cursor = undefined;
    }
    return count;
  }

  cursors(limit: number, defer: boolean): SettledCursor[] {
    const out: SettledCursor[] = [];
    for (const claim of this.owners.values()) if (out.length < limit && claim.handle !== undefined && claim.cursor !== undefined) {
      const span = (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n);
      if (defer && claim.dispatched?.inFlight !== undefined && span < Math.min(64, this.limits!.positions)) continue;
      out.push({epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor});
      claim.reported = claim.cursor;
      claim.cursor = undefined;
    }
    return out;
  }

  pump(window: SendWindow): void | Promise<void> {
    const queues = this.scratchQueues;
    queues.length = 0;
    let owed: Item[] | undefined;
    for (const queue of this.host.queues.owned()) {
      const first = queue.items.first;
      if (first?.durable) queues.push(queue);
      if (first?.record.delivery) {
        owed ??= [];
        for (const item of queue.items) {
          if (!item.record.delivery) break;
          owed.push(item);
        }
      }
    }
    if (owed) { queues.length = 0; return this.pumpOwed(owed, window); }
    for (let i = 0; i < queues.length; i++) {
      const queue = queues[i];
      if (this.owners.get(queue)?.retired) { this.owners.delete(queue); queue.stream = undefined; }
    }
    // Place a bounded group of new queues together. Already placed queues can
    // spend their grant while these control exchanges are in flight.
    if (!this.opening.size) {
      for (let i = 0; i < queues.length; i++) {
        if (!this.owners.has(queues[i])) this.opening.add(queues[i]);
        if (this.opening.size === 64) break;
      }
    }
    if (!this.claiming && this.opening.size) {
      let next: Queue | undefined;
      for (const queue of this.opening) if (queues.includes(queue) && !this.owners.has(queue)) { next = queue; break; }
      if (next) {
        const savedQueues = queues.slice(); queues.length = 0;
        return this.claim(next, window).then(() => this.pumpQueues(savedQueues, window, 0));
      }
      this.opening.clear();
    }
    const result = this.pumpQueues(queues, window, 0);
    queues.length = 0;
    return result;
  }
  private async pumpOwed(owed: Item[], window: SendWindow): Promise<void> {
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
    const first = owed[0].record.delivery!.unit;
    const unit = owed.filter(item => item.record.delivery!.unit === first);
    if (!await this.receipt(unit, unit.length, () => this.host.recovered(unit))) await this.host.fail();
    else { await this.host.resubscribe(); this.host.pump(); }
  }
  private finishPumpQueues(queues: readonly Queue[]): void {
    if (!this.opening.size && !this.claiming) {
      for (let i = 0; i < queues.length; i++) if (!this.owners.has(queues[i])) { this.host.pump(); break; }
    }
  }
  private pumpQueues(queues: Queue[], window: SendWindow, startQueue: number): void | Promise<void> {
    const claims = this.scratchBatchClaims, items = this.scratchBatchItems, prices = this.scratchBatchPrices;
    const candidates = this.scratchCandidates;
    let count = 0, size = 0, availCalls = window.availableCalls, availBytes = window.availableBytes;
    try {
      for (let qi = startQueue; qi < queues.length; qi++) {
        const queue = queues[qi], claim = this.owners.get(queue);
        if (!claim || this.opening.has(queue)) continue;
        candidates.length = 0;
        this.eligible(claim, candidates, Math.min(callsMax + 1, Number(availCalls) + 1));
        for (let ci = 0; ci < candidates.length; ci++) {
          const item = candidates[ci], slot = item.call.binding?.slot;
          if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
            if (item !== queue.items.first) break;
            return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi,
              claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, {tag: 'Failed', value: {tag: 'Gone'}});
          }
          const price = this.cost(item, window), length = item.record.args.length;
          if (length > window.argumentMax || price > window.itemMax) {
            if (item.record.position === undefined) {
              item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
                new WindowRefused(price, window.itemMax));
              return this.pumpRefuse(queues === this.scratchQueues ? queues.slice() : queues, window, qi,
                claims.slice(0, count), items.slice(0, count), prices.slice(0, count), size, item, 'WindowRefused');
            }
            break;
          }
          if (count && (size + price + callHeader > window.frameMax || count === callsMax)) {
            const issued = this.issueBatch(claims, items, prices, count, size, window);
            count = size = 0;
            if (issued === false) return;
            if (issued instanceof Promise) {
              const savedQueues = queues === this.scratchQueues ? queues.slice() : queues, rest = candidates.slice(ci);
              return issued.then(ok => ok ? this.pumpContinue(savedQueues, window, qi, claim, rest) : undefined);
            }
            availCalls = window.availableCalls; availBytes = window.availableBytes;
          }
          if (count + 1 > availCalls || size + price > availBytes) break;
          claims[count] = claim; items[count] = item; prices[count] = price;
          count++; size += price;
        }
        candidates.length = 0;
      }
      if (count) {
        const issued = this.issueBatch(claims, items, prices, count, size, window);
        count = 0;
        if (issued instanceof Promise) {
          const savedQueues = queues === this.scratchQueues ? queues.slice() : queues;
          return issued.then(() => this.finishPumpQueues(savedQueues));
        }
      }
      this.finishPumpQueues(queues);
    } finally { claims.length = items.length = prices.length = candidates.length = 0; }
  }
  private async pumpRefuse(queues: Queue[], window: SendWindow, qi: number, claims: Claim[], items: Item[],
    prices: number[], size: number, item: Item, why: string | {tag: 'Failed'; value: {tag: 'Gone'}}): Promise<void> {
    await this.host.queues.refuse(item.call, why);
    if (items.length && !await this.issueBatch(claims, items, prices, items.length, size, window)) return;
    await this.pumpQueues(queues, window, qi + 1);
  }
  private async pumpContinue(queues: Queue[], window: SendWindow, qi: number, claim: Claim, rest: Item[]): Promise<void> {
    const claims: Claim[] = [], items: Item[] = [], prices: number[] = [];
    let size = 0, availCalls = window.availableCalls, availBytes = window.availableBytes;
    for (const item of rest) {
      const slot = item.call.binding?.slot;
      if (item.record.position === undefined && slot !== undefined && this.host.gone(slot)) {
        if (item !== claim.queue.items.first) break;
        await this.host.queues.refuse(item.call, {tag: 'Failed', value: {tag: 'Gone'}}); break;
      }
      const price = this.cost(item, window), length = item.record.args.length;
      if (length > window.argumentMax || price > window.itemMax) {
        if (item.record.position === undefined) {
          item.call.reject(length > window.argumentMax ? new WindowRefused(length, window.argumentMax) :
            new WindowRefused(price, window.itemMax));
          await this.host.queues.refuse(item.call, 'WindowRefused');
        }
        break;
      }
      if (items.length && (size + price + callHeader > window.frameMax || items.length === callsMax)) {
        if (!await this.issueBatch(claims, items, prices, items.length, size, window)) return;
        claims.length = items.length = prices.length = size = 0;
        availCalls = window.availableCalls; availBytes = window.availableBytes;
      }
      if (items.length + 1 > availCalls || size + price > availBytes) break;
      claims.push(claim); items.push(item); prices.push(price); size += price;
    }
    if (items.length && !await this.issueBatch(claims, items, prices, items.length, size, window)) return;
    await this.pumpQueues(queues, window, qi + 1);
  }
  private issueBatch(claims: readonly Claim[], items: readonly Item[], prices: readonly number[], count: number,
    totalCost: number, window: SendWindow): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired instanceof Promise) return acquired.then(() => this.host.fail().then(() => false));
    if (acquired) {
      const ledger = acquired, entries = this.scratchIssueEntries, fs = this.frameScratch;
      const {handles, epochs, keys, positions, slots, deadlines, args, onces} = fs;
      const allocatedMap = this.scratchAllocated;
      let ok = true, physical = callHeader, positionInFrame = window.nextSend;
      const id = positionInFrame, defaultDeadline = this.host.deadline();
      let singleClaim: Claim | undefined, singleAllocated: bigint | undefined, multiClaims = false, nowClock: number | undefined;
      try {
        for (let i = 0; i < count; i++) {
          const claim = claims[i], item = items[i], name = claim.queue.stream!;
          let allocated: bigint | undefined;
          if (claim === singleClaim) allocated = singleAllocated;
          else if (multiClaims && allocatedMap.has(claim)) allocated = allocatedMap.get(claim);
          else {
            if (!this.authority(ledger, claim)) { ok = false; break; }
            allocated = claim.record.ordered.allocated;
            if (!singleClaim) { singleClaim = claim; singleAllocated = allocated; }
            else {
              if (!multiClaims) { multiClaims = true; allocatedMap.set(singleClaim, singleAllocated); }
              allocatedMap.set(claim, allocated);
            }
          }
          const r = item.record, once = unrecovered(r.want);
          const position = once ? positionInFrame : r.position ?? sequence(allocated);
          positionInFrame++;
          if (position > maxU64) { ok = false; break; }
          const slot = ledger.slot(r.queue, r.order, item.memorySlot);
          if (!slot || slot.intent !== r.intent) { ok = false; break; }
          item.memorySlot = slot;
          const allocate = !once && r.position === undefined;
          if (allocate) { if (multiClaims) allocatedMap.set(claim, position); else singleAllocated = position; }
          if (i < entries.length) {
            const e = entries[i];
            e.stream = name; e.slot = slot; e.position = position; e.once = once; e.allocate = allocate;
          } else entries.push({stream: name, slot, position, once, allocate});
          const key = this.key(item);
          handles[i] = claim.handle!; epochs[i] = claim.record.ordered.epoch; keys[i] = key; positions[i] = position;
          slots[i] = item.call.binding?.slot ?? 0xffffffff;
          deadlines[i] = r.deadlineMs === undefined ? defaultDeadline
            : Math.max(0, Math.min(defaultDeadline, r.at + r.deadlineMs - (nowClock ??= this.host.clock())));
          args[i] = r.args; onces[i] = once;
          physical += 52 + key.length + r.args.length;
        }
        if (ok) {
          ledger.commitIssue(entries, count);
          let sendId = id;
          for (let i = 0; i < count; i++) {
            const claim = claims[i], item = items[i], e = entries[i], bytes = BigInt(prices[i]);
            claim.record.sent = true;
            if (e.allocate) claim.record.ordered.allocated = e.position;
            if (!e.once) { claim.dispatched = item; (item.record as {position?: bigint}).position = e.position; }
            else (item.record as {sent?: true}).sent = true;
            item.inFlight = sendId;
            this.sends.set(sendId++, this.takeIssued(claim, item, e.position, bytes));
            this.sentBytes += bytes;
          }
          this.host.queues.dispatched(items, count);
        }
      } finally {
        if (multiClaims) allocatedMap.clear();
        for (let i = 0; i < count && i < entries.length; i++) entries[i].slot = undefined as unknown as MemorySlot;
        this.host.releaseLedger();
      }
      if (!this.host.current()) { fs.clearRefs(); return false; }
      if (!ok) { fs.clearRefs(); return this.host.fail().then(() => false); }
      if (this.host.sendOrdered && physical <= window.frameMax) {
        window.spendOrdered(count, totalCost);
        const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
        this.host.sendOrdered(fs, count, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
        fs.clearRefs(); return true;
      }
      const starts: CallStart[] = new Array(count);
      for (let i = 0; i < count; i++) starts[i] = {tag: onces[i] ? 'OnceStart' : 'NumberedStart', values: [args[i].length, {
        handle: handles[i], epoch: epochs[i], key: keys[i], position: positions[i],
        slot: slots[i], deadline_ms: deadlines[i], arg: args[i], trace: {tag: 'None'}}]};
      fs.clearRefs();
      for (const frame of window.frames(starts, room => this.cursors(room, false))) this.host.send(frame);
      return true;
    }
    const batchItems = items === this.scratchBatchItems ? items.slice(0, count) : items;
    const batchClaims = claims === this.scratchBatchClaims ? claims.slice(0, count) : claims;
    const batchPrices = prices === this.scratchBatchPrices ? prices.slice(0, count) : prices;
    const save = this.host.rows(state => {
      const edits: Record<string, Stored> = {}, records: Record<string, Claim['record']> = {};
      const starts: CallStart[] = [], issued: Issued[] = [];
      const id = window.nextSend;
      let positionInFrame = id;
      for (let i = 0; i < count; i++) {
        const claim = batchClaims[i], item = batchItems[i], price = batchPrices[i];
        const name = claim.queue.stream!;
        if (!records[name]) {
          if (!this.authority(state, claim)) return;
          records[name] = {...claim.record, sent: true, ordered: {...claim.record.ordered}};
        }
        const ordered = records[name].ordered, r = item.record, once = unrecovered(r.want);
        const position = once ? positionInFrame : r.position ?? sequence(ordered.allocated);
        positionInFrame++;
        if (position > maxU64 || !state.intent(item.key)) return;
        if (!once && r.position === undefined) ordered.allocated = position;
        edits[item.key] = once ? {...r, sent: true} : {...r, position};
        const remaining = r.deadlineMs === undefined ? this.host.deadline() :
          Math.max(0, Math.min(this.host.deadline(), r.at + r.deadlineMs - this.host.clock()));
        starts.push({tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
          handle: claim.handle!, epoch: ordered.epoch, key: this.key(item), position, slot: item.call.binding?.slot ?? 0xffffffff,
          deadline_ms: remaining, arg: r.args, trace: {tag: 'None'}}]});
        issued.push({claim, item, position, bytes: BigInt(price)});
      }
      const commit = () => {
        let send = id;
        for (const entry of issued) {
          const {item, claim} = entry;
          claim.record = records[claim.queue.stream!];
          if (!unrecovered(item.record.want)) claim.dispatched = item;
          item.record = edits[item.key]; item.inFlight = send;
          this.sends.set(send++, entry);
          this.sentBytes += entry.bytes;
        }
        this.host.queues.dispatched(batchItems, count);
        return starts;
      };
      const committed = this.host.patch(records, edits);
      return committed === true ? commit() : committed.then(ok => ok ? commit() : undefined);
    });
    const send = (saved: CallStart[] | undefined) => {
      if (!this.host.current()) return false;
      if (!saved) return this.host.fail().then(() => false);
      for (const frame of window.frames(saved, room => this.cursors(room, false))) this.host.send(frame);
      return true;
    };
    return save instanceof Promise ? save.then(send) : send(save);
  }
  private authority(state: Pick<InstallationRows, 'caller' | 'stream'>, claim: Claim, localRetirement = false): boolean {
    const current = state.stream(claim.queue.stream!);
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
      this.forgetSend(frame.value, issued);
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
      const installed = await this.host.rows(async state => {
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

  private deliverAdjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => boolean | Promise<boolean>,
    seen: Iterable<bigint>, units: readonly Settlement[][], unitCount: number, startIndex: number): boolean | Promise<boolean> {
    if (startIndex === 0) {
      for (const id of seen) this.forgetSend(id, this.sends.get(id)!);
    }
    for (let i = startIndex; i < unitCount; i++) {
      const unit = units[i];
      this.stagedCount = unit.length;
      for (let j = 0; j < unit.length; j++) {
        const {item, outcome, version} = unit[j];
        this.host.queues.publish(item, outcome, version!);
        this.stagedItems[j] = item;
      }
      const published = publish(frames[i]);
      if (published === false) return false;
      if (published instanceof Promise) {
        const remainingUnits = units === this.scratchUnits
          ? units.slice(i + 1, unitCount).map(u => u.slice())
          : units.slice(i + 1, unitCount);
        const remainingFrames = frames.slice(i + 1);
        return published.then(ok => ok
          ? this.deliverAdjacent(remainingFrames, publish, [], remainingUnits, remainingUnits.length, 0) : false);
      }
    }
    return true;
  }

  // Each wire unit keeps its version and receipt boundary. Only its first
  // durable write is shared with the adjacent, independently validated units.
  adjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => boolean | Promise<boolean>): boolean | undefined | Promise<boolean | undefined> {
    const through = this.scratchThrough, seen = this.scratchSeen;
    const rows = this.scratchRows, units = this.scratchUnits;
    through.clear(); seen.clear(); rows.length = 0;
    const unitCount = frames.length;
    try {
      for (let group = 0; group < unitCount; group++) {
        const frame = frames[group];
        let unit = units[group];
        if (unit) unit.length = 0;
        else units[group] = unit = [];
        const frameRows = frame.values[6];
        for (let r = 0; r < frameRows.length; r++) {
          const row = frameRows[r];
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
      }
      const settled = this.settle(rows, through);
      if (settled === true) return this.deliverAdjacent(frames, publish, seen, units, unitCount, 0);
      if (settled === false) return false;
      const seenCopy = [...seen];
      const unitsCopy: Settlement[][] = new Array(unitCount);
      for (let i = 0; i < unitCount; i++) unitsCopy[i] = units[i].slice();
      return settled.then(ok => ok ? this.deliverAdjacent(frames, publish, seenCopy, unitsCopy, unitCount, 0) : false);
    } finally {
      through.clear(); seen.clear(); rows.length = 0;
      for (let i = 0; i < unitCount && i < units.length; i++) units[i].length = 0;
    }
  }

  async answers(rows: readonly QueueReply[], version: bigint): Promise<boolean> {
    const through = new Map<Claim, bigint>(), retired = new Set<bigint>(), ambiguous = new Set<Claim>();
    const terminal: Array<{claim: Claim; item: Item; outcome: OwedDelivery['outcome']}> = [];
    this.stagedItems.length = this.stagedCount = 0;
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
          claim.dispatched = undefined;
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
    if (terminal.length) {
      const settled = this.settle(terminal, through, version);
      if (settled !== true && !await settled) return false;
    }
    this.stagedCount = terminal.length;
    for (let i = 0; i < terminal.length; i++) {
      const {item, outcome} = terminal[i];
      this.stagedItems[i] = item;
      this.host.queues.publish(item, outcome, version);
    }
    if (this.mismatch) this.host.queues.publish(this.mismatch.item, {tag: 'Refused', value: {tag: 'RequestMismatch'}}, version);
    for (const id of retired) {
      this.forgetSend(id, this.sends.get(id)!);
    }
    for (const claim of ambiguous) this.owners.delete(claim.queue);
    if (!terminal.length) this.host.pump();
    return true;
  }

  private forgetSend(id: bigint, issued: Issued): void {
    if (issued.item.inFlight === id) issued.item.inFlight = undefined;
    this.sends.delete(id);
    this.sentBytes -= issued.bytes;
    if (issued !== this.mismatch && this.issuedPool.length < callsMax) {
      issued.claim = undefined as unknown as Claim; issued.item = undefined as unknown as Item;
      this.issuedPool.push(issued);
    }
  }

  private settle(rows: readonly Settlement[],
    through: Map<Claim, bigint>, version?: bigint, retiring?: Claim): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired instanceof Promise) return acquired.then(() => false);
    if (acquired) {
      const ledger = acquired;
      const entries = this.scratchSettleEntries;
      const settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
      let ok = true, entryCount = 0, settledCount = 0;
      try {
        if (retiring && !this.authority(ledger, retiring, true)) ok = false;
        const unit = ok ? ledger.nextDeliveryUnit(rows.length ? rows[rows.length - 1].group ?? 0 : 0) : 0n;
        if (ok && unit > maxU64) ok = false;
        if (!ok) return false;
        let groupUnit = unit, lastGroup = 0, index = 0, checked: Claim | undefined;
        for (let i = 0; i < rows.length; i++) {
          const {claim, item, outcome, group = 0, version: frameVersion = version} = rows[i];
          if (group !== lastGroup) {
            groupUnit = unit + BigInt(group);
            if (groupUnit > maxU64) { ok = false; break; }
            index = 0; lastGroup = group;
          }
          if (claim !== checked) {
            if (!this.authority(ledger, claim, claim === retiring)) { ok = false; break; }
            checked = claim;
          }
          const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
          if (!slot || slot.delivery || slot.intent !== item.record.intent || !sameCaller(slot.caller, ledger.caller)) { ok = false; break; }
          const retained = this.host.queues.retainedFailure(item, outcome, frameVersion);
          if (retained === undefined) { ok = false; break; }
          item.memorySlot = slot;
          const delivery: OwedDelivery = {
            unit: groupUnit, index: index++, version: frameVersion, outcome,
            stream: claim.queue.stream!, epoch: claim.record.ordered.epoch,
          };
          if (entryCount < entries.length) {
            const e = entries[entryCount];
            e.slot = slot; e.delivery = delivery; e.retained = retained === null ? undefined : retained;
          } else entries.push(retained === null ? {slot, delivery} : {slot, delivery, retained});
          entryCount++;
        }
        if (ok) {
          for (const [claim, settled] of through) {
            settledStreams[settledCount] = claim.queue.stream!;
            settledPositions[settledCount] = settled;
            settledCount++;
          }
          ledger.commitSettle(entries, settledStreams, settledPositions, this.host.shareRequest(), retiring?.queue.stream, entryCount, settledCount);
          if (retiring) retiring.record.retired = true;
          for (const [claim, settled] of through) {
            claim.record.ordered.settled = settled;
            claim.cursor = settled;
          }
          for (let i = 0; i < entryCount; i++) {
            const record = rows[i].item.record as {delivery?: OwedDelivery; retained?: Stored['retained']};
            record.delivery = entries[i].delivery;
            if (entries[i].retained) record.retained = entries[i].retained;
          }
        }
      } finally {
        for (let i = 0; i < entryCount; i++) {
          entries[i].slot = undefined as unknown as MemorySlot;
          entries[i].delivery = undefined as unknown as OwedDelivery; entries[i].retained = undefined;
        }
        settledStreams.length = settledPositions.length = 0;
        this.host.releaseLedger();
      }
      return ok;
    }
    const savedRows = rows === this.scratchRows ? rows.slice() : rows;
    const savedThrough = through === this.scratchThrough ? new Map(through) : through;
    const write = this.host.rows(state => {
      const edits: Record<string, Stored | null> = {}, records: Record<string, StreamRecord> = {};
      if (retiring) {
        if (!this.authority(state, retiring, true)) return false;
        records[retiring.queue.stream!] = {...retiring.record, retired: true};
      }
      const unit = state.nextDeliveryUnit(savedRows.at(-1)?.group ?? 0);
      if (unit > maxU64) return false;
      let groupUnit = unit, lastGroup = 0, index = 0, checked: Claim | undefined;
      for (const {claim, item, outcome, group = 0, version: frameVersion = version} of savedRows) {
        if (group !== lastGroup) {
          groupUnit = unit + BigInt(group);
          if (groupUnit > maxU64) return false;
          index = 0;
          lastGroup = group;
        }
        if (claim !== checked) {
          if (!this.authority(state, claim, claim === retiring)) return false;
          checked = claim;
        }
        const stored = state.intent(item.key);
        if (!stored || stored.delivery || stored.intent !== item.record.intent ||
            !sameCaller(stored.caller, state.caller) || !this.host.queues.settleItem(edits, item, outcome, frameVersion)) return false;
        edits[item.key] = {...(edits[item.key] ?? item.record), delivery: {unit: groupUnit, index: index++, version: frameVersion, outcome,
          stream: claim.queue.stream!, epoch: claim.record.ordered.epoch}};
      }
      for (const [claim, settled] of savedThrough) records[claim.queue.stream!] = {...claim.record, ordered: {...claim.record.ordered, settled}};
      const commit = () => {
        if (retiring) retiring.record = records[retiring.queue.stream!] as Claim['record'];
        for (const [claim, settled] of savedThrough) { claim.record = records[claim.queue.stream!] as Claim['record']; claim.cursor = settled; }
        for (const {item} of savedRows) item.record = edits[item.key]!;
        return true;
      };
      const committed = this.host.patch(records, edits);
      return committed === true ? commit() : committed.then(ok => ok && commit());
    });
    return write instanceof Promise ? write.then(ok => ok === true) : write === true;
  }

  handoff(publish: () => boolean): boolean | Promise<boolean> {
    const count = this.stagedCount;
    this.stagedCount = 0;
    if (count === 0 && !this.mismatch) return publish();
    return this.receipt(this.stagedItems, count, publish);
  }

  private receipt(items: readonly Item[], count: number, publish: () => boolean): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired instanceof Promise) {
      if (items === this.stagedItems) this.stagedItems.length = 0;
      return acquired.then(() => false);
    }
    if (acquired) {
      const ledger = acquired;
      const slots = this.scratchReceiptSlots;
      let unlocked = false;
      try {
        for (let i = 0; i < count; i++) {
          const item = items[i], claim = this.owners.get(item.queue);
          const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot), debt = slot?.delivery;
          if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(ledger, claim, true) || !slot || !debt ||
              slot.intent !== item.record.intent || !sameCaller(slot.caller, ledger.caller) ||
              debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
              debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index) return false;
          slots[i] = slot;
        }
        const mismatch = this.mismatch;
        if (mismatch) {
          const slot = ledger.slot(mismatch.item.record.queue, mismatch.item.record.order, mismatch.item.memorySlot);
          if (!this.authority(ledger, mismatch.claim) || slot?.position !== mismatch.position) return false;
        }
        this.host.queues.present(items, count);
        if (!publish()) return false;
        if (mismatch) {
          this.mismatch = undefined;
          unlocked = true;
          return this.host.fence().then(() => true).finally(() => this.host.releaseLedger());
        }
        ledger.commitReceipt(slots, count);
        for (let i = 0; i < count; i++) {
          const item = items[i], owner = this.owners.get(item.queue);
          if (owner?.dispatched === item) owner.dispatched = undefined;
          if (item.record.retained) delete (item.record as {delivery?: OwedDelivery}).delivery;
          this.host.queues.applyMemorySettlement(item, item.record.retained);
        }
        this.host.pump();
        return true;
      } finally {
        slots.length = 0;
        if (items === this.stagedItems) this.stagedItems.length = 0;
        if (!unlocked) this.host.releaseLedger();
      }
    }
    const savedItems = items === this.stagedItems ? items.slice(0, count) : items.slice(0, count);
    if (items === this.stagedItems) this.stagedItems.length = 0;
    const write = this.host.rows(state => {
      const edits: Record<string, Stored | null> = {};
      for (const item of savedItems) {
        const claim = this.owners.get(item.queue), stored = state.intent(item.key), debt = stored?.delivery;
        if (!claim || (!claim.retired && claim.handle === undefined) || !this.authority(state, claim, true) || !debt ||
            stored.intent !== item.record.intent || !sameCaller(stored.caller, state.caller) ||
            debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
            debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index) return false;
        if (item.record.retained) {
          const {delivery, ...retained} = item.record;
          edits[item.key] = retained;
        } else edits[item.key] = null;
      }
      const mismatch = this.mismatch;
      if (mismatch && (!this.authority(state, mismatch.claim) ||
          state.intent(mismatch.item.key)?.position !== mismatch.position)) return false;
      this.host.queues.present(savedItems);
      if (!publish()) return false;
      if (mismatch) {
        this.mismatch = undefined;
        return this.host.fence().then(() => true);
      }
      const commit = () => {
        for (const item of savedItems) {
          const owner = this.owners.get(item.queue);
          if (owner?.dispatched === item) owner.dispatched = undefined;
          this.host.queues.applySettlement(item, edits);
        }
        this.host.pump();
        return true;
      };
      const committed = this.host.patch({}, edits);
      return committed === true ? commit() : committed.then(ok => ok && commit());
    });
    return write instanceof Promise ? write.then(ok => ok === true) : write === true;
  }
}
