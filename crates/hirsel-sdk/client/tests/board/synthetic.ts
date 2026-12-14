// An in-process `BoardTransport`: a Place model that runs the same pure rules as `board.hirsel`, and one
// client-kernel model per installation that hands the local adapter a `LocalFeed`. It stands in for the
// `hirsel.16` kernel until that feed joins, so it implements the standing-intent rule itself: a sent intent
// at position p predicts until the image proves a prefix at or past p, a decided success whose image is
// behind is `decided`, and a send whose reply was lost is `withheld`. `retireOnFate` swaps in the
// pre-`hirsel.16` presence rule (retire a prediction on its Fate, ignoring the image), as a mutant.
// It also models the `hirsel.17` receive limit (`ReceiveLimit`), so its laws stand before the real cut joins.
import {attachLocalFeed, type Coverage, type LocalFeed, type LocalIntent, type LocalPublication, type Pin} from '../../client/local.js';
import type {BoardApi, Browse, Bump, CardRef, Membership, Move, Notice, Placed, Posted, Project, Rename, Window} from './board.ts';
import {COMMANDS, ENTRIES, Place, QUERIES, codec, print, type Answer, type CommandName, type Outcome, type Query} from './place.ts';
import {OWNER, ROOM, seeding, type ClientLogs, type Failure, type LimitedInstallation, type LimitedTransport,
  type OutboxState, type Release, type Resources, type Seed, type Stamps, type WireCounters} from './transport.ts';

const now = () => Number(process.hrtime.bigint() / 1000n);
interface Entry { readonly n: number; readonly label: string; readonly name: CommandName; readonly args: unknown;
  readonly caller: string; state: OutboxState; position?: bigint }
interface Saved { readonly id: number; readonly caller: string; readonly answer: Answer; readonly through: bigint | null }
interface Durable {
  readonly id: string;
  readonly prefix: string;
  readonly logs: ClientLogs;
  readonly outbox: Entry[];
  readonly failures: Failure[];
  readonly pins: Map<string, Saved>;
  /** Intents whose Fate arrived as a success before any image proved them. */
  readonly decided: Map<number, Entry>;
  next: number;
  pinIds: number;
  phase: string;
}
interface Delivered { readonly answer: Answer; readonly through: bigint | null; readonly seq: number }
/** `imaged`: this connection holds a Complete for it, so a change goes out as a Delta. `end`: the Place ended it. */
interface Interest { readonly key: string; readonly query: Query; count: number; delivered?: Delivered; enqueued?: string;
  imaged?: boolean; repairing?: boolean; end?: string; retries?: number; pieces?: number; offered?: number }
type Unit = {readonly kind: 'content'; readonly publisher: number; readonly interest: Interest; readonly answer: Answer;
  readonly through: bigint | null; readonly complete?: number; readonly end?: string}
  | {readonly kind: 'fate'; readonly publisher: number; readonly entry: Entry; readonly outcome: Outcome};
interface Sub { readonly interest: Interest; readonly listeners: Set<() => void>; ended: boolean; reason?: string;
  record?: number; cache?: {readonly epoch: number; readonly publication: LocalPublication} }
interface Transfer { readonly units: Unit[]; readonly bytes: number; left: number }

/** Envelope, group header and Round framing around a Complete's image bytes. */
export const ENVELOPE = 48;
/** The Place's own record ceiling, half the default session budget capped at u32. */
export const CEILING = 0xffff_ffff;
const imageBytes = (answer: Answer) => ENVELOPE + Buffer.byteLength(answer.print);
const unitBytes = (u: Unit) => u.kind === 'fate' ? print(u.outcome).length : u.end ? ENVELOPE : imageBytes(u.answer);

const UNBOUNDED: Coverage = {tag: 'Covered', spans: [{lo: {tag: 'Unbounded'}, hi: {tag: 'Unbounded'}}]};
const everything = (coverage: Readonly<Record<string, Coverage>>) =>
  Object.fromEntries(Object.keys(coverage).map(slot => [slot, UNBOUNDED]));

class Client implements LimitedInstallation {
  readonly api: BoardApi;
  caller: string;
  private online: boolean;
  private held = false;
  private lossy = false;
  private dead = false;
  private hidden = false;
  private epoch = 0;
  private seq = 0;
  private handles = 0;
  private last: Stamps = {publisher: 0, decoder: 0};
  private readonly subs = new Set<Sub>();
  private readonly byHandle = new WeakMap<object, Sub>();
  private readonly interests = new Map<string, Interest>();
  private queue: Unit[] = [];
  private transfers: Transfer[] = [];
  private offered: number;
  private ceiling: number;
  private resets = 0;
  private closes = 0;

