// A `BoardTransport` over the real `hirsel.17` TypeScript client. Every installation is a real `Client`
// (`live.js`). `Loopback` serves the shared `place.ts` Place in process: its socket decodes the client's
// frames and answers with frames it encodes, both with the real `protocol/frame.js` codec. `hirsel17.ts`
// connects the same installations to a served `board.hirsel` Place instead. The client's own kernel,
// queues, ordered streams, Batch publication, cover and Round proof decide what each installation holds.
//
// The Loopback Place reads each Hello's `max_record_bytes` and keeps every Batch carrying a Complete within the
// lesser of it and its own ceiling: replies and other images go in their own Batches, and an image whose own
// Batch cannot fit ends that instance with `Refused(Budget(Room))`. A `deltas` Loopback sends a change to an
// image a connection holds as a Delta.
//
// What is test glue, not client code:
// - `Binding`: the board's argument, result, row and query-value codecs. `Loopback` uses bigint-aware JSON
//   and `place.ts` `encodeKey`; `hirsel17.ts` uses the generated bindings.
// - The feed spec each subscription hands `Client.subscribe`, which attaches it to the client's own `feeds`: the query descriptor,
//   key and row codecs, and the Place's `Denied` value read as `Revoked`. The fold itself is client code.
// - The release a durable `Net` names as the verified code its installations boot offline, and the device
//   policy that lets them reopen a pin offline. The pin itself is the client's own (`Client.feeds`).
// - The logs. `frames` records the client's `Call` and `Subscribe` frames and each `Batch` delivered to it;
//   handshake, credit, resume and ping frames are left out, as the laws count application traffic only.
//   `sends` records every call start the Place receives, a resend of a decided position included.
import {mkdtempSync} from 'node:fs';
import {join} from 'node:path';
import {Client, type Fate, type Publication} from '../../client/live.js';
import {MemoryStorage} from '../../client/memory.js';
import type {Storage} from '../../client/persistence.js';
import {NodeStorage} from '../../client/node.js';
import type {Artifact} from '../../client/kept.js';
import {Frame, Group, QueueReply, type Coverage as WireCoverage, type Outcome as WireOutcome, Round,
  type Want} from '../../client/protocol/frame.js';
import {subscriptionReader, type Sub, type SubscriptionControl} from '../../client/image.js';
import type {Clock, Socket} from '../../client/browser.js';
import type {Coverage} from '../../client/local.js';
import type {BatchTrace} from './trace.ts';
import type {BoardApi} from './board.ts';
import {COMMANDS, LAST, Place, hex, print, tuple, u64, type Answer, type CommandName, type Query} from './place.ts';
import {DENIED, LOOPBACK, NAMES, QUERY_KIND, SELECTED, WITHHELD, callerOf, decodeJson, encodeJson, slotIndex, text, treeKey,
  utf8, type Binding, type QueryName} from './binding.ts';
import {OWNER, ROOM, seeding, type ClientLogs, type Failure, type LimitedInstallation,
  type LimitedTransport, type OutboxEntry, type PlaceEffect, type Release, type Resources, type Seed, type Stamps,
  type WireCounters} from './transport.ts';


const now = () => Number(process.hrtime.bigint() / 1000n);
const intentKey = (bytes: Uint8Array) => bytes.reduce((n, byte) => n << 8n | BigInt(byte), 0n);
const equalBytes = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, i) => byte === b[i]);

// --- The Place's side of the wire ------------------------------------------------------------------------

interface Stream { through: bigint | undefined; readonly replies: Map<bigint, WireOutcome> }
type Unit = {readonly kind: 'content'; readonly publisher: number; readonly groups: Group[]; readonly round: Round}
  | {readonly kind: 'fate'; readonly publisher: number; readonly reply: QueueReply}
  | {readonly kind: 'ended'; readonly publisher: number; readonly frame: Frame};
/** `rows`: the image this connection holds for the subscription, by slot and key, so a change can go out as a Delta. */
interface ServedSub { readonly id: number; readonly query: Query; last?: string; progress?: string;
  rows?: Map<string, string>; denied?: boolean }
const GRANT = {calls: 0n, byte_count: 0n, share_calls: 16, share_bytes: 262144n};
const STORE = {hi: 0x169n, lo: 1n};
/** The Place's own record ceiling: half its session budget, capped at u32. */
const CEILING = 0xffff_ffff;
const NONE = {tag: 'None'} as const;
const batchFrame = (version: bigint, groups: Group[], replies: QueueReply[], round: Round | undefined): Frame =>
  ({tag: 'Batch', values: [version, {tag: 'Holder'}, 0n, groups, [], [], replies, NONE, round ? {tag: 'Some', value: round} : NONE]});
// A Batch's fixed framing: every field but its groups, replies and Round.
const BATCH_HEADER = Frame.encode(batchFrame(0n, [], [], undefined)).length;
const hasComplete = (frame: Frame) => frame.tag === 'Batch' && frame.values[3].some(g => g.tag === 'Complete');

/** One connection as an installation holds it: its socket and the delivery controls the laws drive. */
export interface Wire {
  readonly socket: Socket;
  readonly stagedBytes: number;
  /** Outstanding wire subscriptions, counted at the Loopback Place or the served relay. */
  readonly serving: number;
  /** The Place went away under this connection, as a network loss would take it. */
  hangUp(code?: number): void;
  /** Deliver the oldest held unit of a kind, or every held unit in one Batch; answers its publisher stamp. */
  release(what: Release): number | undefined;
  /** Deliver each held unit as its own Batch, in order. */
  drain(): number | undefined;
  /** Stage every held unit as one Batch cut into ordered Pieces of at most `frame` bytes; answers how many. */
  pieces?(frame: number): number;
  /** Deliver the next `count` staged Pieces. */
  send?(count: number): void;
  /** The Place drops this connection's images and owes each live subscription a fresh Complete. */
  repair?(): void;
}

