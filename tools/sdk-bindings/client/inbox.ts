import type {Codec} from './protocol/codec.js';
import {Frame, type CallCredit, type Done, type QueueReply} from './protocol/frame.js';
import {empty} from './fifo.js';

type Batch = Extract<Frame, {tag: 'Batch'}>;
type CreditFrame = Extract<Frame, {tag: 'Credit'}>;
type ReturnedOutcome = {tag: 'Returned'; value: Uint8Array};
type DecidedTag = 'Decided' | 'OnceDecided';
type PooledQueueReply = {send_id: bigint; handle: bigint; epoch: bigint; position: bigint; result: {tag: DecidedTag; value: ReturnedOutcome}};
type PooledDone = {stream: {t: bigint; n: bigint}; p: bigint; outcome: ReturnedOutcome};
type PooledCreditOption = {tag: 'Some'; value: CallCredit};
interface BatchSlot {
  readonly frame: Batch;
  readonly credit: PooledCreditOption;
  bytes: number;
}
const replySlots = new WeakMap<Batch, BatchSlot>();

export function replyBytes(frame: Batch): number | undefined {
  return replySlots.get(frame)?.bytes;
}

// Reusable wire-frame shells strictly bounded to a single Incoming drain turn.
// Every reply payload (`Uint8Array`) and `Returned` outcome is freshly allocated and owned.
class FramePool {
  private readonly batches: BatchSlot[] = [];
  private batchUsed = 0;
  private readonly ordered: PooledQueueReply[] = [];
  private orderedUsed = 0;
  private readonly done: PooledDone[] = [];
  private doneUsed = 0;
  private readonly credits: CreditFrame[] = [];
  private creditUsed = 0;

  takeBatch(bytes: number): BatchSlot {
    if (this.batchUsed < this.batches.length) {
      const slot = this.batches[this.batchUsed++];
      slot.bytes = bytes;
      return slot;
    }
    const credit: PooledCreditOption = {tag: 'Some', value: {calls: 0n, byte_count: 0n, share_calls: 0, share_bytes: 0n}};
    const frame: Batch = {tag: 'Batch', values: [0n, holderServer, 0n, emptyList, [], emptyList, [], noCredit, noCredit]};
    const slot: BatchSlot = {frame, credit, bytes};
    replySlots.set(frame, slot);
    this.batches.push(slot);
    this.batchUsed++;
    return slot;
  }

  takeOrdered(sendId: bigint, handle: bigint, epoch: bigint, position: bigint, tag: DecidedTag, outcome: ReturnedOutcome): QueueReply {
    if (this.orderedUsed < this.ordered.length) {
      const row = this.ordered[this.orderedUsed++];
      row.send_id = sendId;
      row.handle = handle;
      row.epoch = epoch;
      row.position = position;
      row.result.tag = tag;
      row.result.value = outcome;
      return row;
    }
    const row: PooledQueueReply = {send_id: sendId, handle, epoch, position, result: {tag, value: outcome}};
    this.ordered.push(row);
    this.orderedUsed++;
    return row;
  }

  takeDone(t: bigint, n: bigint, p: bigint, outcome: ReturnedOutcome): Done {
    if (this.doneUsed < this.done.length) {
      const row = this.done[this.doneUsed++];
      row.stream.t = t;
      row.stream.n = n;
      row.p = p;
      row.outcome = outcome;
      return row;
    }
    const row: PooledDone = {stream: {t, n}, p, outcome};
    this.done.push(row);
    this.doneUsed++;
    return row;
  }

  takeCredit(epoch: bigint, calls: bigint, byteCount: bigint, shareCalls: number, shareBytes: bigint): CreditFrame {
    if (this.creditUsed < this.credits.length) {
      const frame = this.credits[this.creditUsed++];
      frame.values[0] = epoch;
      const grant = frame.values[1];
      grant.calls = calls;
      grant.byte_count = byteCount;
      grant.share_calls = shareCalls;
      grant.share_bytes = shareBytes;
      return frame;
    }
    const frame: CreditFrame = {tag: 'Credit', values: [epoch, {calls, byte_count: byteCount, share_calls: shareCalls, share_bytes: shareBytes}]};
    this.credits.push(frame);
    this.creditUsed++;
    return frame;
  }