  readonly net: Synthetic;
  readonly name: string;
  readonly durable: Durable;

  constructor(net: Synthetic, name: string, caller: string, durable: Durable, online: boolean, offer = CEILING) {
    this.net = net;
    this.offered = offer;
    this.ceiling = Math.min(offer, net.ceiling);
    this.name = name;
    this.durable = durable;
    this.caller = caller;
    this.online = online;
    const command = <A>(name: CommandName) =>
      Object.assign((args: A) => this.call(name, args), {entry: ENTRIES[name]});
    const subscribe = <A>(kind: Query['kind']) => (args: A) => this.subscribe({kind, args} as Query);
    this.api = Object.freeze({
      boardWindow: subscribe<Window>('window'), boardAll: subscribe<Project>('all'), boardTally: subscribe<bigint>('tally'),
      boardPage: subscribe<Browse>('page'),
      moveCard: command<Move>('move_card'), renameCard: command<Rename>('rename_card'), increment: command<Bump>('increment'),
      sendOnce: command<Notice>('send_once'), setMember: command<Membership>('set_member'),
      claim: command<Project>('claim'), addCard: command<Placed>('add_card'), addComment: command<Posted>('add_comment'),
      removeCard: command<CardRef>('remove_card'),
    }) as unknown as BoardApi;
  }

  get logs() { return this.durable.logs; }
  private get queueId() { return `${this.durable.id}:${this.caller}`; }
  phase(label: string) { this.durable.phase = label; }
  outbox() { return this.durable.outbox.filter(e => e.caller === this.caller)
    .map(({label, name, args, state}) => ({intent: label, entry: name, args, state})); }
  failures() { return [...this.durable.failures]; }
  stamps() { return this.last; }
  coverage(handle: object) {
    const sub = this.byHandle.get(handle);
    const publication = sub && this.current(sub);
    return publication?.tag === 'Ready' ? publication.coverage : undefined;
  }
  hold(on: boolean) { this.held = on; if (!on) this.release('all'); }
  dropReplies(on: boolean) { this.lossy = on; }

  offer(bytes: number) { this.offered = bytes; }
  ended(handle: object) { return this.byHandle.get(handle)?.reason; }
  recordBytes(handle: object) { return this.byHandle.get(handle)?.record; }
  counters(handle: object): WireCounters {
    const sub = this.byHandle.get(handle);
    if (!sub) throw new Error('UnknownHandle');
    const {interest} = sub;
    return {max_record_bytes_offered: interest.offered ?? this.offered, ended_reason: sub.reason ?? null,
      piece_frames_for_refused_sub: interest.end ? interest.pieces ?? 0 : 0, reset_count: this.resets,
      close_count: this.closes, retry_count: interest.retries ?? 0};
  }

  repair() {
    this.resets++;
    for (const interest of this.interests.values()) {
      interest.imaged = false;
      interest.enqueued = undefined;
      if (interest.delivered) interest.repairing = true;
    }
    this.changed();
    this.round();
    this.flush();
  }

  pieces(frame: number) {
    const units = this.queue.splice(0);
    const bytes = units.reduce((n, u) => n + unitBytes(u), 0);
    const count = Math.ceil(bytes / frame);
    for (const u of units) if (u.kind === 'content' && u.complete) u.interest.pieces = (u.interest.pieces ?? 0) + count;
    this.transfers.push({units, bytes, left: count});
    return count;
  }

  send(count: number) {
    const done: Unit[] = [];
    while (count > 0 && this.transfers.length) {
      const t = this.transfers[0]!;
      const n = Math.min(count, t.left);
      t.left -= n;
      count -= n;
      if (t.left === 0) done.push(...this.transfers.shift()!.units);
    }
    if (done.length === 0) return;
    for (const unit of done) this.apply(unit);
    this.changed();
  }

  connect() {
    if (this.dead || this.online) return;
    this.online = true;
    this.ceiling = Math.min(this.offered, this.net.ceiling);
    this.logs.connects.push({phase: this.durable.phase});
    for (const interest of this.interests.values()) this.complete(interest);
    for (const e of this.durable.outbox) if (e.caller === this.caller && e.state === 'stored') this.transmit(e);
    this.flush();
  }