/** A Place the installations connect to. */
export interface Net {
  readonly binding: Binding;
  readonly url: string;
  readonly crashDurable: boolean;
  /** The verified code an installation boots offline; without it no pin is kept. */
  readonly release?: readonly Artifact[];
  /** One installation's durable storage; `reopen` opens it again as a restarted process would. */
  storage(id: string, reopen: boolean): Storage;
  connect(install: RealInstallation, caller: string, protocols: string[]): Wire;
  credential?(caller: string): Promise<Uint8Array>;
  /** Resolves once the Place has answered everything sent to it and gone quiet. */
  quiet?(): Promise<void>;
  adopt(install: RealInstallation): void;
  drop(install: RealInstallation): void;
}

/** One connection, as the Place serves it. Handshake and credit frames go out at once; Batches queue as units. */
class Conn implements Wire {
  private readonly subs = new Map<number, ServedSub>();
  private readonly claims = new Map<bigint, {readonly stream: string; readonly epoch: bigint}>();
  private units: Unit[] = [];
  private staged: Uint8Array[] = [];
  private transfers = 0n;
  private version = 0n;
  private nextSend = 0n;
  private credit = GRANT;
  /** The Hello's `max_record_bytes`, and the session ceiling: the lesser of it and the Place's own. */
  private offer = 0;
  private ceiling = 0;
  closed = false;
  readonly socket: Socket;

  private readonly net: Loopback;
  private readonly install: RealInstallation;
  private readonly caller: string;

  constructor(net: Loopback, install: RealInstallation, caller: string) {
    this.net = net; this.install = install; this.caller = caller;
    const self = this;
    this.socket = {
      binaryType: '', onopen: null, onmessage: null, onclose: null, onerror: null,
      send(data) { if (!self.closed) self.receive(Frame.decode(data)); },
      close() { self.drop(); },
    };
    queueMicrotask(() => { if (!this.closed) this.socket.onopen?.(); });
  }

  get serving() { return this.subs.size; }
  get stagedBytes() {
    const pieces = this.staged.reduce((bytes, piece) => bytes + piece.length, 0);
    return this.units.reduce((n, u) => n + (u.kind === 'fate' ? QueueReply.encode(u.reply).length
      : u.kind === 'ended' ? Frame.encode(u.frame).length
      : Round.encode(u.round).length + u.groups.reduce((bytes, g) => bytes + Group.encode(g).length, 0)), pieces);
  }

  hangUp(code = 1006) {
    if (this.closed) return;
    this.drop();
    queueMicrotask(() => this.socket.onclose?.({code}));
  }

  private drop() {
    if (!this.closed) this.install.closed();
    this.closed = true;
    this.units = [];
    this.staged = [];
    this.net.forget(this);
  }

  private emit(frame: Frame) { this.post(Frame.encode(frame)); }

  // A socket delivers each message in its own task, so the client may drain one before the next arrives.
  private post(data: Uint8Array) {
    setImmediate(() => { if (!this.closed) this.socket.onmessage?.({data}); });
  }

  private receive(frame: Frame) {
    switch (frame.tag) {
      case 'Hello':
        this.offer = frame.values[3];
        this.ceiling = Math.min(this.offer, CEILING);
        this.emit({tag: 'Welcome', values: [callerOf(this.caller), 1n, GRANT, 262144, 262144n, LOOPBACK.identity.digest,
          LOOPBACK.identity.target, LOOPBACK.identity.n_place, 14000000n, 5184000000n, STORE, 0,
          {item_bytes: 262132, positions: 64, retained_bytes: 262144n}]});
        frame.values[0].forEach((_, i) => this.emit({tag: 'Placed', value: {tag: 'Ready', value: i}}));
        return;
      case 'Ping': this.emit({tag: 'Pong', value: frame.value}); return;
      case 'Window': {
        const [epoch, requested, usedCalls, usedBytes] = frame.values;
        this.nextSend = usedCalls;
        const calls = usedCalls + BigInt(requested.calls), bytes = usedBytes + requested.byte_count;
        if (calls > this.credit.calls || bytes > this.credit.byte_count) {
          this.credit = {...GRANT, calls: calls > this.credit.calls ? calls : this.credit.calls,
            byte_count: bytes > this.credit.byte_count ? bytes : this.credit.byte_count};
          this.emit({tag: 'Credit', values: [epoch, this.credit]});
        }
        return;
      }
      case 'QueueResume': {
        const {stream, epoch, settled, allocated} = frame.value;
        const key = `${stream.t}:${stream.n}`, handle = BigInt(this.claims.size + 1);
        this.claims.set(handle, {stream: key, epoch});
        this.net.stream(key);
        this.emit({tag: 'QueueReady', values: [stream, epoch, {tag: 'Owned', values: [handle, settled, allocated]}]});
        return;
      }
      case 'Subscribe': {
        const [id, slot, args] = frame.values;
        const name = NAMES[slot] as keyof typeof QUERY_KIND;
        const kind = QUERY_KIND[name];
        if (!kind) throw new Error(`Subscribe to non-query slot ${slot}`);
        const sub = {id, query: {kind, args: decodeJson(args)} as Query};
        this.subs.set(id, sub);
        this.install.subscribed(id, this.offer);
        this.install.log('out', 'subscribe');
        this.round([sub]);
        this.install.flush(this);
        return;
      }
      case 'Unsubscribe': this.subs.delete(frame.value); return;
      case 'Call': {
        const [starts] = frame.values;
        for (const start of starts) {
          if (start.tag !== 'NumberedStart' && start.tag !== 'OnceStart') throw new Error(`unexpected call start ${start.tag}`);
          const [length, item] = start.values;
          if (length !== item.arg.length) throw new Error('CallPiece is not served');
          this.call(this.nextSend++, item.handle, item.epoch, item.position, item.slot, item.arg, start.tag === 'OnceStart');
        }
        this.install.log('out', undefined);
        this.net.round(this);
        this.install.flush(this);
        return;
      }
      default:
        throw new Error(`frame ${frame.tag} is not served`);
    }
  }

