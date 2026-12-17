import type {BatchFrame} from './image.js';
import {WindowRefused} from './client-api.js';
import {empty} from './fifo.js';
import {callHeader, callsMax, entryKey, OrderedFrameScratch, startCost, type SendWindow} from './credit.js';
import {mintStream} from './lanes.js';
import {emptyStream, maxU64, sameCaller, streamHex, type InstallationRows, type MemoryLedger,
  type MemorySettleEntry, type MemorySlot, type OwedDelivery, type QueueHeader, type Stored, type StreamRecord} from './persistence.js';
import {intentBytes} from './publication-driver.js';
import {idle, OrderedSends, type AdjacentRow, type Claim, type Issued, type Item, type OrderedHost, type Queue, type ReplySettlement} from './queues.js';
import {issueStored, receiptStored, settleStored, type StoredOrderedAccess} from './ordered-store.js';
import type {CallStart, Frame, QueueBinding, QueueLimits, QueueReply, SettledCursor, StoreId, WindowWant} from './protocol/frame.js';
import type {Option} from './protocol/codec.js';

type Incoming = Extract<Frame, {tag: 'QueueReady' | 'Revoked'}>;
const opt = (value?: bigint): Option<bigint> => value === undefined ? {tag: 'None'} : {tag: 'Some', value};
const numberOf = (value: Option<bigint>) => value.tag === 'Some' ? value.value : -1n;
const sequence = (value?: bigint) => (value ?? -1n) + 1n;
const sameStore = (x: StoreId, y: StoreId) => x.hi === y.hi && x.lo === y.lo;
const fixedId = (id: bigint) => Array.from(intentBytes(id)) as QueueBinding['token'];
const makeClaim = (queue: Queue, record: StreamRecord & {ordered: QueueHeader}, reported?: bigint, retired?: boolean): Claim =>
  ({queue, record, owned: false, authEpoch: -1, authBranch: -1, reported, retired, onceInFlight: undefined,
    issueStamp: 0, issueAllocated: undefined, replyStamp: 0, replyThrough: undefined});
export class OrderedDispatch {
  private history?: StoreId; private branch = 0; private limits?: QueueLimits; private mayHaveCursors = false;
  private readonly claimList: Claim[] = []; private readonly sends = new OrderedSends();
  private claiming?: Claim; private opening = new Set<Queue>();
  private stagedItems: Item[] = []; private stagedCount = 0;
  private mismatch?: Issued; private adjacentStamp = 0; private issueStamp = 0;
  private readonly scratchQueues: Queue[] = []; private readonly scratchDemand: Item[] = [];
  private readonly scratchNeedsClaim: Queue[] = [];
  private readonly scratchBatchClaims: Claim[] = []; private readonly scratchBatchItems: Item[] = [];
  // Prices contain no references and only the priced prefix is read.
  private readonly scratchBatchPrices: number[] = [];
  private readonly frameScratch = new OrderedFrameScratch();
  private readonly scratchThrough: Claim[] = []; private readonly scratchRows: (AdjacentRow & Partial<MemorySettleEntry>)[] = [];
  private readonly scratchSettledStreams: string[] = []; private readonly scratchSettledPositions: bigint[] = [];
  private readonly scratchReceiptSlots: MemorySlot[] = [];
  private readonly storedAccess: StoredOrderedAccess = {
    host: undefined as unknown as OrderedHost,
    sends: this.sends,
    authority: (state, claim, localRetirement) => this.authority(state, claim, localRetirement),
    key: item => this.key(item),
    setOnce: (claim, item) => this.setOnce(claim, item),
    cursors: (limit, defer) => this.cursors(limit, defer),
    markCursors: () => { this.mayHaveCursors = true; },
    takeMismatch: () => { const m = this.mismatch; this.mismatch = undefined; return m; },
    peekMismatch: () => this.mismatch,
  };
  constructor(private readonly host: OrderedHost, private readonly nativeCodec: boolean) {
    (this.storedAccess as {host: OrderedHost}).host = host;
  }

  private setOwner(queue: Queue, claim: Claim): void {
    const prev = queue.claim;
    if (prev && prev !== claim) {
      prev.owned = false;
      const idx = this.claimList.indexOf(prev);
      if (idx >= 0) this.claimList[idx] = claim; else this.claimList.push(claim);
    } else if (!prev) this.claimList.push(claim);
    claim.owned = true; queue.claim = claim;
    if (prev?.onceInFlight) this.host.queues.updateScan(queue);
  }
  private deleteOwner(queue: Queue): void {
    const prev = queue.claim;
    if (!prev) return;
    prev.owned = false; queue.claim = undefined;
    if (prev.onceInFlight) this.host.queues.updateScan(queue);
    const idx = this.claimList.indexOf(prev);
    if (idx >= 0) { const last = this.claimList.pop()!; if (idx < this.claimList.length) this.claimList[idx] = last; }
  }
  private setOnce(claim: Claim, item: Item | undefined): void {
    claim.onceInFlight = item;
    if (claim.owned) this.host.queues.updateScan(claim.queue);
  }
  get inFlight(): number { return this.sends.size; }
  get cursorBuffer(): readonly SettledCursor[] { return this.frameScratch.cursors; }
  queueOf(handle: bigint): bigint | undefined {
    for (const claim of this.claimList) if (claim.handle === handle) return claim.queue.token;
  }

  open(history: StoreId, branch: number, limits: QueueLimits): void { this.history = history; this.branch = branch; this.limits = limits; }
  close(): void {
    this.sends.clear();
    for (const claim of this.claimList) {
      claim.owned = false; claim.queue.claim = undefined;
      if (claim.onceInFlight) this.host.queues.updateScan(claim.queue);
    }
    this.mayHaveCursors = false;
    this.claimList.length = 0; this.stagedItems.length = this.stagedCount = 0;
    this.mismatch = undefined; this.opening.clear(); this.claiming = undefined;
    this.history = this.limits = undefined;
  }