  disconnect() {
    if (!this.online) return;
    this.online = false;
    this.closes++;
    this.queue = [];
    this.transfers = [];
    for (const interest of this.interests.values()) {
      interest.delivered = undefined; interest.enqueued = undefined; interest.imaged = false; interest.repairing = false;
      interest.pieces = 0;
    }
    this.changed();
  }

  settle() { return Promise.resolve(); }

  async restart(): Promise<LimitedInstallation> {
    this.dead = true;
    for (const sub of this.subs) { sub.ended = true; sub.listeners.clear(); }
    this.net.forget(this);
    return this.net.adopt(new Client(this.net, this.name, this.caller, this.durable, false, this.offered));
  }

  async switchAccount(caller: string) {
    for (const sub of this.subs) { sub.ended = true; sub.listeners.clear(); }
    this.subs.clear();
    this.interests.clear();
    this.queue = [];
    this.caller = caller;
    this.hidden = false;
  }

  async resources(): Promise<Resources> {
    let observers = 0;
    for (const sub of this.subs) observers += sub.listeners.size;
    return {subscriptions: this.subs.size, interests: this.interests.size, observers, leases: this.durable.pins.size,
      stagedBytes: [...this.queue, ...this.transfers.flatMap(t => t.units)].reduce((n, u) => n + unitBytes(u), 0),
      outbox: this.outbox().length};
  }

  release(what: Release) {
    const units = what === 'all' ? this.queue.splice(0) : (() => {
      const i = this.queue.findIndex(u => u.kind === what);
      return i < 0 ? [] : this.queue.splice(i, 1);
    })();
    if (units.length === 0) return;
    for (const unit of units) this.apply(unit);
    this.last = {publisher: Math.max(...units.map(u => u.publisher)), decoder: now()};
    this.changed();
  }

  /** The Place finished a round: stage what changed for this installation's live interests. */
  round() {
    if (!this.online || this.dead) return;
    for (const interest of this.interests.values()) this.complete(interest);
  }

  flush() { if (!this.held) this.release('all'); }

  private complete(interest: Interest) {
    if (interest.end) return;
    interest.offered = this.offered;
    const answer = this.net.place.answer(this.caller, interest.query);
    const through = this.net.place.decided.get(this.queueId) ?? null;
    const mark = `${answer.print}@${through}`;
    if (mark === interest.enqueued) return;
    interest.enqueued = mark;
    this.logs.frames.push({dir: 'in', phase: this.durable.phase});
    if (interest.imaged) { this.queue.push({kind: 'content', publisher: now(), interest, answer, through}); return; }
    // A Complete must fit the session ceiling alone; a Round or sibling image may go out in its own Batch.
    const bytes = imageBytes(answer);
    const beside = !this.net.packed ? 0 : (through === null ? 0 : `${through}`.length)
      + this.queue.reduce((n, u) => n + (u.kind === 'content' && u.complete ? u.complete : 0), 0);
    const fits = this.net.offByOne ? bytes + beside < this.ceiling : bytes + beside <= this.ceiling;
    if (!fits) {
      interest.end = ROOM;
      this.queue.push({kind: 'content', publisher: now(), interest, answer, through, end: ROOM});
      return;
    }
    interest.imaged = true;
    this.queue.push({kind: 'content', publisher: now(), interest, answer, through, complete: bytes});
  }

  private apply(unit: Unit) {
    if (unit.kind === 'content') {
      if (this.interests.get(unit.interest.key) !== unit.interest) return;
      if (unit.end) { this.refused(unit.interest, unit.end); return; }
      unit.interest.delivered = {answer: unit.answer, through: unit.through, seq: ++this.seq};
      unit.interest.repairing = false;
      if (unit.complete !== undefined) for (const sub of this.subs) if (sub.interest === unit.interest) sub.record = unit.complete;
      const pin = this.durable.pins.get(unit.interest.key);
      if (unit.answer.denied && pin?.caller === this.caller) this.durable.pins.delete(unit.interest.key);
      return;
    }
    const {entry: e, outcome} = unit;
    const i = this.durable.outbox.indexOf(e);
    if (i >= 0) this.durable.outbox.splice(i, 1);
    if (outcome.ok) this.durable.decided.set(e.n, e);
    else this.durable.failures.push({intent: e.label, args: e.args, reason: outcome.reason});
  }