  private call(sendId: bigint, handle: bigint, epoch: bigint, position: bigint, slot: number, arg: Uint8Array, once: boolean) {
    const claim = this.claims.get(handle);
    if (!claim || claim.epoch !== epoch) throw new Error('call on an unclaimed queue');
    const stream = this.net.stream(claim.stream);
    const label = this.install.labelAt(position, once ? arg : undefined);
    this.install.sent(label, handle, position);
    let outcome = stream.replies.get(position);
    if (!outcome) {
      const name = NAMES[slot] as CommandName;
      const {outcome: decided} = this.net.place.execute(this.caller, claim.stream, name, decodeJson(arg), label);
      outcome = {tag: 'Returned', value: encodeJson(decided.ok ? {tag: 'Ok', value: decided.value} : {tag: 'Error', reason: {tag: decided.reason}})};
      stream.replies.set(position, outcome);
      if (!once) stream.through = position;
    }
    if (this.install.lossy) return;
    this.units.push({kind: 'fate', publisher: now(), reply: {send_id: sendId, handle, epoch, position,
      result: once ? {tag: 'OnceDecided', value: outcome} : {tag: 'Decided', value: outcome}}});
  }

  private progress(due: number[] = []): Round {
    return {advances: [...this.claims].map(([handle, {stream}]) => {
      const through = this.net.stream(stream).through;
      return [handle, through === undefined ? {tag: 'None'} : {tag: 'Some', value: through}];
    }), due};
  }

  /** Changed rows need a Complete, or a Delta on an image this connection holds. Queue progress alone needs only a Round. */
  round(subs: Iterable<ServedSub> = this.subs.values()) {
    const round = this.progress();
    const progress = print(round.advances);
    const groups: Group[] = [];
    let changed = false;
    for (const sub of [...subs]) {
      const answer = this.net.place.answer(this.caller, sub.query);
      if (answer.print === sub.last && progress === sub.progress) continue;
      if (answer.print !== sub.last) {
        if (groups.length >= this.net.groupSlots) {
          round.due.push(sub.id);
          changed = true;
          continue;
        }
        const rows = imageRows(answer);
        const group = this.net.deltas && sub.rows && sub.denied === answer.denied ? delta(sub, sub.rows, rows)
          : complete(sub, answer);
        if (group.tag === 'Complete' && !this.fits(group, round)) { this.refuse(sub, group, round); continue; }
        groups.push(group);
        sub.last = answer.print;
        sub.rows = rows;
        sub.denied = answer.denied;
      }
      changed = true;
      sub.progress = progress;
    }
    if (changed) this.units.push({kind: 'content', publisher: now(), groups, round});
  }

  /** A Complete fits when its own Batch, the Complete and its Round with no reply or other image, is within the ceiling. */
  private fits(group: Group, round: Round) { return Frame.encode(batchFrame(0n, [group], [], round)).length <= this.ceiling; }

  /** The image alone cannot fit: only this instance ends, with the bytes it asked for and the room the session has. */
  private refuse(sub: ServedSub, group: Group, round: Round) {
    const requested = BigInt(Frame.encode(batchFrame(0n, [group], [], round)).length - BATCH_HEADER);
    const available = BigInt(Math.max(0, this.ceiling - BATCH_HEADER));
    this.subs.delete(sub.id);
    this.units.push({kind: 'ended', publisher: now(),
      frame: {tag: 'Ended', values: [sub.id, {tag: 'Refused', value: {tag: 'Budget', value: {requested, available}}}]}});
  }

  /** The Place drops every image it serves here: a Round names them due, and each is owed a fresh Complete. */
  repair() {
    const subs = [...this.subs.values()];
    for (const sub of subs) { sub.last = undefined; sub.rows = undefined; }
    this.units.push({kind: 'content', publisher: now(), groups: [], round: this.progress(subs.map(s => s.id))});
    this.round();
  }

  deferImage() {
    const next = this.units.find(u => u.kind === 'content');
    if (!next?.groups.length) throw new Error('Missing Complete');
    const due = [next.groups[0].values[0]];
    this.units.unshift({kind: 'content', publisher: now(), groups: [], round: {...next.round, due}});
  }

  release(what: Release): number | undefined {
    return this.deliver(what === 'all' ? this.units.splice(0) : (() => {
      const i = this.units.findIndex(u => u.kind === what);
      return i < 0 ? [] : this.units.splice(i, 1);
    })());
  }

  private deliver(units: Unit[]): number | undefined {
    if (units.length === 0) return;
    this.install.trace?.publishers.push(Math.max(...units.map(u => u.publisher)));
    for (const frame of this.records(units)) this.post(this.sent(frame));
    this.install.log('in', undefined);
    return Math.max(...units.map(u => u.publisher));
  }

  pieces(frame: number): number {
    const units = this.units.splice(0);
    this.install.trace?.publishers.push(Math.max(...units.map(u => u.publisher)));
    for (const record of this.records(units)) {
      const data = this.sent(record);
      if (record.tag !== 'Batch') { this.staged.push(data); continue; }
      const transfer = ++this.transfers, count = Math.ceil(data.length / frame);
      for (let at = 0; at < data.length; at += frame)
        this.staged.push(Frame.encode({tag: 'Piece', values: [transfer, data.length, at, data.slice(at, at + frame)]}));
      for (const g of record.values[3]) this.install.served(g.values[0], {pieces: count});
    }
    this.install.log('in', undefined);
    return this.staged.length;
  }

  send(count: number) { for (const data of this.staged.splice(0, count)) this.post(data); }

  /** Encodes a record and tells the installation what it carries for each subscription instance. */
  private sent(frame: Frame): Uint8Array {
    const data = Frame.encode(frame);
    if (frame.tag === 'Ended') this.install.served(frame.values[0], {ended: ROOM});
    if (frame.tag === 'Reset') this.install.reset();
    if (frame.tag === 'Batch') for (const g of frame.values[3]) if (g.tag === 'Complete') this.install.served(g.values[0], {record: data.length});
    return data;
  }

