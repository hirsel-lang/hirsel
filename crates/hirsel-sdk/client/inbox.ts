import type {Codec} from './protocol/codec.js';
import {Frame, type CallCredit, type Done, type QueueReply} from './protocol/frame.js';

type Batch = Extract<Frame, {tag: 'Batch'}>;
type CreditFrame = Extract<Frame, {tag: 'Credit'}>;
type ReturnedOutcome = {tag: 'Returned'; value: Uint8Array};
type PooledQueueReply = {send_id: bigint; handle: bigint; epoch: bigint; position: bigint; result: {tag: 'Decided'; value: ReturnedOutcome}};
type PooledDone = {stream: {t: bigint; n: bigint}; p: bigint; outcome: ReturnedOutcome};
type PooledCreditOption = {tag: 'Some'; value: CallCredit};
interface BatchSlot {
  readonly frame: Batch;
  readonly credit: PooledCreditOption;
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

  takeBatch(): BatchSlot {
    if (this.batchUsed < this.batches.length) {
      const slot = this.batches[this.batchUsed++];
      slot.frame.values[4].length = 0;
      slot.frame.values[6].length = 0;
      return slot;
    }
    const credit: PooledCreditOption = {tag: 'Some', value: {calls: 0n, byte_count: 0n, share_calls: 0, share_bytes: 0n}};
    const frame: Batch = {tag: 'Batch', values: [0n, holderServer, 0n, emptyList, [], emptyList, [], noCredit]};
    const slot: BatchSlot = {frame, credit};
    this.batches.push(slot);
    this.batchUsed++;
    return slot;
  }

  takeOrdered(sendId: bigint, handle: bigint, epoch: bigint, position: bigint, outcome: ReturnedOutcome): QueueReply {
    if (this.orderedUsed < this.ordered.length) {
      const row = this.ordered[this.orderedUsed++];
      row.send_id = sendId;
      row.handle = handle;
      row.epoch = epoch;
      row.position = position;
      row.result.value = outcome;
      return row;
    }
    const row: PooledQueueReply = {send_id: sendId, handle, epoch, position, result: {tag: 'Decided', value: outcome}};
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
      values[4].length = 0;
      values[6].length = 0;
    }
    for (let i = 0; i < this.orderedUsed; i++) this.ordered[i].result.value = emptyOutcome;
    for (let i = 0; i < this.doneUsed; i++) this.done[i].outcome = emptyOutcome;
    this.batchUsed = this.orderedUsed = this.doneUsed = this.creditUsed = 0;
  }
}

type Incoming = {attempt: number; data: unknown[]; bytes: bigint; pool: FramePool; drain(): void | Promise<void>};
interface Receive {
  schedule: (drain: () => void | Promise<void>) => void;
  frame: (frame: Frame) => void | Promise<void>;
  settle: (frames: readonly Batch[]) => void | Promise<void>;
  invalid: () => void | Promise<void>;
  capacity: (bytes: bigint) => void;
}

const holderServer = {tag: 'Holder' as const};
const readerServer = {tag: 'Reader' as const};
const noCredit = {tag: 'None' as const};
const emptyList: never[] = [];
const emptyOutcome: ReturnedOutcome = {tag: 'Returned', value: new Uint8Array(0)};