  /** The Place ended one instance: only its handles end, and the kernel never asks for it again by itself. */
  private refused(interest: Interest, reason: string) {
    if (this.net.staleOnRoom) { interest.repairing = false; return; }
    if (this.net.retryRoom && (interest.retries ?? 0) < 3) {
      interest.retries = (interest.retries ?? 0) + 1;
      interest.end = undefined;
      interest.enqueued = undefined;
      this.logs.frames.push({dir: 'out', phase: 'subscribe'});
      this.complete(interest);
      return;
    }
    this.interests.delete(interest.key);
    for (const sub of this.subs) if (sub.interest === interest) { sub.ended = true; sub.reason = reason; }
    if (this.net.closeOnRoom) this.disconnect();
  }

  private changed() {
    this.epoch++;
    for (const sub of [...this.subs]) for (const listener of [...sub.listeners]) listener();
  }

  private call(name: CommandName, args: unknown) {
    const n = ++this.durable.next;
    const e: Entry = {n, label: `${this.durable.prefix}${n}`, name, args, caller: this.caller, state: 'stored'};
    this.durable.outbox.push(e);
    this.logs.outbox_appends.push({intent: e.label, phase: this.durable.phase});
    this.changed();
    if (this.online) { this.transmit(e); this.flush(); }
    return Object.assign(Promise.resolve(undefined), {intent: BigInt(n), stored: Promise.resolve()});
  }

  private transmit(e: Entry) {
    e.state = 'sent';
    this.logs.sends.push({intent: e.label, phase: this.durable.phase});
    this.logs.frames.push({dir: 'out', phase: this.durable.phase});
    const {position, outcome} = this.net.place.execute(this.caller, this.queueId, e.name, e.args, e.label);
    e.position = position;
    this.net.round(this);
    if (this.lossy) e.state = 'uncertain';
    else this.queue.push({kind: 'fate', publisher: now(), entry: e, outcome});
  }

  private standing(through: bigint | null): LocalIntent[] {
    const out: LocalIntent[] = [];
    const behind = (p: bigint | undefined) => p === undefined || through === null || through < p;
    for (const e of this.durable.outbox) {
      if (e.caller !== this.caller) continue;
      const standing = e.state === 'uncertain' ? 'withheld' : 'open';
      if (e.state === 'sent' && !this.net.retireOnFate && !behind(e.position)) continue;
      out.push({id: BigInt(e.n), order: BigInt(e.n), want: ENTRIES[e.name].want, args: e.args, standing});
    }
    if (!this.net.retireOnFate) {
      for (const e of this.durable.decided.values()) {
        if (e.caller !== this.caller) continue;
        if (!behind(e.position)) { this.durable.decided.delete(e.n); continue; }
        out.push({id: BigInt(e.n), order: BigInt(e.n), want: ENTRIES[e.name].want, args: e.args, standing: 'decided'});
      }
    }
    return out.sort((a, b) => a.order < b.order ? -1 : 1);
  }

  private current(sub: Sub): LocalPublication {
    if (sub.ended || this.dead) return {tag: 'Ended'};
    if (sub.cache?.epoch === this.epoch) return sub.cache.publication;
    const publication = this.publish(sub);
    sub.cache = {epoch: this.epoch, publication};
    return publication;
  }

  private publish(sub: Sub): LocalPublication {
    const {interest} = sub;
    const ready = (answer: Answer, through: bigint | null, id: string, freshness: 'live' | 'saved'): LocalPublication =>
      ({tag: 'Ready', basis: {id, freshness}, repairing: freshness === 'live' && interest.repairing === true, image: answer.image,
        coverage: this.net.rowsOnly ? everything(answer.coverage) : answer.coverage,
        intents: this.standing(through)});
    if (this.online && interest.delivered) {
      const {answer, through, seq} = interest.delivered;
      return answer.denied ? {tag: 'Unavailable', reason: 'Revoked'} : ready(answer, through, `${this.name}/${interest.key}#${seq}`, 'live');
    }
    const pin = this.durable.pins.get(interest.key);
    if (pin && pin.caller === this.caller) return ready(pin.answer, pin.through, `${this.name}/pin${pin.id}`, 'saved');
    return this.online ? {tag: 'Pending'} : {tag: 'Unavailable', reason: 'Offline'};
  }