  /** Held units as records, in order. A Batch is cut wherever a Complete would no longer fit the ceiling beside
   * replies or other images; each Complete then goes with its own Round in a Batch of its own. */
  private records(units: Unit[]): Frame[] {
    const out: Frame[] = [];
    let open: Unit[] = [];
    const flush = () => { if (open.length) out.push(...this.batches(open)); open = []; };
    for (const u of units) {
      if (u.kind === 'ended') { flush(); out.push(u.frame); continue; }
      const next = [...open, u];
      if (open.length && !this.within(this.batch(next))) flush();
      open.push(u);
    }
    flush();
    return out;
  }

  private within(frame: Frame) { return !hasComplete(frame) || Frame.encode(frame).length <= this.ceiling; }

  private batches(units: Unit[]): Frame[] {
    const whole = this.batch(units);
    if (this.within(whole) || units.length !== 1 || units[0]!.kind !== 'content') return [whole];
    const [u] = units as [Extract<Unit, {kind: 'content'}>];
    return u.groups.map(g => batchFrame(++this.version, [g], [], u.round));
  }

  private batch(units: Unit[]): Frame {
    const groups: Group[] = [], replies: QueueReply[] = [];
    let round: Round | undefined;
    for (const u of units) {
      if (u.kind === 'content') { groups.push(...u.groups); round = u.round; } else if (u.kind === 'fate') replies.push(u.reply);
    }
    return batchFrame(++this.version, groups, replies, round);
  }

  drain(): number | undefined {
    let publisher: number | undefined;
    while (this.units.length) publisher = this.deliver(this.units.splice(0, 1));
    return publisher;
  }
}

// The half-open data-tree interval of a typed span over 16-byte card keys; an empty one certifies nothing.
const after = (key: Uint8Array) => {
  const out = key.slice();
  for (let i = out.length - 1; i >= 0 && ++out[i]! === 256; i--) out[i] = 0;
  return out;
};
function halfOpen(slot: string, coverage: Coverage | undefined): WireCoverage[] {
  if (coverage?.tag !== 'Covered') return [];
  const spans = coverage.spans.flatMap(({lo, hi}) => {
    if (lo.tag === 'Unbounded' || hi.tag === 'Unbounded') throw new RangeError('UnboundedPage');
    const [from, to] = [lo.tag === 'Included' ? lo.key : after(lo.key), hi.tag === 'Excluded' ? hi.key : after(hi.key)];
    return hex(from) < hex(to) ? [{lo: {tag: 'Some' as const, value: treeKey(slot, from)}, hi: {tag: 'Some' as const, value: treeKey(slot, to)}}] : [];
  });
  return [{tag: 'Covered', values: [spans, {tag: 'None'}]}];
}

/** A query answer's rows by slot and key, each as its encoded row. */
function imageRows(answer: Answer): Map<string, string> {
  const rows = new Map<string, string>();
  for (const [slot, image] of answer.image) for (const [key, row] of image) rows.set(`${slot}/${key}`, text.decode(encodeJson(row)));
  return rows;
}

const hexBytes = (key: string) => Uint8Array.from(key.match(/../g)!.map(b => parseInt(b, 16)));

/** The rows that changed from `before` to `after`, a removed row as None. */
function delta(sub: ServedSub, before: Map<string, string>, after: Map<string, string>): Group {
  const row = (at: string, value: string | undefined) => {
    const [slot, key] = at.split('/') as [string, string];
    return {slot: slotIndex(sub.query.kind, slot), key: treeKey(slot, hexBytes(key)),
      value: value === undefined ? NONE : {tag: 'Some' as const, value: utf8.encode(value)}};
  };
  const rows = [...after].filter(([at, v]) => before.get(at) !== v).map(([at, v]) => row(at, v));
  for (const at of before.keys()) if (!after.has(at)) rows.push(row(at, undefined));
  return {tag: 'Delta', values: [sub.id, NONE, rows, [], []]};
}

function complete(sub: ServedSub, answer: Answer): Group {
  const page = sub.query.kind === 'page';
  if (answer.denied) return {tag: 'Complete', values: [sub.id, page ? encodeJson(WITHHELD) : Uint8Array.of(DENIED), [], []]};
  const rows = [...answer.image].flatMap(([slot, rows]) => [...rows].map(([key, row]) => ({
    slot: slotIndex(sub.query.kind, slot), key: treeKey(slot, hexBytes(key)),
    value: {tag: 'Some' as const, value: encodeJson(row)}})));
  // Half-open spans over data-tree keys, as the wire states them. Only `cards` and `tallies` disclose one.
  const span = (slot: string, lo: Uint8Array, hi: Uint8Array): WireCoverage =>
    ({tag: 'Covered', values: [[{lo: {tag: 'Some', value: treeKey(slot, lo)}, hi: {tag: 'Some', value: treeKey(slot, hi)}}], {tag: 'None'}]});
  const {query} = sub;
  if (page) return {tag: 'Complete', values: [sub.id, encodeJson(answer.value), rows,
    halfOpen('cards', answer.coverage.cards).map(cover => ({slot: 0, cover}))]};
  const cover = query.kind === 'tally' ? {slot: 0, cover: span('tallies', u64(query.args), u64(query.args + 1n))}
    : query.kind === 'window' ? {slot: 0, cover: span('cards', tuple([query.args.project, query.args.low], 2), tuple([query.args.project, query.args.high], 2))}
    : {slot: 0, cover: span('cards', tuple([query.args.project, 0n], 2), tuple([query.args.project + 1n, 0n], 2))};
  if (query.kind === 'all' && query.args.project === LAST) throw new RangeError('project');
  return {tag: 'Complete', values: [sub.id, Uint8Array.of(SELECTED), rows, [cover]]};
}