  private async claim(queue: Queue, window: SendWindow): Promise<void> {
    const history = this.history, caller = this.host.caller();
    if (!history || !caller) return;
    const prepared = await this.host.transact(async state => {
      if ((!this.host.managed && !sameCaller(state.caller, caller)) || !queue.lease) return;
      const name = queue.stream; let record: StreamRecord, stream: string;
      if (name) {
        stream = name; record = state.streams[stream];
        if (!record?.ordered || record.ordered.token !== queue.token || !sameCaller(record.caller, caller)) return;
      } else {
        const id = mintStream(this.host.now()); stream = streamHex(id);
        if (Object.hasOwn(state.streams, stream)) throw new Error('queue stream collision');
        record = {...emptyStream(caller), id, minter: state.installation, ordered: {token: queue.token, epoch: 0n, genesis: true, history, branch: this.branch}};
      }
      const header = record.ordered!;
      if (header.epoch === maxU64 || (!header.genesis && !this.host.canResume())) return;
      if (!sameStore(header.history, history) || header.branch !== this.branch || record.retired) {
        const claim = makeClaim(queue, {...record, ordered: header}, undefined, true);
        this.setOwner(queue, claim); return {claim};
      }
      let next = sequence(header.settled); const pending = [];
      for (const item of queue.items) {
        const stored = state.queue[item.key];
        if (!stored || stored.managedScope !== item.record.managedScope || !sameCaller(stored.caller, caller) || stored.queue !== queue.token) return;
        if (stored.delivery) {
          const owed = stored.delivery;
          if (owed.stream !== stream || owed.epoch > header.epoch || (stored.position !== undefined && (header.settled === undefined || stored.position > header.settled))) return;
          continue;
        }
        if (stored.position === undefined) continue;
        if (stored.position !== next++) return;
        pending.push({slot: item.call.binding?.slot ?? 0xffffffff, argument_bytes: stored.args.length, request_bytes: BigInt(this.cost(item, window))});
      }
      if (next !== sequence(header.allocated) || pending.length > 64) return;
      const ordered = {...header, epoch: header.epoch + 1n}, installed = {...record, ordered};
      if (!name) { state.directory.push(stream); state.streams[stream] = installed; await this.host.save(state); }
      else if (!await this.host.patch({[name]: installed}, {})) return;
      queue.stream = stream;
      const claim = makeClaim(queue, installed, header.settled);
      const frame: Frame = {tag: 'QueueResume', value: {stream: record.id!, history, branch: this.branch,
        binding: {generation: fixedId(state.generation), token: fixedId(queue.token)}, epoch: ordered.epoch,
        settled: opt(ordered.settled), allocated: opt(ordered.allocated), genesis: ordered.genesis, pending}};
      return {claim, frame};
    });
    if (!this.host.current()) return;
    if (!prepared) { await this.host.fail(); return; }
    if (!prepared.frame) { await this.retire(prepared.claim); return; }
    this.claiming = prepared.claim; this.setOwner(queue, prepared.claim); this.host.send(prepared.frame);
  }
  private cost(item: Item, window: SendWindow): number { return startCost(item.record.args.length, 69 + item.record.want.identity.length, window.frameMax); }
  private key(item: Item): Uint8Array {
    const binding = item.call.binding;
    return this.nativeCodec && binding ? binding.entryKey : entryKey(item.record.want);
  }
  private eligible(claim: Claim, out: Item[], limit: number, dispatch = false): void {
    const {items} = claim.queue, first = items.first;
    if (first === undefined || claim.handle === undefined || claim.blocked || !this.limits || first.record.delivery) return;
    let item = items.next(claim.dispatched);
    if (item === undefined) return;
    let available: number | undefined;
    for (; item && out.length < limit; item = items.next(item)) {
      if (!item.durable) {
        // A receipt can queue a pump ahead of the next submission write.
        // Resume at that commit even if the numbered head is still in flight.
        if (dispatch && !item.once) item.issueWhenStored = true;
        break;
      }
      if (item.record.delivery || item.record.retained) break;
      if (item.once) { if (item === first && item.inFlight === undefined && !item.record.sent) out.push(item); break; }
      if (claim.unconfirmed !== undefined && (item.record.position ?? maxU64) >= claim.unconfirmed) break;
      if (item.inFlight !== undefined) continue;
      if (item.record.position === undefined) {
        if (available === undefined) {
          const h = claim.record.ordered;
          available = Math.min(64, this.limits.positions) - Number((h.allocated ?? -1n) - (h.settled ?? -1n));
        }
        if (available-- <= 0) break;
      }
      out.push(item);
    }
  }
  demandInto(want: WindowWant, window?: SendWindow): WindowWant {
    if (!window) return want;
    let {calls, byte_count, head_bytes} = want; const sendCount = this.inFlight;
    if (calls + sendCount <= callsMax) { calls += sendCount; byte_count += this.sends.bytes; }
    else for (const {bytes} of this.sends.values()) { if (calls === callsMax) break; calls++; byte_count += bytes; }
    if (this.opening.size) {
      const availCalls = window.availableCalls, availBytes = window.availableBytes;
      for (const queue of this.opening) {
        const claim = queue.claim;
        if (claim?.handle !== undefined || claim?.blocked) continue;
        const item = queue.items.first;
        if (!item?.durable || item.record.retained || item.record.delivery || calls >= callsMax) continue;
        const size = this.cost(item, window);
        if (item.record.args.length > window.argumentMax || size > window.itemMax) continue;
        calls++; byte_count += BigInt(size);
        if (availCalls < BigInt(calls) || availBytes < byte_count) head_bytes ||= size;
      }
    }
    const list = this.claimList;
    if (list.length !== 0 && calls < callsMax && !this.host.queues.allBusy) {
      const candidates = this.scratchDemand; empty(candidates);
      for (let ci = 0; ci < list.length && calls < callsMax; ci++) {
        const claim = list[ci];
        if (claim.onceInFlight || claim.queue.items.first === undefined || idle(claim) ||
            (claim.dispatched !== undefined && claim.queue.items.next(claim.dispatched) === undefined)) continue;
        this.eligible(claim, candidates, callsMax - calls);
        for (let i = 0; i < candidates.length; i++) {
          const item = candidates[i], size = this.cost(item, window);
          if (item.record.args.length > window.argumentMax || size > window.itemMax) break;
          calls++; byte_count += BigInt(size); head_bytes ||= size;
        }
        empty(candidates);
      }
    }
    want.calls = calls; want.byte_count = byte_count; want.head_bytes = head_bytes;
    return want;
  }
  demand(want: WindowWant, window?: SendWindow): WindowWant {
    return this.demandInto({calls: want.calls, byte_count: want.byte_count, head_bytes: want.head_bytes}, window);
  }
  fillCursors(limit: number, defer: boolean): number {
    return this.collectCursors(this.frameScratch.cursors, limit, defer);
  }
  cursors(limit: number, defer: boolean): SettledCursor[] {
    // A frame handed to a codec owns its rows. Only the native writer reuses scratch.
    const out: SettledCursor[] = [];
    this.collectCursors(out, limit, defer);
    return out;
  }
  private collectCursors(out: SettledCursor[], limit: number, defer: boolean): number {
    const list = this.claimList, len = list.length;
    if (!this.mayHaveCursors || len === 0 || limit <= 0) return 0;
    const maxPos = BigInt(Math.min(64, this.limits!.positions));
    let count = 0, pending = false;
    for (let i = 0; i < len && count < limit; i++) {
      const claim = list[i];
      if (claim.cursor === undefined) continue;
      if (claim.handle === undefined) { pending = true; continue; }
      if (defer && claim.dispatched?.inFlight !== undefined &&
          (claim.record.ordered.allocated ?? -1n) - (claim.reported ?? -1n) < maxPos) { pending = true; continue; }
      if (count < out.length) {
        const slot = out[count];
        slot.epoch = claim.record.ordered.epoch; slot.handle = claim.handle; slot.through = claim.cursor;
      } else out.push({epoch: claim.record.ordered.epoch, handle: claim.handle, through: claim.cursor});
      count++; claim.reported = claim.cursor; claim.cursor = undefined;
    }
    this.mayHaveCursors = pending || count === limit;
    return count;
  }
  pump(window: SendWindow): void | Promise<void> {
    const owned = this.host.queues.owned();
    if (this.host.managed) for (const claim of this.claimList) {
      const first = claim.queue.items.first;
      if (!claim.retired && claim.unconfirmed !== undefined && !first?.record.delivery && first?.record.position === claim.unconfirmed) {
        claim.retired = true;
        return this.retire(claim);
      }
    }
    if (owned.length > 1 && !this.opening.size && !this.claiming && this.host.queues.allBusy) return;
    if (owned.length === 1 && this.opening.size === 0 && !this.claiming) {
      const queue = owned[0], first = queue.items.first;
      if (first === undefined || !first.durable) { if (!first?.record.delivery) return; }
      else if (!first.record.delivery) {
        const claim = queue.claim;
        if (claim && !claim.retired && claim.handle !== undefined && !claim.blocked && this.limits) {
          let target: Item | undefined;
          if (queue.items.size === 1) {
            if (first.inFlight !== undefined || first.record.retained) return;
            target = first;
          } else if (claim.dispatched !== undefined && claim.unconfirmed === undefined) {
            const next = queue.items.next(claim.dispatched);
            if (next === undefined) return;
            if (next.durable && !next.record.delivery && !next.record.retained && next.inFlight === undefined && !next.once && queue.items.next(next) === undefined) {
              target = next;
            }
          }
          if (target) {
            const once = target.once;
            if (once ? !target.record.sent : claim.dispatched !== target) {
              const slot = target.call.binding?.slot;
              if (!(target.record.position === undefined && slot !== undefined && this.host.gone(slot))) {
                const price = this.cost(target, window);
                if (target.record.args.length <= window.argumentMax && price <= window.itemMax) {
                  const h = claim.record.ordered;
                  if (once || target.record.position !== undefined || Number((h.allocated ?? -1n) - (h.settled ?? -1n)) < Math.min(64, this.limits.positions)) {
                    if (window.availableCallsNum < 1 || window.availableBytesNum < price) return;
                    const issued = this.issueSingle(claim, target, price, window, once);
                    return issued !== true && issued !== false && issued instanceof Promise ? issued.then(() => {}) : undefined;
                  }
                  return;
                }
              }
            }
          }
        }
      }
    }
    const queues = this.scratchQueues, needsClaim = this.scratchNeedsClaim;
    empty(queues);
    const owed = this.host.queues.collectDispatch(queues, needsClaim);
    // Recover outstanding receipts before changing ownership. Retire every
    // stale owner, even beyond the current opening window.
    if (owed) { empty(queues); empty(needsClaim); return this.pumpOwed(owed, window); }
    if (needsClaim.length) {
      const startOpening = !this.opening.size;
      for (const queue of needsClaim) {
        if (queue.claim?.retired) { this.deleteOwner(queue); queue.stream = undefined; }
        if (startOpening && this.opening.size < 64) this.opening.add(queue);
      }
      empty(needsClaim);
    }
    if (!this.claiming && this.opening.size) {
      let next: Queue | undefined;
      for (const queue of this.opening) if (queues.includes(queue) && !queue.claim) { next = queue; break; }
      if (next) return this.claimAndPump(next, window, queues);
      this.opening.clear();
    }
    return this.pumpQueues(queues, window, 0);
  }
  private claimAndPump(next: Queue, window: SendWindow, queues: Queue[]): Promise<void> {
    const savedQueues = queues.slice();
    empty(queues);
    return this.claim(next, window).then(() => this.pumpQueues(savedQueues, window, 0));
  }
  private async pumpOwed(owed: Item[], window: SendWindow): Promise<void> {
    for (const {queue} of owed) {
      const owner = queue.claim;
      if (owner?.retired || owner?.handle !== undefined) continue;
      if (!owner && !this.claiming) await this.claim(queue, window);
      return;
    }
    owed.sort((a, b) => { const x = a.record.delivery!, y = b.record.delivery!; return x.unit === y.unit ? x.index - y.index : x.unit < y.unit ? -1 : 1; });
    const first = owed[0].record.delivery!.unit, unit = owed.filter(item => item.record.delivery!.unit === first);
    if (!await this.receipt(unit, unit.length, () => this.host.recovered(unit))) await this.host.fail();
    else { await this.host.resubscribe(); this.host.pump(); }
  }
  private finishPumpQueues(queues: readonly Queue[]): void {
    if (!this.opening.size && !this.claiming) for (let i = 0; i < queues.length; i++) if (!queues[i].claim) { this.host.pump(); break; }
  }
  private clearDispatch(): void {
    empty(this.scratchQueues); empty(this.scratchBatchClaims); empty(this.scratchBatchItems);
  }
  private readonly rejectDispatch = (error: unknown): never => { this.clearDispatch(); throw error; };
  private pumpQueues(queues: Queue[], window: SendWindow, startQueue: number): void | Promise<void> {
    const claims = this.scratchBatchClaims, items = this.scratchBatchItems, prices = this.scratchBatchPrices;
    const hasOpening = this.opening.size !== 0;
    // The session waits for this pump before dispatching again. Keep the batch
    // through the issue write, then release it before any continuation refills it.
    let deferred = false, count = 0, size = 0, availCalls = window.availableCallsNum, availBytes = window.availableBytesNum;
    try {
      for (let qi = startQueue; qi < queues.length; qi++) {
        const queue = queues[qi], claim = queue.claim;
        if (!claim || (hasOpening && this.opening.has(queue))) continue;
        // Append candidates after the priced prefix. After a synchronous split,
        // compact the next frame into the consumed prefix as we price it.
        this.eligible(claim, items, count + Math.min(callsMax + 1, availCalls + 1), true);
        for (let ci = count; ci < items.length; ci++) {
          const item = items[ci], slot = item.call.binding?.slot;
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
            if (issued !== true && issued instanceof Promise) {
              const savedQueues = queues === this.scratchQueues ? queues.slice() : queues, rest = items.slice(ci);
              deferred = true;
              return issued.then(ok => {
                this.clearDispatch();
                if (ok) return this.pumpContinue(savedQueues, window, qi, claim, rest);
              }, this.rejectDispatch);
            }
            availCalls = window.availableCallsNum; availBytes = window.availableBytesNum;
          }
          if (count + 1 > availCalls || size + price > availBytes) break;
          if (ci !== count) items[count] = item;
          claims[count] = claim; prices[count] = price; count++; size += price;
        }
        while (items.length > count) items.pop();
      }
      if (count) {
        const issued = count === 1 ? this.issueSingle(claims[0], items[0], prices[0], window)
          : this.issueBatch(claims, items, prices, count, size, window);
        count = 0;
        if (issued !== true && issued !== false && issued instanceof Promise) {
          deferred = true;
          return issued.then(() => {
            try { this.finishPumpQueues(queues); } finally { this.clearDispatch(); }
          }, this.rejectDispatch);
        }
      }
      this.finishPumpQueues(queues);
    } finally { if (!deferred) this.clearDispatch(); }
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
        if (item === claim.queue.items.first) await this.host.queues.refuse(item.call, {tag: 'Failed', value: {tag: 'Gone'}});
        break;
      }
      const price = this.cost(item, window), length = item.record.args.length;
      if (length > window.argumentMax || price > window.itemMax) {
        if (item.record.position === undefined) {
          item.call.reject(new WindowRefused(length > window.argumentMax ? length : price, length > window.argumentMax ? window.argumentMax : window.itemMax));
          await this.host.queues.refuse(item.call, 'WindowRefused');
        }
        break;
      }
      if (items.length && (size + price + callHeader > window.frameMax || items.length === callsMax)) {
        if (!await this.issueBatch(claims, items, prices, items.length, size, window)) return;
        empty(claims); empty(items); empty(prices); size = 0; availCalls = window.availableCalls; availBytes = window.availableBytes;
      }
      if (items.length + 1 > availCalls || size + price > availBytes) break;
      claims.push(claim); items.push(item); prices.push(price); size += price;
    }
    if (items.length && !await this.issueBatch(claims, items, prices, items.length, size, window)) return;
    await this.pumpQueues(queues, window, qi + 1);
  }
  private issueFailed(acquired: Promise<undefined>): Promise<boolean> {
    return acquired.then(() => this.host.fail().then(() => false));
  }
  private issueSingle(claim: Claim, item: Item, price: number, window: SendWindow, once: boolean = item.once): boolean | Promise<boolean> {
    const sendOne = this.host.sendOrderedOne;
    if (!sendOne) return this.issueBatch([claim], [item], [price], 1, price, window);
    const acquired = this.host.acquireLedger();
    if (acquired === undefined) return this.issueBatch([claim], [item], [price], 1, price, window);
    if (acquired instanceof Promise) return this.issueFailed(acquired);
    const ledger = acquired, r = item.record;
    const key = this.key(item), physical = callHeader + 52 + key.length + r.args.length;
    if (physical > window.frameMax) { this.host.releaseLedger(); return this.issueBatch([claim], [item], [price], 1, price, window); }
    const id = window.nextSend, position = once ? id : r.position ?? sequence(claim.record.ordered.allocated);
    let ok = false;
    try {
      if (this.authorityMemory(ledger, claim) && position <= maxU64) {
        const slot = ledger.slot(r.queue, r.order, item.memorySlot);
        if (slot && slot.intent === r.intent) {
          item.memorySlot = slot;
          const allocate = !once && r.position === undefined;
          ledger.commitIssueOne(claim.queue.stream!, slot, position, once, allocate);
          claim.record.sent = true;
          if (allocate) claim.record.ordered.allocated = position;
          if (!once) { claim.dispatched = item; (r as {position?: bigint}).position = position; }
          else { this.setOnce(claim, item); (r as {sent?: true}).sent = true; }
          const issued = this.sends.take(id, claim, item, position, price, once);
          this.sends.add(issued);
          this.host.queues.dispatchedOne(item); ok = true;
        }
      }
    } finally { this.host.releaseLedger(); }
    if (!this.host.current()) return false;
    if (!ok) return this.host.fail().then(() => false);
    const defaultDeadline = this.host.deadline(), deadline = r.deadlineMs === undefined ? defaultDeadline
      : Math.max(0, Math.min(defaultDeadline, r.at + r.deadlineMs - this.host.clock()));
    window.spendOrdered(1, price);
    const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
    sendOne(claim.handle!, claim.record.ordered.epoch, key, position, item.call.binding?.slot ?? 0xffffffff,
      deadline, r.args, once, this.frameScratch.cursors, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
    return true;
  }
  private issueBatch(claims: readonly Claim[], items: readonly Item[], prices: readonly number[], count: number,
    totalCost: number, window: SendWindow): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired !== undefined && acquired instanceof Promise) return this.issueFailed(acquired);
    if (acquired) {
      const ledger = acquired, fs = this.frameScratch, entries = fs.entries, stamp = ++this.issueStamp;
      let ok = true, physical = callHeader, sendId = window.nextSend;
      const defaultDeadline = this.host.deadline(); let nowClock: number | undefined;
      try {
        for (let i = 0; i < count; i++) {
          const claim = claims[i], item = items[i];
          if (claim.issueStamp !== stamp) {
            if (!this.authorityMemory(ledger, claim)) { ok = false; break; }
            claim.issueStamp = stamp; claim.issueAllocated = claim.record.ordered.allocated;
          }
          const allocated = claim.issueAllocated; const r = item.record, once = item.once;
          if (i) sendId++;
          const position = once ? sendId : r.position ?? sequence(allocated);
          if (position > maxU64) { ok = false; break; }
          const slot = ledger.slot(r.queue, r.order, item.memorySlot);
          if (!slot || slot.intent !== r.intent) { ok = false; break; }
          item.memorySlot = slot;
          const allocate = !once && r.position === undefined;
          if (allocate) claim.issueAllocated = position;
          const key = this.key(item), handle = claim.handle!, epoch = claim.record.ordered.epoch;
          const binding = item.call.binding?.slot ?? 0xffffffff, arg = r.args;
          const deadline = r.deadlineMs === undefined ? defaultDeadline : Math.max(0, Math.min(defaultDeadline, r.at + r.deadlineMs - (nowClock ??= this.host.clock())));
          if (i < entries.length) {
            const e = entries[i];
            e.sendId = sendId; e.position = position; e.once = once;
            e.key = key; e.handle = handle; e.epoch = epoch; e.binding = binding; e.arg = arg; e.deadline = deadline;
          } else entries.push({sendId, position, once, handle, epoch, key, binding, deadline, arg});
          physical += 52 + key.length + r.args.length;
        }
        if (ok) {
          // A reducer tap or a deadline clock can reenter. Run those only after the entire batch commits.
          const direct = nowClock === undefined && this.host.queues.directDispatch;
          for (let i = 0; i < count; i++) {
            const claim = claims[i], item = items[i], e = entries[i];
            const allocate = !e.once && item.record.position === undefined;
            ledger.commitIssueOne(claim.queue.stream!, item.memorySlot!, e.position, e.once, allocate);
            claim.record.sent = true;
            if (allocate) claim.record.ordered.allocated = e.position;
            if (!e.once) { claim.dispatched = item; (item.record as {position?: bigint}).position = e.position; }
            else { this.setOnce(claim, item); (item.record as {sent?: true}).sent = true; }
            const issued = this.sends.take(e.sendId, claim, item, e.position, prices[i], e.once);
            this.sends.add(issued, i === 0 ? totalCost : 0);
            if (direct) this.host.queues.dispatchedOne(item);
          }
          if (!direct) this.host.queues.dispatched(items, count);
        }
      } finally { this.host.releaseLedger(); }
      if (!this.host.current()) { fs.clearRefs(count); return false; }
      if (!ok) { fs.clearRefs(count); return this.host.fail().then(() => false); }
      if (this.host.sendOrdered && physical <= window.frameMax) {
        window.spendOrdered(count, totalCost);
        const cursorLimit = Math.min(64, Math.floor((window.frameMax - physical) / 24));
        fs.size = physical;
        this.host.sendOrdered(fs, count, cursorLimit > 0 ? this.fillCursors(cursorLimit, false) : 0);
        fs.clearRefs(count); return true;
      }
      const starts: CallStart[] = new Array(count);
      for (let i = 0; i < count; i++) {
        const {once, arg, handle, epoch, key, position, binding, deadline} = entries[i];
        starts[i] = {tag: once ? 'OnceStart' : 'NumberedStart', values: [arg.length, {
          handle, epoch, key, position, slot: binding, deadline_ms: deadline, arg, trace: {tag: 'None'}}]};
      }
      fs.clearRefs(count);
      for (const frame of window.frames(starts, room => this.cursors(room, false))) this.host.send(frame);
      return true;
    }
    return issueStored(this.storedAccess, claims, items, prices, count, window);
  }
  private authorityMemory(ledger: MemoryLedger, claim: Claim, localRetirement = false): boolean {
    if (!claim.retired && claim.owned && claim.queue.lease && this.host.current() &&
        claim.authLedger === ledger && claim.authEpoch === ledger.epoch &&
        claim.authCaller === this.host.caller() && claim.authHistory === this.history && claim.authBranch === this.branch) return true;
    const current = ledger.stream(claim.queue.stream!);
    if (!this.host.current() || !this.history || !current?.ordered || !claim.queue.lease) return false;
    const historyMatches = sameStore(this.history, current.ordered.history) && current.ordered.branch === this.branch;
    const caller = this.host.caller();
    const ok = (localRetirement && claim.retired || historyMatches && !current.retired) &&
      ledger.matchesCaller(caller) && (current.caller === ledger.caller || sameCaller(current.caller, ledger.caller)) &&
      current.ordered.token === claim.queue.token && current.ordered.epoch === claim.record.ordered.epoch &&
      claim.owned && claim.queue.claim === claim;
    if (ok && !claim.retired && !current.retired) {
      claim.authLedger = ledger; claim.authEpoch = ledger.epoch;
      claim.authCaller = caller; claim.authHistory = this.history; claim.authBranch = this.branch;
    }
    return ok;
  }
  private authority(state: Pick<InstallationRows, 'caller' | 'stream'>, claim: Claim, localRetirement = false): boolean {
    const current = state.stream(claim.queue.stream!);
    if (!this.host.current() || !this.history || !current?.ordered || !claim.queue.lease) return false;
    const historyMatches = sameStore(this.history, current.ordered.history) && current.ordered.branch === this.branch;
    return (localRetirement && claim.retired || historyMatches && !current.retired) &&
      (this.host.managed || sameCaller(state.caller, this.host.caller())) && sameCaller(current.caller, this.host.caller()) &&
      current.ordered.token === claim.queue.token && current.ordered.epoch === claim.record.ordered.epoch &&
      claim.owned && claim.queue.claim === claim;
  }
  async control(frame: Incoming): Promise<void> {
    if (frame.tag === 'Revoked') {
      const issued = this.sends.get(frame.value);
      if (!issued) { await this.host.fail(); return; }
      const {claim} = issued;
      this.forgetSend(issued);
      if (claim.queue.claim === claim) this.deleteOwner(claim.queue);
      this.host.pump(); return;
    }
    const claim = this.claiming, [stream, epoch, status] = frame.values;
    if (!claim || streamHex(stream) !== claim.queue.stream || epoch !== claim.record.ordered.epoch) { await this.host.fail(); return; }
    this.claiming = undefined;
    if (status.tag === 'QueueFull' || status.tag === 'TooEarly') {
      claim.blocked = true;
      this.host.retry(status.tag === 'TooEarly' ? Math.max(1, Number(status.value - this.host.now())) : 25, () => {
        if (claim.queue.claim === claim) this.deleteOwner(claim.queue);
        this.host.pump();
      });
    } else if (status.tag === 'HistoryMissing') {
      claim.retired = true; await this.retire(claim, claim.record.ordered.genesis);
    } else if (status.tag === 'QueueCapacity') {
      const [position, request, reply] = status.values;
      if (position <= (claim.record.ordered.settled ?? -1n) || position > (claim.record.ordered.allocated ?? -1n)) { await this.host.fail(); return; }
      claim.blocked = true; this.host.capacity(claim.queue.stream!, position, request, reply);
    } else if (status.tag === 'Owned') {
      const [handle, c, q] = status.values, h = claim.record.ordered;
      if (numberOf(c) !== (h.settled ?? -1n) || numberOf(q) < numberOf(c) || numberOf(q) > (h.allocated ?? -1n)) { await this.host.fail(); return; }
      const installed = await this.host.rows(async state => {
        if (!this.authority(state, claim)) return false;
        const record = {...claim.record, ordered: {...h, genesis: false}};
        if (!await this.host.patch({[claim.queue.stream!]: record}, {})) return false;
        claim.record = record; claim.handle = handle; return true;
      });
      if (!installed) { await this.host.fail(); return; }
      // Repeating a position past the durable prefix could execute a new operation.
      if (this.host.managed && numberOf(q) < (h.allocated ?? -1n)) claim.unconfirmed = numberOf(q) + 1n;
      if (q.tag === 'None') this.host.undecided(claim.queue.token);
      const head = claim.queue.items.first;
      if (head?.record.sent && !head.record.delivery && head.inFlight === undefined) {
        if (!await this.settle([{claim, item: head, outcome: {tag: 'LocallyUnknown'}}], new Map())) { await this.host.fail(); return; }
      }
    } else { await this.host.fail(); return; }
    this.host.pump();
  }
  private async retire(claim: Claim, genesisRefused = false): Promise<void> {
    const ambiguous: ReplySettlement[] = [];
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
    rows: readonly ReplySettlement[], count: number, start = 0, at = 0): boolean | Promise<boolean> {
    for (let group = start; group < frames.length; group++) {
      const first = at;
      for (; at < count && rows[at].group === group; at++) {
        const {item, outcome, version} = rows[at];
        this.host.queues.publish(item, outcome, version!);
        this.stagedItems[at - first] = item;
      }
      this.stagedCount = at - first;
      const published = publish(frames[group]);
      if (published === false) return false;
      if (published instanceof Promise) return published.then(ok =>
        ok && this.deliverAdjacent(frames, publish, rows, count, group + 1, at));
    }
    return true;
  }
  private retireRows(rows: readonly AdjacentRow[], count: number): void {
    if (!this.sends.retireRun(count, this.releaseSend)) {
      for (let i = 0; i < count; i++) this.forgetSend(rows[i].send);
    }
  }
  private deliverSettled(settled: boolean | Promise<boolean>, frames: readonly BatchFrame[],
    publish: (frame: BatchFrame) => boolean | Promise<boolean>, rows: readonly AdjacentRow[], count: number): boolean | Promise<boolean> {
    if (settled instanceof Promise) return settled.then(ok => this.deliverSettled(ok, frames, publish, rows, count));
    if (!settled) return false;
    this.retireRows(rows, count);
    return this.deliverAdjacent(frames, publish, rows, count);
  }
  // Each wire unit keeps its version and receipt boundary. Only its first
  // durable write is shared with the adjacent, independently validated units.
  adjacent(frames: readonly BatchFrame[], publish: (frame: BatchFrame) => boolean | Promise<boolean>,
    directOne?: (frame: BatchFrame, item: Item, outcome: OwedDelivery['outcome']) => void,
    directBatch?: (frames: readonly BatchFrame[], rows: readonly ReplySettlement[], count: number) => void): boolean | undefined | Promise<boolean | undefined> {
    const unitCount = frames.length;
    if (unitCount === 1 && frames[0].values[6].length === 1) {
      const frame = frames[0], row = frame.values[6][0], send = this.sends.get(row.send_id);
      if (!send) return undefined;
      const {claim, item, position, once} = send;
      if (row.result.tag !== (once ? 'OnceDecided' : 'Decided')) return undefined;
      const outcome = row.result.value;
      if (!claim.owned || claim.queue.claim !== claim ||
          row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== position ||
          (!once && position !== sequence(claim.record.ordered.settled)) || (outcome.tag !== 'Returned' && outcome.tag !== 'Failed')) return undefined;
      try { if (outcome.tag === 'Returned') item.call.validate?.(outcome.value); } catch { return undefined; }
      const acquired = this.host.acquireLedger();
      if (acquired !== undefined) {
        if (acquired instanceof Promise) return acquired.then(() => false);
        const ledger = acquired, version = frame.values[0]; let ok = false, direct = false;
        try {
          if (this.authorityMemory(ledger, claim)) {
            const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
            if (slot && !slot.delivery && slot.intent === item.record.intent && (slot.caller === ledger.caller || sameCaller(slot.caller, ledger.caller))) {
              const retained = this.host.queues.retainedFailure(item, outcome, version);
              if (retained !== undefined) {
                if (directOne && !this.mismatch && retained === null) {
                  ledger.commitDirectSettleOne(slot, claim.queue.stream!, once ? undefined : position);
                  if (!once) { claim.record.ordered.settled = claim.cursor = position; this.mayHaveCursors = true; }
                  ok = direct = true;
                } else {
                  const unit = ledger.nextDeliveryUnit(0);
                  if (unit <= maxU64) {
                    item.memorySlot = slot;
                    const delivery: OwedDelivery = {unit, index: 0, version, outcome, stream: claim.queue.stream!, epoch: claim.record.ordered.epoch};
                    ledger.commitSettleOne(slot, delivery, retained === null ? undefined : retained, claim.queue.stream!, once ? undefined : position, this.host.shareRequest());
                    if (!once) { claim.record.ordered.settled = claim.cursor = position; this.mayHaveCursors = true; }
                    const record = item.record as {delivery?: OwedDelivery; retained?: Stored['retained']};
                    record.delivery = delivery; if (retained !== null) record.retained = retained;
                    ok = true;
                  }
                }
              }
            }
          }
        } finally { this.host.releaseLedger(); }
        if (!ok) return false;
        this.forgetSend(send);
        if (direct) {
          if (claim.dispatched === item) claim.dispatched = undefined;
          this.host.queues.forgetMemoryDirect(item);
          directOne!(frame, item, outcome);
          return true;
        }
        this.host.queues.publish(item, outcome, version);
        this.stagedItems[0] = item; this.stagedCount = 1; return publish(frame);
      }
      const rows = [{claim, item, outcome, version: frame.values[0], group: 0, send}];
      const through = new Map<Claim, bigint>();
      if (!once) through.set(claim, position);
      return this.deliverSettled(settleStored(this.storedAccess, rows, through, undefined, undefined), frames, publish, rows, 1);
    }
    const through = this.scratchThrough, rows = this.scratchRows, stamp = ++this.adjacentStamp;
    let rowCount = 0, deferred = false;
    try {
      for (let group = 0; group < unitCount; group++) {
        const frame = frames[group], frameRows = frame.values[6];
        for (let r = 0; r < frameRows.length; r++) {
          const row = frameRows[r], send = this.sends.get(row.send_id, rowCount);
          if (!send || send.seenStamp === stamp) return undefined;
          const {claim, item, position, once} = send;
          if (row.result.tag !== (once ? 'OnceDecided' : 'Decided')) return undefined;
          const outcome = row.result.value;
          if (!claim.owned || claim.queue.claim !== claim ||
              row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== position ||
              (outcome.tag !== 'Returned' && outcome.tag !== 'Failed')) return undefined;
          if (!once) {
            const first = claim.replyStamp !== stamp;
            if (position !== sequence(first ? claim.record.ordered.settled : claim.replyThrough)) return undefined;
            if (first) { through.push(claim); claim.replyStamp = stamp; }
            claim.replyThrough = position;
          }
          try { if (outcome.tag === 'Returned') item.call.validate?.(outcome.value); } catch { return undefined; }
          send.seenStamp = stamp;
          const slot = rows[rowCount];
          if (slot) {
            slot.claim = claim; slot.item = item; slot.outcome = outcome; slot.version = frame.values[0];
            slot.group = group; slot.send = send;
          } else rows.push({claim, item, outcome, version: frame.values[0], group, send,
            slot: undefined, delivery: undefined, retained: undefined});
          rowCount++;
        }
      }
      if (directBatch && !this.mismatch) {
        const direct = this.settleDirect(rows, through, rowCount);
        if (direct === true) {
          this.retireRows(rows, rowCount);
          for (let i = 0; i < rowCount; i++) {
            const {claim, item} = rows[i];
            if (claim.dispatched === item) claim.dispatched = undefined;
            this.host.queues.forgetMemoryDirect(item);
          }
          directBatch(frames, rows, rowCount);
          return true;
        }
        if (direct !== undefined) return direct;
      }
      const settled = this.settle(rows, through, undefined, undefined, rowCount);
      const delivered = this.deliverSettled(settled, frames, publish, rows, rowCount);
      if (delivered instanceof Promise) {
        // Session work stays serialized through the last receipt, including reentrant submissions.
        deferred = true;
        return this.clearAfterDelivery(delivered, rowCount);
      }
      return delivered;
    } finally {
      empty(through);
      if (!deferred) this.clearRows(rowCount);
    }
  }
  private clearAfterDelivery(delivered: Promise<boolean>, count: number): Promise<boolean> {
    return delivered.finally(() => this.clearRows(count));
  }
  private clearRows(count: number): void {
    for (let i = 0; i < count; i++) {
      const row: Partial<AdjacentRow & MemorySettleEntry> = this.scratchRows[i];
      row.slot = row.delivery = row.retained = row.claim = row.item = row.outcome = row.version = row.send = undefined;
    }
  }
  async answers(rows: readonly QueueReply[], version: bigint): Promise<boolean> {
    const through = new Map<Claim, bigint>(), retired = new Set<bigint>(), ambiguous = new Set<Claim>();
    const terminal: ReplySettlement[] = [];
    empty(this.stagedItems); this.stagedCount = 0;
    try {
      for (const row of rows) {
        const send = this.sends.get(row.send_id);
        if (!send || retired.has(row.send_id)) return false;
        retired.add(row.send_id);
        const {item, claim} = send, result = row.result;
        if (row.epoch !== claim.record.ordered.epoch || row.handle !== claim.handle || row.position !== send.position) return false;
        if (!claim.owned || claim.queue.claim !== claim) continue;
        const once = item.once;
        if (result.tag === 'Settled') {
          if (once || row.position > (claim.record.ordered.settled ?? -1n) || row.position > result.value) return false;
          continue;
        }
        if ((result.tag === 'RetryOnce' || result.tag === 'OnceDecided') !== once) return false;
        if (result.tag === 'RetryNumbered') {
          claim.dispatched = undefined;
          if (result.value.tag === 'Refused' && result.value.value.tag === 'RequestMismatch') { if (this.mismatch) return false; this.mismatch = send; }
          continue;
        }
        const outcome = result.value;
        if (once && (result.tag === 'RetryOnce' || outcome.tag === 'InDoubt' || outcome.tag === 'Abandoned')) { ambiguous.add(claim); continue; }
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
    if (terminal.length) { const settled = this.settle(terminal, through, version); if (settled !== true && !await settled) return false; }
    this.stagedCount = terminal.length;
    for (let i = 0; i < terminal.length; i++) { const {item, outcome} = terminal[i]; this.stagedItems[i] = item; this.host.queues.publish(item, outcome, version); }
    if (this.mismatch) this.host.queues.publish(this.mismatch.item, {tag: 'Refused', value: {tag: 'RequestMismatch'}}, version);
    for (const id of retired) this.forgetSend(this.sends.get(id)!);
    for (const claim of ambiguous) this.deleteOwner(claim.queue);
    if (!terminal.length) this.host.pump();
    return true;
  }
  private forgetSend(issued: Issued): void {
    this.sends.delete(issued);
    this.releaseSend(issued);
  }
  private readonly releaseSend = (issued: Issued): void => {
    if (issued.claim.onceInFlight === issued.item) this.setOnce(issued.claim, undefined);
    if (issued.item.inFlight === issued.id) issued.item.inFlight = undefined;
    if (issued !== this.mismatch) this.sends.recycle(issued);
  };

  private settleDirect(rows: readonly (ReplySettlement & Partial<MemorySettleEntry>)[], through: readonly Claim[], count: number): boolean | undefined | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired === undefined) return undefined;
    if (acquired instanceof Promise) return acquired.then(() => false);
    const ledger = acquired, slots = this.scratchReceiptSlots;
    const settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
    try {
      let checked: Claim | undefined;
      for (let i = 0; i < count; i++) {
        const {claim, item, outcome, version} = rows[i];
        if (claim !== checked) { if (!this.authorityMemory(ledger, claim)) return false; checked = claim; }
        const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
        if (!slot || slot.delivery || slot.intent !== item.record.intent || (slot.caller !== ledger.caller && !sameCaller(slot.caller, ledger.caller))) return false;
        const retained = this.host.queues.retainedFailure(item, outcome, version);
        if (retained === undefined) return false;
        if (retained !== null) return undefined;
        slots[i] = slot;
      }
      const settledCount = through.length;
      for (let i = 0; i < settledCount; i++) {
        const claim = through[i];
        settledStreams[i] = claim.queue.stream!;
        settledPositions[i] = claim.replyThrough!;
      }
      ledger.commitDirectSettle(slots, count, settledStreams, settledPositions, settledCount);
      for (let i = 0; i < settledCount; i++) {
        const claim = through[i];
        claim.record.ordered.settled = claim.cursor = settledPositions[i];
        this.mayHaveCursors = true;
      }
      return true;
    } finally {
      empty(slots); empty(settledStreams); empty(settledPositions); this.host.releaseLedger();
    }
  }

  private settle(rows: readonly (ReplySettlement & Partial<MemorySettleEntry>)[], through: Map<Claim, bigint> | readonly Claim[], version?: bigint, retiring?: Claim, count = rows.length): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired !== undefined && acquired instanceof Promise) return acquired.then(() => false);
    if (acquired) {
      const ledger = acquired;
      const settledStreams = this.scratchSettledStreams, settledPositions = this.scratchSettledPositions;
      try {
        if (retiring && !this.authorityMemory(ledger, retiring, true)) return false;
        const unit = ledger.nextDeliveryUnit(count ? rows[count - 1].group ?? 0 : 0);
        if (unit > maxU64) return false;
        let groupUnit = unit, lastGroup = 0, index = 0, checked: Claim | undefined;
        for (let i = 0; i < count; i++) {
          const entry = rows[i], {claim, item, outcome, group = 0, version: frameVersion = version} = entry;
          if (group !== lastGroup) {
            groupUnit = group === lastGroup + 1 ? groupUnit + 1n : unit + BigInt(group);
            if (groupUnit > maxU64) return false;
            index = 0; lastGroup = group;
          }
          if (claim !== checked) { if (!this.authorityMemory(ledger, claim, claim === retiring)) return false; checked = claim; }
          const slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot);
          if (!slot || slot.delivery || slot.intent !== item.record.intent || (slot.caller !== ledger.caller && !sameCaller(slot.caller, ledger.caller))) return false;
          const retained = this.host.queues.retainedFailure(item, outcome, frameVersion);
          if (retained === undefined) return false;
          item.memorySlot = slot;
          entry.slot = slot; entry.retained = retained ?? undefined;
          entry.delivery = {unit: groupUnit, index: index++, version: frameVersion, outcome, stream: claim.queue.stream!, epoch: claim.record.ordered.epoch};
        }
        const claims = through instanceof Map ? Array.from(through.keys()) : through;
        const settledCount = claims.length;
        for (let i = 0; i < settledCount; i++) {
          const claim = claims[i];
          settledStreams[i] = claim.queue.stream!;
          settledPositions[i] = through instanceof Map ? through.get(claim)! : claim.replyThrough!;
        }
        // Only the validated prefix has both a slot and a delivery.
        const entries = rows as readonly (ReplySettlement & MemorySettleEntry)[];
        ledger.commitSettle(entries, settledStreams, settledPositions, this.host.shareRequest(), retiring?.queue.stream, count, settledCount);
        if (retiring) retiring.record.retired = true;
        for (let i = 0; i < settledCount; i++) {
          const claim = claims[i];
          claim.record.ordered.settled = claim.cursor = settledPositions[i];
          this.mayHaveCursors = true;
        }
        for (let i = 0; i < count; i++) {
          const record = entries[i].item.record as {delivery?: OwedDelivery; retained?: Stored['retained']};
          record.delivery = entries[i].delivery; if (entries[i].retained) record.retained = entries[i].retained;
        }
        return true;
      } finally {
        empty(settledStreams); empty(settledPositions); this.host.releaseLedger();
      }
    }
    return settleStored(this.storedAccess, rows,
      through instanceof Map ? through : new Map(through.map(claim => [claim, claim.replyThrough!])),
      version, retiring, count);
  }
  handoff(publish: () => boolean): boolean | Promise<boolean> {
    const count = this.stagedCount; this.stagedCount = 0;
    if (count === 0 && !this.mismatch) return publish();
    return this.receipt(this.stagedItems, count, publish);
  }
  private receipt(items: Item[], count: number, publish: () => boolean): boolean | Promise<boolean> {
    const acquired = this.host.acquireLedger();
    if (acquired !== undefined && acquired instanceof Promise) { if (items === this.stagedItems) empty(this.stagedItems); return acquired.then(() => false); }
    if (acquired) {
      const ledger = acquired, slots = this.scratchReceiptSlots;
      let unlocked = false, retained = false, checkedClaim: Claim | undefined;
      try {
        for (let i = 0; i < count; i++) {
          const item = items[i], claim = item.queue.claim, slot = ledger.slot(item.record.queue, item.record.order, item.memorySlot), debt = slot?.delivery;
          if (!claim || (!claim.retired && claim.handle === undefined) || (claim !== checkedClaim && !this.authorityMemory(ledger, claim, true)) || !slot || !debt ||
              slot.intent !== item.record.intent || (slot.caller !== ledger.caller && !sameCaller(slot.caller, ledger.caller)) ||
              debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
              debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index) return false;
          checkedClaim = claim; slots[i] = slot; if (item.record.retained) retained = true;
        }
        const mismatch = this.mismatch;
        if (mismatch) {
          const slot = ledger.slot(mismatch.item.record.queue, mismatch.item.record.order, mismatch.item.memorySlot);
          if (!this.authorityMemory(ledger, mismatch.claim) || slot?.position !== mismatch.position) return false;
        }
        if (retained) this.host.queues.present(items, count);
        if (!publish()) return false;
        if (mismatch) { this.mismatch = undefined; unlocked = true; return this.host.fence().then(() => true).finally(() => this.host.releaseLedger()); }
        ledger.commitReceipt(slots, count);
        for (let i = 0; i < count; i++) {
          const item = items[i], owner = item.queue.claim;
          if (owner?.dispatched === item) owner.dispatched = undefined;
          this.host.queues.applyMemorySettlement(item);
        }
        this.host.pump(); return true;
      } finally { empty(slots); if (items === this.stagedItems) empty(this.stagedItems); if (!unlocked) this.host.releaseLedger(); }
    }
    // Transfer this unit before publication can reenter. Recovered units
    // already own their list, and later staging must never clear a pending receipt.
    if (items === this.stagedItems) {
      this.stagedItems = [];
      if (items.length > count) items.length = count;
    }
    return receiptStored(this.storedAccess, items, publish);
  }
}