  release(): void {
    for (let i = 0; i < this.batchUsed; i++) {
      const {values} = this.batches[i].frame;
      empty(values[4]);
      empty(values[6]);
    }
    for (let i = 0; i < this.orderedUsed; i++) this.ordered[i].result.value = emptyOutcome;
    for (let i = 0; i < this.doneUsed; i++) this.done[i].outcome = emptyOutcome;
    this.batchUsed = this.orderedUsed = this.doneUsed = this.creditUsed = 0;
  }
}

interface Incoming {
  attempt: number; data: unknown[]; bytes: bigint; bytesNum: number;
  pool: FramePool; adjacent: Batch[]; codec: Codec<Frame>; receive: Receive;
  drain(): void | Promise<void>;
}
interface Receive {
  schedule: (drain: () => void | Promise<void>) => void;
  frame: (frame: Frame) => void | Promise<void>;
  credit?: (epoch: bigint, calls: bigint, byteCount: bigint, shareCalls: number, shareBytes: bigint) => boolean;
  settle: (frames: readonly Batch[]) => void | Promise<void>;
  invalid: () => void | Promise<void>;
  capacity: (bytes: bigint) => void;
}

const holderServer = {tag: 'Holder' as const};
const readerServer = {tag: 'Reader' as const};
const noCredit = {tag: 'None' as const};
const emptyList: never[] = [];
const emptyOutcome: ReturnedOutcome = {tag: 'Returned', value: new Uint8Array(0)};
const decidedTags: readonly DecidedTag[] = ['Decided', 'OnceDecided'];

// Nearby replies often repeat counters, handles and credit. Cache only immutable integers.
const smallValues = Array.from({length: 256}, (_, i) => BigInt(i));
const lowWords = new Uint32Array(256);
const lowValues = new Array<bigint>(lowWords.length).fill(0n);

function readU64(b: DataView, at: number): bigint {
  if (b.getUint32(at + 4, true) !== 0) return b.getBigUint64(at, true);
  const lo = b.getUint32(at, true);
  if (lo < smallValues.length) return smallValues[lo];
  const index = lo & (lowWords.length - 1);
  if (lowWords[index] === lo) return lowValues[index];
  const value = BigInt(lo);
  lowWords[index] = lo;
  lowValues[index] = value;
  return value;
}

function copyPayload(bytes: DataView, start: number, length: number): Uint8Array {
  const out = new Uint8Array(length);
  // A byte loop costs about what a copy through a subarray view does up to here, without the view.
  if (length <= 64) {
    for (let i = 0; i < length; i++) out[i] = bytes.getUint8(start + i);
  } else {
    out.set(new Uint8Array(bytes.buffer, bytes.byteOffset + start, length));
  }
  return out;
}