// The storage calls and snapshot reads of a durable Loopback's installations still in flight. A disk write or
// digest finishes outside the turns `settle` counts, so `quiet` waits for these to finish rather than for a
// guessed delay. A lease's `lost` never settles while it is held and is not counted.
class InFlight {
  private readonly pending = new Set<Promise<unknown>>();
  private started = 0;
  track<T>(result: T): T {
    if (!(result instanceof Promise)) return result;
    this.started++;
    const done = result.then(lease, () => {});
    this.pending.add(done);
    void done.finally(() => this.pending.delete(done));
    return result.then(lease) as T;
  }
  wrap<S extends object>(target: S): S {
    return new Proxy(target, {get: (t, key) => {
      const value = Reflect.get(t, key, t);
      if (key === 'kept' && value) return this.wrap(value);
      return typeof value === 'function' ? (...args: unknown[]) => this.track(value.apply(t, args)) : value;
    }});
  }
  // Quiet once nothing is on disk and a timer turn, which lets other host callbacks land, starts nothing new.
  async quiet(): Promise<void> {
    for (;;) {
      while (this.pending.size) await Promise.all(this.pending);
      const started = this.started;
      await new Promise(resolve => setTimeout(resolve, 10));
      if (!this.pending.size && this.started === started) return;
    }
  }
}
const lease = (value: unknown) => {
  const held = value as {release?: () => Promise<void>; lost?: Promise<void>} | null;
  return held && typeof held === 'object' && typeof held.release === 'function' && held.lost instanceof Promise
    ? {release: () => inFlight.track(held.release!()), lost: held.lost} : value;
};
// One counter for every durable Loopback in the process: settling one installation waits for all disk work.
const inFlight = new InFlight();

/** One code artifact named by its SHA-256, as a host verifies the release it boots. */
export async function artifact(name: string, bytes: Uint8Array): Promise<Artifact> {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes.slice()));
  return {ref: {name, digest, bytes: bytes.length}, bytes};
}

export class Loopback implements LimitedTransport, Net {
  readonly source = 'hirsel.17-loopback';
  readonly binding = LOOPBACK;
  groupSlots = Infinity;
  /** Send a change to an image a connection holds as a Delta, as the Runner does, instead of a fresh Complete. */
  readonly deltas: boolean;
  readonly url = 'ws://local-board/hirsel';
  readonly crashDurable: boolean;
  readonly release?: readonly Artifact[];
  readonly quiet?: () => Promise<void>;
  private readonly stores = new Map<string, Storage>();
  private readonly root?: string;
  readonly place = new Place();
  private readonly conns = new Set<Conn>();
  private readonly streams = new Map<string, Stream>();
  private readonly installs = new Set<RealInstallation>();

  // A `durable` Loopback keeps each installation in a `NodeStorage` directory with a verified release.
  constructor(seed: Seed, durable?: {readonly root: string; readonly release: readonly Artifact[]}, deltas = false) {
    this.deltas = deltas;
    this.crashDurable = !!durable;
    this.root = durable?.root;
    if (durable) {
      this.release = durable.release;
      this.quiet = () => inFlight.quiet();
    }
    seeding(seed).forEach(([command, args], i) => {
      const {outcome} = this.place.execute(OWNER, 'seed', COMMANDS[command], args, `seed${i}`);
      if (!outcome.ok) throw new Error(`SeedRefused ${command} ${outcome.reason}`);
    });
    this.place.effects.length = 0;
  }

  async install(name: string, caller: string, offer?: number): Promise<LimitedInstallation> {
    return RealInstallation.install(this, name, caller, offer);
  }

  storage(id: string): Storage {
    let storage = this.stores.get(id);
    if (!storage) this.stores.set(id, storage = this.root
      ? inFlight.wrap(new NodeStorage(mkdtempSync(join(this.root, `${id}-`)), {codeBytesMax: 1 << 20}))
      : new MemoryStorage());
    return storage;
  }

  async effects(): Promise<readonly PlaceEffect[]> { return [...this.place.effects]; }

  async close() { for (const i of [...this.installs]) await i.stop(); }

  connect(install: RealInstallation, caller: string): Conn {
    const conn = new Conn(this, install, caller);
    this.conns.add(conn);
    return conn;
  }
  forget(conn: Conn) { this.conns.delete(conn); }
  adopt(install: RealInstallation) { this.installs.add(install); }
  drop(install: RealInstallation) { this.installs.delete(install); }

  stream(key: string): Stream {
    let s = this.streams.get(key);
    if (!s) this.streams.set(key, s = {through: undefined, replies: new Map()});
    return s;
  }

  repair() {
    this.groupSlots = Infinity;
    for (const c of this.conns) c.round();
  }

  /** A Place round finished: every connection stages what changed for it; the others deliver unless held. */
  round(sender: Conn) {
    for (const c of this.conns) c.round();
    for (const i of this.installs) i.flushAll(sender);
  }
}

// --- The installation: a real Client plus the glue that reads it -----------------------------------------

interface Durable {
  readonly id: string;
  readonly name: string;
  readonly prefix: string;
  readonly logs: ClientLogs;
  /** Intent id (the client's) to the label the laws use, and the decoded arguments seen for it. */
  readonly labels: Map<bigint, string>;
  readonly intents: Map<bigint, {readonly entry: string; readonly args: unknown}>;
  /** Intents the client ended `LocallyUnknown`: their effect may or may not have happened. */
  readonly uncertain: Map<bigint, OutboxEntry>;
  /** Every key the client stored an image snapshot under. */
  readonly images: Set<string>;
  next: number;
  phase: string;
  connected: boolean;
  /** The receive limit the client is provisioned with when it opens; undefined for the client's default. */
  offer?: number;
}

/** What the Place sent one subscription instance, as this installation's handles share it. */
interface Served { offered: number; retries: number; pieces: number; record?: number; ended?: string }

let installs = 0;
const RESERVE = {bytes: 1024n, work: 256n};
// The room that makes the client offer exactly `offer`: past the 41,248 B frame floor a record may arrive as
// Pieces of at least 41,224 B, each adding a 24 B header.
const roomFor = (offer: number) => BigInt(offer <= 41248 ? offer : offer + 24 * Math.ceil(offer / 41224));