function readU32(b: Uint8Array, at: number): number {
  return (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;
}

function readU64(b: Uint8Array, at: number): bigint {
  const lo = (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;
  const hi = (b[at + 4] | (b[at + 5] << 8) | (b[at + 6] << 16) | (b[at + 7] << 24)) >>> 0;
  return hi === 0 ? BigInt(lo) : (BigInt(hi) << 32n) | BigInt(lo);
}

function copyPayload(bytes: Uint8Array, start: number, length: number): Uint8Array {
  const out = new Uint8Array(length);
  if (length <= 16) {
    for (let i = 0; i < length; i++) out[i] = bytes[start + i];
  } else {
    out.set(bytes.subarray(start, start + length));
  }
  return out;
}

function decodeReplyBatch(bytes: Uint8Array, pool: FramePool): Batch | undefined {
  // Batch with only Returned replies from one kind of stored call.
  if (bytes.byteLength < 44 || bytes[0] !== 6) return;
  const by = readU32(bytes, 12);
  if (readU32(bytes, 0) !== 6 || by > 1 || readU32(bytes, 24) !== 0) return;
  const legacy = readU32(bytes, 28);
  if (!legacy && readU32(bytes, 32) !== 0) return;
  const limit = bytes.byteLength - (legacy ? 12 : 4);
  const count = legacy || readU32(bytes, 36), header = legacy ? 32 : 44;
  let at = legacy ? 32 : 40;
  if (!count || count > (limit - at) / header) return;
  // Validate the full reply span before acquiring pooled shells or copying payloads.
  let scan = at;
  for (let i = 0; i < count; i++) {
    if (scan > limit - header || readU32(bytes, scan + header - 8) !== 0) return;
    if (!legacy && readU32(bytes, scan + 32) !== 0) return;
    const length = readU32(bytes, scan + header - 4), next = scan + header + length;
    if (next > limit) return;
    scan = next;
  }
  if (legacy) {
    if (readU32(bytes, scan) !== 0 || readU32(bytes, scan + 4) !== 0) return;
    scan += 8;
  }
  const creditTag = readU32(bytes, scan);
  if (!((creditTag === 0 && scan + 4 === bytes.byteLength) || (creditTag === 1 && scan + 32 === bytes.byteLength))) return;
  const slot = pool.takeBatch();
  const {values} = slot.frame;
  const done = values[4], ordered = values[6];
  for (let i = 0; i < count; i++) {
    const length = readU32(bytes, at + header - 4);
    // A user-supplied result decoder can inspect or transfer its entire backing buffer.
    // Parse in place, then isolate only the payload that crosses that boundary.
    const outcome: ReturnedOutcome = {tag: 'Returned', value: copyPayload(bytes, at + header, length)};
    if (legacy) done.push(pool.takeDone(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), outcome));
    else ordered.push(pool.takeOrdered(readU64(bytes, at), readU64(bytes, at + 8), readU64(bytes, at + 16), readU64(bytes, at + 24), outcome));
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
    grant.share_calls = readU32(bytes, scan + 20);
    grant.share_bytes = readU64(bytes, scan + 24);
    values[7] = slot.credit;
  }
  return slot.frame;
}

function decodeCredit(bytes: Uint8Array, pool: FramePool): CreditFrame | undefined {
  if (bytes.byteLength !== 40 || bytes[0] !== 13) return;
  if (readU32(bytes, 0) !== 13) return;
  return pool.takeCredit(readU64(bytes, 4), readU64(bytes, 12), readU64(bytes, 20), readU32(bytes, 28), readU64(bytes, 32));
}

// A host command seals the current read-ahead group.
export class Inbox {
  private tail?: Incoming;
  private buffered = 0n;
  private endedAttempt?: number;
  private activePool?: FramePool;

  seal(): void { this.tail = undefined; }

  receiver(attempt: number, codec: Codec<Frame>, limit: bigint, receive: Receive): ({data}: {data: unknown}) => void {
    let spare: Incoming | undefined;
    const group = (): Incoming => {
      const data: unknown[] = [], adjacent: Batch[] = [], pool = new FramePool();
      const batch: Incoming = {attempt, data, bytes: 0n, pool, drain: () => {
        if (this.tail === batch) this.seal();
        const finish = () => {
          this.buffered -= batch.bytes;
          data.length = adjacent.length = 0;
          pool.release();
          if (this.activePool === pool) this.activePool = undefined;
          spare = batch;
        };
        if (this.endedAttempt === attempt) { finish(); return; }
        this.activePool = pool;
        try {
          const drained = this.drain(data, adjacent, codec, receive, 0, pool);
          if (drained instanceof Promise) return drained.finally(finish);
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
      const length = data instanceof ArrayBuffer || data instanceof Uint8Array ? data.byteLength : 0;
      const bytes = BigInt(Math.max(1, length));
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

  private drain(messages: unknown[], adjacent: Batch[], codec: Codec<Frame>, receive: Receive, start = 0, pool = this.activePool!): void | Promise<void> {
    for (let i = start; i < messages.length; i++) {
      const message = messages[i];
      let frame: Frame;
      try {
        if (!(message instanceof ArrayBuffer) && !(message instanceof Uint8Array)) throw new Error('binary Frame required');
        const bytes = message instanceof Uint8Array ? message : new Uint8Array(message);
        frame = (codec === Frame ? decodeReplyBatch(bytes, pool) ?? decodeCredit(bytes, pool) : undefined) ?? codec.decode(bytes);
      } catch {
        if (adjacent.length) {
          const settled = receive.settle(adjacent);
          if (settled instanceof Promise) return settled.then(() => receive.invalid());
        }
        return receive.invalid();
      }
      const ordered = frame.tag === 'Batch' && frame.values[6].length > 0;
      if (frame.tag === 'Batch' && !frame.values[3].length && !frame.values[5].length && (ordered
        ? !frame.values[4].length && frame.values[6].every(({result}) => result.tag === 'Decided' &&
          (result.value.tag === 'Returned' || result.value.tag === 'Failed'))
        : frame.values[4].length > 0 && frame.values[4].every(({outcome}) =>
          outcome.tag === 'Returned' || outcome.tag === 'Failed'))) {
        if (adjacent.length && ordered !== (adjacent[0].values[6].length > 0)) {
          const settled = receive.settle(adjacent);
          if (settled instanceof Promise) {
            return settled.then(() => {
              adjacent.length = 0;
              adjacent.push(frame);
              return this.drain(messages, adjacent, codec, receive, i + 1, pool);
            });
          }
          adjacent.length = 0;
        }
        adjacent.push(frame);
      } else {
        if (adjacent.length) {
          const settled = receive.settle(adjacent);
          if (settled instanceof Promise) {
            return settled.then(() => {
              adjacent.length = 0;
              const handled = receive.frame(frame);
              return handled instanceof Promise
                ? handled.then(() => this.drain(messages, adjacent, codec, receive, i + 1, pool))
                : this.drain(messages, adjacent, codec, receive, i + 1, pool);
            });
          }
          adjacent.length = 0;
        }
        const handled = receive.frame(frame);
        if (handled instanceof Promise) return handled.then(() => this.drain(messages, adjacent, codec, receive, i + 1, pool));
      }
    }
    if (adjacent.length) return receive.settle(adjacent);
  }
}