function decodeReplyBatch(bytes: DataView, pool: FramePool): Batch | undefined {
  // Batch with only Returned replies, each Decided or OnceDecided.
  if (bytes.byteLength < 48 || bytes.getUint32(0, true) !== 6) return;
  const by = bytes.getUint32(12, true);
  if (by > 1 || bytes.getUint32(24, true) !== 0) return;
  const legacy = bytes.getUint32(28, true);
  if (!legacy && bytes.getUint32(32, true) !== 0) return;
  const limit = bytes.byteLength - (legacy ? 16 : 8);
  const count = legacy || bytes.getUint32(36, true), header = legacy ? 32 : 44;
  let at = legacy ? 32 : 40;
  if (!count || count > (limit - at) / header) return;
  // Validate the full reply span before acquiring pooled shells or copying payloads.
  let scan = at;
  for (let i = 0; i < count; i++) {
    if (scan > limit - header || bytes.getUint32(scan + header - 8, true) !== 0) return;
    if (!legacy && bytes.getUint32(scan + 32, true) > 1) return;
    const length = bytes.getUint32(scan + header - 4, true), next = scan + header + length;
    if (next > limit) return;
    scan = next;
  }
  if (legacy) {
    if (bytes.getUint32(scan, true) !== 0 || bytes.getUint32(scan + 4, true) !== 0) return;
    scan += 8;
  }
  const creditTag = bytes.getUint32(scan, true);
  const roundAt = creditTag === 0 ? scan + 4 : scan + 32;
  if (creditTag > 1 || roundAt + 4 !== bytes.byteLength || bytes.getUint32(roundAt, true) !== 0) return;
  const slot = pool.takeBatch(bytes.byteLength);
  const {values} = slot.frame;
  const done = values[4], ordered = values[6];
  for (let i = 0; i < count; i++) {
    const length = bytes.getUint32(at + header - 4, true);
    // A user-supplied result decoder can inspect or transfer its entire backing buffer.
    // Parse in place, then isolate only the payload that crosses that boundary.
    const outcome: ReturnedOutcome = {tag: 'Returned', value: copyPayload(bytes, at + header, length)};
    if (legacy) done.push(pool.takeDone(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), outcome));
    else ordered.push(pool.takeOrdered(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), readU64(bytes, at + 24),
      decidedTags[bytes.getUint32(at + 32, true)], outcome));
    at += header + length;
  }
  values[0] = readU64(bytes, 4);
  values[1] = by === 0 ? holderServer : readerServer;
  values[2] = readU64(bytes, 16);
  if (creditTag === 0) values[7] = noCredit;
  else {
    const grant = slot.credit.value;
    grant.calls = readU64(bytes, scan + 4);
    grant.byte_count = readU64(bytes, scan + 12);
    grant.share_calls = bytes.getUint32(scan + 20, true);
    grant.share_bytes = readU64(bytes, scan + 24);
    values[7] = slot.credit;
  }
  return slot.frame;
}

function decodeCredit(bytes: DataView, pool: FramePool): CreditFrame | undefined {
  if (bytes.byteLength !== 40) return;
  if (bytes.getUint32(0, true) !== 13) return;
  return pool.takeCredit(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), bytes.getUint32(28, true), readU64(bytes, 32));
}

function isAdjacentBatch(frame: Batch): boolean {
  const values = frame.values;
  if (values[3].length !== 0 || values[5].length !== 0 || values[8].tag !== 'None') return false;
  const ordered = values[6];
  if (ordered.length > 0) {
    if (values[4].length !== 0) return false;
    for (let i = 0; i < ordered.length; i++) {
      const result = ordered[i].result;
      if ((result.tag !== 'Decided' && result.tag !== 'OnceDecided') || (result.value.tag !== 'Returned' && result.value.tag !== 'Failed')) return false;
    }
    return true;
  }
  const done = values[4];
  if (done.length === 0) return false;
  for (let i = 0; i < done.length; i++) {
    const tag = done[i].outcome.tag;
    if (tag !== 'Returned' && tag !== 'Failed') return false;
  }
  return true;
}

const maxSafeLimit = BigInt(Number.MAX_SAFE_INTEGER);

// A record arriving as Pieces: inert until its last byte, then one Batch carrying a Complete.
type Assembling = {attempt: number; transfer: bigint; record: Uint8Array; at: number};

function carriesComplete(frame: Frame): boolean {
  if (frame.tag !== 'Batch') return false;
  const groups = frame.values[3];
  for (let i = 0; i < groups.length; i++) if (groups[i].tag === 'Complete') return true;
  return false;
}

// A host command seals the current read-ahead group.
export class Inbox {
  private tail?: Incoming;
  private buffered = 0n;
  private bufferedNum = 0;
  private endedAttempt?: number;
  private assembling?: Assembling;
  private recordLimit = 0;

  seal(): void { this.tail = undefined; }