export class RealInstallation implements LimitedInstallation {
  readonly api: BoardApi;
  private client!: Client;
  trace?: BatchTrace;
  private conn?: Wire;
  private online: boolean;
  private held = false;
  lossy = false;
  private stopped = false;
  private epoch = 0;
  private last: Stamps = {publisher: 0, decoder: 0};
  private pendingPublisher = 0;
  private get feeds() { return this.client.feeds; }
  private store!: Storage;
  private readonly stops: (() => void)[] = [];
  private readonly instances = new WeakMap<Sub, Served>();
  private closes = 0;
  private resets = 0;
  caller: string;
  private readonly net: Net;
  private readonly durable: Durable;

  static async install(net: Net, name: string, caller: string, offer?: number): Promise<RealInstallation> {
    const durable: Durable = {id: `${name}-${++installs}`, name, prefix: name.toLowerCase(), next: 0,
      labels: new Map(), intents: new Map(), uncertain: new Map(), images: new Set(), phase: 'start', connected: false, offer,
      logs: {frames: [], connects: [], outbox_appends: [], sends: []}};
    const install = new RealInstallation(net, durable, caller, true);
    await install.open(false);
    return install;
  }

  constructor(net: Net, durable: Durable, caller: string, online: boolean) {
    this.net = net; this.durable = durable;
    this.caller = caller;
    this.online = online;
    const command = (name: CommandName) => Object.assign((args: unknown) => this.call(name, args), {entry: net.binding.entries[name]});
    const subscribe = (name: QueryName) => (args: unknown) => this.subscribe(name, args);
    this.api = Object.freeze({
      boardWindow: subscribe('board_window'), boardAll: subscribe('board_all'), boardTally: subscribe('board_tally'),
      boardPage: subscribe('board_page'), moveCard: command('move_card'), renameCard: command('rename_card'), increment: command('increment'),
      sendOnce: command('send_once'), setMember: command('set_member'), claim: command('claim'),
      addCard: command('add_card'), addComment: command('add_comment'), removeCard: command('remove_card'),
    }) as unknown as BoardApi;
  }

  get name() { return this.durable.name; }
  get logs() { return this.durable.logs; }

  /** Interests the Place is serving this installation, counted from the `Subscribe` and `Unsubscribe` it received. */
  get serving() { return this.conn?.serving ?? 0; }
  get holding() { return this.held; }
  awaitingSubscribe(sent: ReadonlySet<number>) {
    return this.feeds.handles().some(handle => {
      const state = subscriptionReader(handle)?.state as Sub | undefined;
      return state?.active && (state.wireId === undefined || !sent.has(state.wireId));
    });
  }
  /** Online and not yet admitted: a quiet Place does not mean this installation has settled. */
  get connecting() { return this.online && !this.stopped && this.client.state !== 'Ready'; }
  private get binding() { return this.net.binding; }

  async open(reopen: boolean) {
    const clock: Clock = {now: () => Date.now(), random: () => Math.random(),
      set: (fn, ms) => setTimeout(fn, ms).unref(), clear: id => clearTimeout(id as ReturnType<typeof setTimeout>)};
    const b = this.binding, net = this.net;
    const name = (want: Want) => b.names[b.wants.findIndex(w => w.identity.length === want.identity.length
      && w.identity.every((byte, i) => byte === want.identity[i]))] ?? '?';
    this.store = net.storage(this.durable.id, reopen);
    this.client = await Client.open({
      url: net.url, storage: this.noting(this.store), crashDurable: net.crashDurable, wants: b.wants,
      kinds: b.kinds, stubs: b.stubs, identity: b.identity, clock,
      frame: this.trace?.codec,
      returnedError: (want, bytes) => b.refusal(name(want), bytes) !== undefined,
      socket: (_, protocols) => this.socket(protocols),
      ...(net.credential && {credential: () => net.credential!(this.caller)}),
      feeds: {label: `${this.durable.name}/`, intentArgs: (key, args) => b.board(key.slice(key.indexOf('/') + 1), args)},
      ...(net.release && {offline: {release: net.release}}),
      // The client offers as `max_record_bytes` the largest record whose frames fit its hard byte budget less reserve.
      ...(this.durable.offer !== undefined && {open: {required: [{tag: net.crashDurable ? 'CrashDurable' : 'SessionMemory'}],
        hard: {bytes: roomFor(this.durable.offer) + RESERVE.bytes, work: 1048576n}, reserve: RESERVE}}),
    });
    // A handle restores its snapshot through an asynchronous digest that no storage call spans, so
    // `quiet` counts the whole read; otherwise a slow digest lets `settle` return before the restore.
    const snapshots = this.client['snapshots'], read = snapshots.read.bind(snapshots);
    snapshots.read = (sub, kept) => inFlight.track(read(sub, kept));
    // This device lets its own account reopen a kept image offline.
    if (net.release) await this.client.kept.setOffline(b.caller(this.caller), 'allow');
    this.net.adopt(this);
    this.stops.push(this.client.observe(unit => this.published(unit)));
    this.stops.push(this.client.observeIntents(() => this.changed()));
    this.stops.push(this.client.observeState(() => this.changed()));
    await this.settle();
  }

  // The same storage, noting each snapshot key the client writes so `footprint` can read the cache back.
  private noting(storage: Storage): Storage {
    const images = this.durable.images;
    return new Proxy(storage, {get: (t, key) => {
      const value = Reflect.get(t, key, t);
      if (key === 'putImage') return (image: string, snapshot: Uint8Array, bytesMax: number) => {
        images.add(image);
        return t.putImage(image, snapshot, bytesMax);
      };
      return typeof value === 'function' ? value.bind(t) : value;
    }});
  }