  private subscribe(query: Query) {
    const key = `${query.kind}:${print(query.args)}`;
    let interest = this.interests.get(key);
    if (!interest) {
      this.interests.set(key, interest = {key, query, count: 0});
      if (this.online) { this.logs.frames.push({dir: 'out', phase: 'subscribe'}); this.complete(interest); }
    }
    interest.count++;
    const sub: Sub = {interest, listeners: new Set(), ended: false};
    this.subs.add(sub);
    const held = interest;
    let released = false;
    const feed: LocalFeed = {
      query: QUERIES[query.kind], args: query.args, codec,
      current: () => this.current(sub),
      observe: listener => {
        const once = () => listener();
        sub.listeners.add(once);
        return () => { sub.listeners.delete(once); };
      },
      release: () => {
        if (released) return;
        released = true;
        if (--held.count > 0 || this.interests.get(key) !== held) return;
        this.interests.delete(key);
        this.queue = this.queue.filter(u => u.kind !== 'content' || u.interest !== held);
      },
      pin: () => Promise.resolve(this.pin(held)),
    };
    const handle = {id: ++this.handles, unsubscribe: () => { sub.ended = true; this.subs.delete(sub); }};
    attachLocalFeed(handle, feed);
    this.byHandle.set(handle, sub);
    if (this.online) this.flush();
    return handle;
  }

  private pin(interest: Interest): Pin {
    const delivered = interest.delivered;
    if (!this.online || !delivered || delivered.answer.denied) return {tag: 'Incomplete', missing: []};
    const id = ++this.durable.pinIds;
    this.durable.pins.set(interest.key, {id, caller: this.caller, answer: delivered.answer, through: delivered.through});
    const pins = this.durable.pins;
    return {tag: 'Ready', basis: {id: `${this.name}/pin${id}`, freshness: 'saved'}, bytes: BigInt(delivered.answer.print.length),
      unpin: async () => { if (pins.get(interest.key)?.id === id) pins.delete(interest.key); }};
  }
}

/** Deliberately wrong kernels, each of which some law in the suite must catch. */
export interface Mutants {
  /** Retire a prediction on its Fate, before the image proves it (the pre-`hirsel.16` presence rule). */
  readonly retireOnFate?: boolean;
  /** Claim every public slot is wholly covered, so an absent row and an unasked one read alike (rows-only answers). */
  readonly rowsOnly?: boolean;
  /** Admit a Complete only strictly below the ceiling. */
  readonly offByOne?: boolean;
  /** Count a Round and sibling Completes staged beside an image against its ceiling. */
  readonly packed?: boolean;
  /** Close the connection on a Room refusal. */
  readonly closeOnRoom?: boolean;
  /** Subscribe again by itself after a Room refusal. */
  readonly retryRoom?: boolean;
  /** Ignore a Room refusal and keep the older image as current. */
  readonly staleOnRoom?: boolean;
}

export class Synthetic implements LimitedTransport {
  readonly source = 'synthetic';
  readonly place: Place;
  readonly retireOnFate: boolean;
  readonly rowsOnly: boolean;
  readonly offByOne: boolean;
  readonly packed: boolean;
  readonly closeOnRoom: boolean;
  readonly retryRoom: boolean;
  readonly staleOnRoom: boolean;
  readonly ceiling: number;
  private readonly clients = new Set<Client>();
  constructor(seed: Seed, mutants: Mutants = {}, ceiling = CEILING) {
    this.place = new Place();
    seeding(seed).forEach(([command, args], i) => {
      const {outcome} = this.place.execute(OWNER, 'seed', COMMANDS[command], args, `seed${i}`);
      if (!outcome.ok) throw new Error(`SeedRefused ${command} ${outcome.reason}`);
    });
    this.place.effects.length = 0;
    this.retireOnFate = mutants.retireOnFate === true;
    this.rowsOnly = mutants.rowsOnly === true;
    this.offByOne = mutants.offByOne === true;
    this.packed = mutants.packed === true;
    this.closeOnRoom = mutants.closeOnRoom === true;
    this.retryRoom = mutants.retryRoom === true;
    this.staleOnRoom = mutants.staleOnRoom === true;
    this.ceiling = ceiling;
  }

  async install(name: string, caller: string, offer = CEILING): Promise<LimitedInstallation> {
    const logs: ClientLogs = {frames: [], connects: [], outbox_appends: [], sends: []};
    const durable: Durable = {id: name, prefix: name.toLowerCase(), logs, outbox: [], failures: [], pins: new Map(),
      decided: new Map(), next: 0, pinIds: 0, phase: 'start'};
    return this.adopt(new Client(this, name, caller, durable, true, offer));
  }

  adopt(client: Client) { this.clients.add(client); return client; }
  forget(client: Client) { this.clients.delete(client); }

  /** A Place round finished: every connected installation stages what changed for it. */
  round(sender?: Client) {
    for (const c of this.clients) c.round();
    for (const c of this.clients) if (c !== sender) c.flush();
  }

  async effects() { return [...this.place.effects]; }
  async close() {}
}