  receiver(attempt: number, codec: Codec<Frame>, limit: bigint, record: number, receive: Receive): ({data}: {data: unknown}) => void {
    let spare: Incoming | undefined;
    this.assembling = undefined;
    this.recordLimit = record;
    const fastLimit = limit <= maxSafeLimit ? Number(limit) : -1;
    const group = (): Incoming => {
      const data: unknown[] = [], adjacent: Batch[] = [], pool = new FramePool();
      const finish = () => {
        if (fastLimit >= 0) this.bufferedNum -= batch.bytesNum;
        else this.buffered -= batch.bytes;
        empty(data); empty(adjacent);
        pool.release();
        spare = batch;
      };
      const batch: Incoming = {attempt, data, bytes: 0n, bytesNum: 0, pool, adjacent, codec, receive, drain: () => {
        if (this.tail === batch) this.seal();
        if (this.endedAttempt === attempt) { finish(); return; }
        try {
          const drained = this.drain(batch, 0);
          if (drained !== undefined && drained instanceof Promise) return drained.finally(finish);
          finish();
        } catch (error) {
          finish();
          throw error;
        }
      }};
      return batch;
    };
    return ({data}) => {
      if (this.endedAttempt === attempt) return;
      const length = data instanceof Uint8Array || data instanceof ArrayBuffer ? data.byteLength : 0;
      const byteCount = length > 0 ? length : 1;
      if (fastLimit >= 0) {
        const required = this.bufferedNum + byteCount;
        if (required > fastLimit) {
          this.endedAttempt = attempt;
          this.seal();
          receive.capacity(BigInt(required));
          return;
        }
        this.bufferedNum = required;
        if (this.tail?.attempt === attempt) {
          this.tail.data.push(data);
          this.tail.bytesNum += byteCount;
          return;
        }
        const batch = spare ?? group();
        spare = undefined;
        batch.bytesNum = byteCount;
        batch.data.push(data);
        receive.schedule(batch.drain);
        this.tail = batch;
        return;
      }
      const bytes = BigInt(byteCount);
      const required = this.buffered + bytes;
      if (required > limit) {
        this.endedAttempt = attempt;
        this.seal();
        receive.capacity(required);
        return;
      }
      this.buffered = required;
      if (this.tail?.attempt === attempt) {
        this.tail.data.push(data);
        this.tail.bytes += bytes;
        return;
      }
      const batch = spare ?? group();
      spare = undefined;
      batch.bytes = bytes;
      batch.data.push(data);
      receive.schedule(batch.drain);
      this.tail = batch;
    };
  }