  private socket(protocols: string[]): Socket {
    if (!this.online || this.stopped) {
      // No network: a socket that never opens.
      const dead: Socket = {binaryType: '', onopen: null, onmessage: null, onclose: null, onerror: null,
        send() {}, close() {}};
      queueMicrotask(() => dead.onclose?.({code: 1006}));
      return dead;
    }
    // The installation's first connection is its install; every later one is a reconnect.
    if (this.durable.connected) this.logs.connects.push({phase: this.durable.phase});
    this.durable.connected = true;
    this.conn = this.net.connect(this, this.caller, protocols);
    return this.conn.socket;
  }

  log(dir: 'in' | 'out', phase: string | undefined) { this.logs.frames.push({dir, phase: phase ?? this.durable.phase}); }
  sent(label: string, handle: bigint, position: bigint) {
    this.trace?.calls.push({label, handle, position});
    this.logs.sends.push({intent: label, phase: this.durable.phase});
  }

  /** The label of the intent a call start carries: a numbered start by its queue position, a send-once by its arguments. */
  labelAt(position: bigint, once?: Uint8Array): string {
    for (const p of this.client.pending('arguments')) {
      const found = once ? p.phase.tag !== 'Sent' && p.phase.tag !== 'Persisted' && equalBytes(p.arguments, once)
        : (p.phase.tag === 'Sent' || p.phase.tag === 'Persisted') && p.phase.value === position;
      if (found) return this.durable.labels.get(intentKey(p.intent)) ?? `${this.durable.prefix}?`;
    }
    return `${this.durable.prefix}?`;
  }

  private stored(p: {entry: Want; arguments: Uint8Array}) {
    const decoded = this.client.decodeIntent(p);
    if (!decoded) throw new Error('UnknownBoardIntent');
    const entry = decoded.key.slice(decoded.key.indexOf('/') + 1);
    return {entry, args: this.binding.board(entry, decoded.args)};
  }

  private published(unit: Publication) {
    if (unit.tag === 'Batch') this.trace?.published(unit);
    if (unit.tag === 'Batch' && unit.content.length) this.last = {publisher: this.pendingPublisher, decoder: now()};
    if (unit.tag !== 'Room' && unit.tag !== 'Latest') for (const fate of unit.fates) this.fated(fate);
    this.changed();
  }

  // The outbox log keeps every intent the client ended `LocallyUnknown`.
  private fated(fate: Fate) {
    if (fate.outcome.tag !== 'LocallyUnknown') return;
    const known = this.durable.intents.get(fate.intent);
    this.durable.uncertain.set(fate.intent, {intent: this.label(fate.intent), entry: known?.entry ?? '?', args: known?.args,
      state: 'uncertain'});
  }

  private label(id: bigint) { return this.durable.labels.get(id) ?? `${this.durable.prefix}?`; }

  // Advances the settle mark; the feeds observe the client themselves.
  private changed() { this.epoch++; }

  phase(label: string) { this.durable.phase = label; }

  outbox(): readonly OutboxEntry[] {
    const out: OutboxEntry[] = [];
    for (const p of this.client.pending('arguments')) {
      if (p.phase.tag === 'Retained' && p.phase.value.tag !== 'LocallyUnknown') continue;
      const id = intentKey(p.intent);
      out.push({intent: this.label(id), ...this.stored(p),
        state: p.phase.tag === 'Sent' || p.phase.tag === 'Preparing' ? 'sent' : p.phase.tag === 'Retained' ? 'uncertain' : 'stored'});
    }
    for (const [id, e] of this.durable.uncertain) if (!out.some(o => o.intent === this.label(id))) out.push(e);
    return out;
  }

  failures(): readonly Failure[] {
    const out: Failure[] = [];
    for (const p of this.client.pending('arguments')) {
      if (p.phase.tag !== 'Retained' || p.phase.value.tag !== 'Runner') continue;
      const [outcome] = p.phase.value.values;
      const id = intentKey(p.intent), {entry, args} = this.stored(p);
      const reason = outcome.tag === 'Returned' ? this.binding.refusal(entry, outcome.value) ?? 'Ok'
        : outcome.tag === 'Refused' ? outcome.value.tag : outcome.tag;
      out.push({intent: this.label(id), args, reason});
    }
    return out;
  }

  connect() {
    if (this.stopped || this.online) return;
    this.online = true;
    this.client.reconnect();
  }

  disconnect() {
    if (!this.online) return;
    this.online = false;
    this.conn?.hangUp();
    this.conn = undefined;
  }

  hold(on: boolean) { this.held = on; if (!on && this.conn) this.deliver(this.conn.drain()); }
  release(what: Release) { if (this.conn) this.deliver(this.conn.release(what)); }
  /** Cut the held units into Pieces of at most `frame` bytes and deliver none of them yet; answers how many. */
  pieces(frame: number): number { return this.conn!.pieces!(frame); }
  send(count: number) { this.conn!.send!(count); }
  dropReplies(on: boolean) { this.lossy = on; }
  private deliver(publisher: number | undefined) { if (publisher !== undefined) this.pendingPublisher = publisher; }

  flush(conn: Wire) { if (conn === this.conn && !this.held) this.deliver(conn.drain()); }
  flushAll(sender: Wire) { if (this.conn && this.conn !== sender) this.flush(this.conn); }

  stamps() { return this.last; }

  coverage(handle: object) {
    const publication = this.feeds.feed(handle as SubscriptionControl)?.current();
    return publication?.tag === 'Ready' ? publication.coverage : undefined;
  }

  async resources(): Promise<Resources> {
    let subscriptions = 0;
    const interests = new Set<number>();
    for (const handle of this.feeds.handles()) {
      const state = subscriptionReader(handle)?.state as Sub | undefined;
      if (state?.active) { subscriptions++; if (state.wireId !== undefined) interests.add(state.wireId); }
    }
    const leases = (await this.client.kept.list(this.binding.caller(this.caller))).length;
    return {subscriptions, interests: interests.size, observers: this.feeds.observers, leases,
      stagedBytes: this.conn?.stagedBytes ?? 0, outbox: this.outbox().length};
  }

  /** What the client holds for its active subscriptions: views, decoded image rows and the bytes they arrived as. */
  retained(): {readonly views: number; readonly rows: number; readonly bytes: number} {
    let views = 0, rows = 0, bytes = 0;
    for (const handle of this.feeds.handles()) {
      const state = subscriptionReader(handle)?.state as Sub | undefined;
      if (!state?.active) continue;
      views++;
      for (const slot of state.image?.slots.values() ?? []) for (const v of slot.entries.values()) { rows++; bytes += v.raw.length; }
    }
    return {views, rows, bytes};
  }

  /** What the client keeps beyond its subscriptions: stored image snapshots, and a Piece record still being assembled. */
  async footprint(): Promise<{readonly snapshots: number; readonly snapshotBytes: number; readonly assemblyBytes: number}> {
    let snapshots = 0, snapshotBytes = 0;
    for (const key of this.durable.images) {
      const stored = await this.store.image(key);
      if (stored) { snapshots++; snapshotBytes += stored.length; }
    }
    const inbox = (this.client as unknown as {inbox: {assembling?: {record: Uint8Array}}}).inbox;
    return {snapshots, snapshotBytes, assemblyBytes: inbox.assembling?.record.byteLength ?? 0};
  }

  // --- Receive limits ---

  private instance(wire: number): Sub | undefined {
    for (const handle of this.feeds.handles()) {
      const state = subscriptionReader(handle)?.state as Sub | undefined;
      if (state?.active && state.wireId === wire) return state;
    }
  }
  private state(handle: object) { return subscriptionReader(handle as SubscriptionControl)?.state as Sub | undefined; }
  private servedOf(handle: object) { const s = this.state(handle); return s && this.instances.get(s); }

  /** The Place received a Subscribe for `wire`: a first one, a resubscription on a new connection, or, for an
   * instance the Place ended, a retry. */
  subscribed(wire: number, offered: number) {
    const sub = this.instance(wire);
    if (!sub) return;
    const served = this.instances.get(sub);
    if (!served) this.instances.set(sub, {offered, retries: 0, pieces: 0});
    else if (served.ended) served.retries++;
    else Object.assign(served, {offered, pieces: 0, record: undefined});
  }
  served(wire: number, what: {readonly record?: number; readonly ended?: string; readonly pieces?: number}) {
    const sub = this.instance(wire), served = sub && this.instances.get(sub);
    if (!served) return;
    if (what.record !== undefined) served.record = what.record;
    if (what.ended !== undefined) served.ended = what.ended;
    served.pieces += what.pieces ?? 0;
  }
  closed() { if (this.online) this.closes++; }
  reset() { this.resets++; }

  offer(bytes: number) { this.durable.offer = bytes; }
  ended(handle: object) { return this.servedOf(handle)?.ended; }
  recordBytes(handle: object) { return this.servedOf(handle)?.record; }
  repair() { this.conn!.repair!(); this.flush(this.conn!); }
  counters(handle: object): WireCounters {
    const served = this.servedOf(handle);
    if (!served) throw new Error('UnknownHandle');
    return {max_record_bytes_offered: served.offered, ended_reason: served.ended ?? null,
      record_bytes: served.record ?? null, piece_frames: served.pieces,
      piece_frames_for_refused_sub: served.ended ? served.pieces : 0, reset_count: this.resets, close_count: this.closes,
      retry_count: served.retries};
  }

  deferImage() {
    if (!(this.conn instanceof Conn)) throw new Error('Only Loopback can inject a due subscription');
    this.conn.deferImage();
  }

  async restart(trace?: BatchTrace): Promise<RealInstallation> {
    await this.stop();
    const next = new RealInstallation(this.net, this.durable, this.caller, false);
    next.trace = trace;
    await next.open(true);
    return next;
  }

  async stop() {
    if (this.stopped) return;
    this.stopped = true;
    this.online = false;
    for (const stop of this.stops.splice(0)) stop();
    this.feeds.close();
    this.conn?.hangUp();
    this.conn = undefined;
    await this.client.close();
    this.net.drop(this);
  }

  async switchAccount(caller: string) {
    // The application binds the account itself; a connection reopens as `caller` and its Welcome confirms it.
    this.caller = caller;
    await this.client.switchCaller(this.binding.caller(caller));
    await this.settle();
  }

  async settle() {
    // Every hop is a microtask or a storage promise; the loop ends once a few turns change nothing.
    const marked = () => this.epoch + this.logs.frames.length * 7919 + this.logs.outbox_appends.length * 104729;
    let quiet = 0, seen = -1;
    for (let turn = 0; turn < 2000 && quiet < 4; turn++) {
      await new Promise<void>(resolve => setImmediate(resolve));
      const mark = marked();
      quiet = mark === seen ? quiet + 1 : 0;
      seen = mark;
      if (quiet === 4 && this.net.quiet) {
        await this.net.quiet();
        if (marked() !== seen) quiet = 0;
      }
    }
    // Image keys use an asynchronous digest. Finish the published snapshot writes
    // before the board can retire a page or count the images it kept.
    await this.client['snapshots']['chain'];
  }

  private call(name: CommandName, args: unknown) {
    const b = this.binding, want = b.wants[b.names.indexOf(name)]!;
    const phase = this.durable.phase, n = ++this.durable.next, label = `${this.durable.prefix}${n}`;
    const pending = this.client.call(want, b.args(name, args), bytes => b.result(name, bytes));
    this.durable.labels.set(pending.intent, label);
    this.durable.intents.set(pending.intent, {entry: name, args});
    void pending.stored?.then(() => this.logs.outbox_appends.push({intent: label, phase}), () => {});
    void pending.catch(() => {});
    return pending;
  }

  private subscribe(name: QueryName, args: unknown) {
    const kind = QUERY_KIND[name], b = this.binding;
    const handle: SubscriptionControl = this.client.subscribe(b.entries[name].want, b.args(name, args), b.subscription(kind),
      {query: b.queries[kind], args, codec: b.codec, unavailable: value => b.denied(value) ? 'Revoked' : undefined});
    return handle;
  }
}