  private drain(batch: Incoming, start: number): void | Promise<void> {
    const {data, adjacent, pool, codec, receive} = batch;
    const native = codec === Frame;
    const creditFast = native ? receive.credit : undefined;
    for (let i = start; i < data.length; i++) {
      const message = data[i];
      data[i] = undefined;
      if (!(message instanceof Uint8Array || message instanceof ArrayBuffer)) return this.invalid(batch);
      const bytes = native && message.byteLength >= 40
        ? message instanceof ArrayBuffer ? new DataView(message) : new DataView(message.buffer, message.byteOffset, message.byteLength)
        : undefined;
      let frame: Frame | undefined = bytes && decodeReplyBatch(bytes, pool);
      if (frame === undefined) {
        if (creditFast && bytes && bytes.byteLength === 40 && bytes.getUint32(0, true) === 13) {
          if (adjacent.length) {
            const settled = receive.settle(adjacent);
            if (settled instanceof Promise) return this.resumeCredit(settled, batch, i + 1, creditFast, bytes);
            empty(adjacent);
          }
          if (creditFast(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), bytes.getUint32(28, true), readU64(bytes, 32))) continue;
        }
        try {
          frame = (bytes && decodeCredit(bytes, pool)) ?? codec.decode(message instanceof Uint8Array ? message : new Uint8Array(message));
          frame = this.assemble(frame, message.byteLength, codec, batch.attempt);
        } catch {
          this.assembling = undefined;
          return this.invalid(batch);
        }
        if (frame === undefined) continue;
        if (frame.tag !== 'Batch' || !isAdjacentBatch(frame)) {
          if (adjacent.length) {
            const settled = receive.settle(adjacent);
            if (settled instanceof Promise) return this.resumeFrame(settled, batch, i + 1, frame);
            empty(adjacent);
          }
          const handled = receive.frame(frame);
          if (handled instanceof Promise) return this.resume(handled, batch, i + 1);
          continue;
        }
      }
      if (adjacent.length && (frame.values[6].length > 0) !== (adjacent[0].values[6].length > 0)) {
        const settled = receive.settle(adjacent);
        if (settled instanceof Promise) return this.resume(settled, batch, i + 1, frame);
        empty(adjacent);
      }
      adjacent.push(frame);
    }
    if (adjacent.length) return receive.settle(adjacent);
  }

  private invalid({adjacent, receive}: Incoming): void | Promise<void> {
    if (adjacent.length) {
      const settled = receive.settle(adjacent);
      if (settled instanceof Promise) return settled.then(() => receive.invalid());
    }
    return receive.invalid();
  }

  private resume(done: Promise<void>, batch: Incoming, next: number, reply?: Batch): Promise<void> {
    return done.then(() => {
      if (reply) {
        empty(batch.adjacent);
        batch.adjacent.push(reply);
      }
      return this.drain(batch, next);
    });
  }

  private resumeFrame(done: Promise<void>, batch: Incoming, next: number, frame: Frame): Promise<void> {
    return done.then(() => {
      empty(batch.adjacent);
      const handled = batch.receive.frame(frame);
      return handled instanceof Promise ? this.resume(handled, batch, next) : this.drain(batch, next);
    });
  }

  private resumeCredit(done: Promise<void>, batch: Incoming, next: number, credit: NonNullable<Receive['credit']>,
    bytes: DataView): Promise<void> {
    return done.then(() => {
      empty(batch.adjacent);
      if (!credit(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), bytes.getUint32(28, true), readU64(bytes, 32))) {
        const handled = batch.receive.frame(decodeCredit(bytes, batch.pool)!);
        if (handled instanceof Promise) return this.resume(handled, batch, next);
      }
      return this.drain(batch, next);
    });
  }

  // A Piece joins the open record and yields its frame only when the record is whole. A Reset
  // discards an open record, and a Batch before its last Piece breaks the publisher's order. A
  // Batch carrying a Complete, whole or assembled, stays within the offer this connection made.
  private assemble(frame: Frame, size: number, codec: Codec<Frame>, attempt: number): Frame | undefined {
    const open = this.assembling?.attempt === attempt ? this.assembling : undefined;
    if (frame.tag !== 'Piece') {
      if (size > this.recordLimit && carriesComplete(frame)) throw new Error('a Complete outside the record limit');
      if (open === undefined) return frame;
      if (frame.tag === 'Batch') throw new Error('a Batch interrupted a Piece transfer');
      if (frame.tag === 'Reset') this.assembling = undefined;
      return frame;
    }
    const [transfer, total, offset, data] = frame.values;
    if (data.byteLength === 0) throw new Error('an empty Piece');
    let record: Assembling;
    if (open === undefined) {
      if (offset !== 0 || total > this.recordLimit) throw new Error('a Piece transfer outside the record limit');
      record = {attempt, transfer, record: new Uint8Array(total), at: 0};
    } else record = open;
    if (record.transfer !== transfer || record.record.byteLength !== total || record.at !== offset ||
      data.byteLength > total - offset) throw new Error('a Piece out of order');
    record.record.set(data, offset);
    record.at += data.byteLength;
    if (record.at < total) { this.assembling = record; return undefined; }
    this.assembling = undefined;
    const whole = codec.decode(record.record);
    if (!carriesComplete(whole)) throw new Error('a Piece record without a Complete');
    return whole;
  }
}
