// A `BoardTransport` whose installations connect to a served `board.hirsel` Place over `hirsel.17`. Each
// installation is the same real `Client` glue as `Loopback` (`real-client.ts`), on its own crash-durable
// `NodeStorage` directory, with the generated bindings' codecs and a credential the dev issuer signs.
// `sdk_board.py` serves the Place and names it in `BOARD_PLACE`; every transport restores the Place's empty
// checkpoint, then seeds it as `owner`.
//
// The only glue between the client and the Place is `Relay`, which forwards frames unchanged unless a law
// holds or drops delivery. A held Batch splits into its content part (groups and round) and its fate part
// (replies), each stamped with the Batch's version or the last delivered one, whichever is later.
//
// The effect ledger is the Place's own `effects` table, which only the owner may read. Each row names a
// Caller and an entry; the k-th row for a pair is that Caller's k-th call of the entry the Place did not
// refuse, counted in the order the relays saw the calls go out.
import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {promisify} from 'node:util';
import {Client, type Options} from '../../client/live.js';
import {MemoryStorage} from '../../client/memory.js';
import {NodeStorage} from '../../client/node.js';
import {Frame, Group, QueueReply, type Caller, type Outcome, type Round} from '../../client/protocol/frame.js';
import {subscriptionReader, type Sub} from '../../client/image.js';
import type {Socket} from '../../client/browser.js';
import type {LocalCodec} from '../../client/local.js';
import type {Artifact} from '../../client/kept.js';
import {COMMANDS, QUERIES, codec as boardCodec, type CommandName, type Query} from './place.ts';
import {QUERY_KIND, type Binding, type BoardCodec, type QueryName} from './binding.ts';
import {RealInstallation, artifact, type Net, type Wire} from './real-client.ts';
import {OWNER, ROOM, seeding, type BoardTransport, type PlaceEffect, type Release, type Seed} from './transport.ts';

const run = promisify(execFile);
const utf8 = new TextEncoder(), text = new TextDecoder();
const now = () => Number(process.hrtime.bigint() / 1000n);
const sleep = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));
const ISSUER = 2;
const QUIET_MS = 150, QUIET_LIMIT_MS = 20000;

/** Where `sdk_board.py` serves the Place: the kit's `hirsel`, the package, its WebSocket and the generated bindings. */
export interface Served { readonly hirsel: string; readonly board: string; readonly url: string; readonly sdk: string; readonly state: string }
export function served(): Served | undefined {
  const raw = process.env.BOARD_PLACE;
  const mode = process.env.BOARD_MODE ?? (raw === undefined ? 'loopback' : 'served');
  if (mode === 'loopback') {
    if (raw !== undefined || process.env.BOARD_PRESSURE) throw new Error('Loopback cannot serve BOARD_PLACE or BOARD_PRESSURE');
    return undefined;
  }
  if (mode !== 'served') throw new Error(`Unknown BOARD_MODE: ${mode}`);
  if (!raw) throw new Error('Served board requires BOARD_PLACE');
  const place = JSON.parse(raw);
  for (const key of ['hirsel', 'board', 'url', 'sdk', 'state'])
    if (typeof place?.[key] !== 'string' || !place[key]) throw new Error(`Missing BOARD_PLACE.${key}`);
  if (new URL(place.url).protocol !== 'ws:') throw new Error('Expected a board WebSocket URL');
  return place;
}

// --- The generated bindings ------------------------------------------------------------------------------

interface Codec { encode(value: unknown): Uint8Array; decode(bytes: Uint8Array): unknown }
interface Stub { readonly key: string; readonly name: string; readonly kind: 'query' | 'transact'; readonly want: Options['wants'][number];
  readonly args: Codec; readonly result: Codec }
interface Generated {
  readonly identity: NonNullable<Options['identity']>;
  readonly want: Options['wants'];
  readonly kind: Options['kinds'];
  readonly stub: readonly Stub[];
  queryCodec(value: Codec, names: readonly string[], keys: readonly Codec[], rows: readonly Codec[]): BoardCodec & {key(name: string, key: unknown): Uint8Array};
}
type Codecs = Record<string, Codec>;

const callerOf = (name: string): Caller => ({issuer: ISSUER, subject: utf8.encode(name)});
const nameOf = (caller: Caller) => text.decode(caller.subject);
type Decided = {tag: 'Ok'; value: unknown} | {tag: 'Error'; value: {tag: string}};

// The board's query slots, by generated entry index, with their key and row codecs.
const SLOTS: Record<Query['kind'] | 'effects', {index: number; names: readonly string[]}> = {
  window: {index: 0, names: ['cards', 'comments']}, all: {index: 1, names: ['cards', 'comments']},
  tally: {index: 2, names: ['tallies']}, effects: {index: 11, names: ['effects']}, page: {index: 12, names: ['cards']},
};

function generatedBinding(g: Generated, codec: Codecs): Binding & {query(kind: keyof typeof SLOTS): BoardCodec} {
  const stubs = new Map(g.stub.map(s => [s.name, s]));
  const stub = (name: string) => { const s = stubs.get(name); if (!s) throw new TypeError(`UnknownEntry ${name}`); return s; };
  // One codec object per kind, so handles on equal arguments share one interest (keyed by entry, args, codec).
  const built = new Map<keyof typeof SLOTS, BoardCodec>();
  const query = (kind: keyof typeof SLOTS): BoardCodec => {
    let c = built.get(kind);
    if (!c) built.set(kind, c = buildQuery(kind));
    return c;
  };
  const buildQuery = (kind: keyof typeof SLOTS): BoardCodec => {
    const {index, names} = SLOTS[kind];
    const qc = g.queryCodec(codec[`Value${index}`]!, names, names.map((_, s) => codec[`Key${index}_${s}`]!),
      names.map((_, s) => codec[`RowValue${index}_${s}`]!));
    // A deletion carries no row: decoding checks its slot and key, and it yields nothing.
    return {...qc, row(row) {
      const decoded = qc.row(row) as unknown as {value: {tag: string; value?: unknown}};
      return decoded.value.tag === 'Some' ? Object.freeze(decoded.value.value) : undefined;
    }} as BoardCodec;
  };
  const keys = query('all') as unknown as {key(name: string, key: unknown): Uint8Array};
  const tally = query('tally') as unknown as {key(name: string, key: unknown): Uint8Array};
  const local: LocalCodec = {
    key: (slot, key) => slot === 'tallies' ? tally.key(slot, key) : keys.key(slot, key),
    row: boardCodec.row,
  };
  const toWire = (name: string, args: unknown) => name === 'set_member'
    ? {...args as object, member: callerOf((args as {member: string}).member)} : args;
  const entries = Object.fromEntries([...Object.values(COMMANDS), 'move_card', 'rename_card', 'send_once', 'remove_card', ...Object.keys(QUERY_KIND)]
    .map(name => { const s = stub(name); return [name, Object.freeze({key: s.key, kind: s.kind, want: s.want})]; }));
  // The app declares which slots disclose their key intervals; the generator cannot say it yet.
  const queries = Object.fromEntries(Object.entries(QUERIES).map(([kind, q]) =>
    [kind, {...q, want: g.want[SLOTS[kind as Query['kind']].index]!}])) as Binding['queries'];
  return {
    identity: g.identity, names: g.stub.map(s => s.name), wants: [...g.want], kinds: g.kind, stubs: g.stub,
    entries: entries as Binding['entries'], queries, codec: local,
    args: (name, args) => stub(name).args.encode(toWire(name, args)),
    board: (name, args) => name === 'set_member'
      ? {...args as object, member: nameOf((args as {member: Caller}).member)} : args,
    result: (name, bytes) => stub(name).result.decode(bytes),
    refusal(name, bytes) {
      const s = stubs.get(name);
      if (!s) return undefined;
      const decided = s.result.decode(bytes) as Decided;
      return decided.tag === 'Error' ? decided.value.tag : undefined;
    },
    subscription: kind => query(kind),
    denied: value => ['Denied', 'Withheld'].includes((value as {tag: string}).tag),
    caller: callerOf,
    query,
  };
}

// --- The relay between one installation and the Place ----------------------------------------------------

type Batch = Extract<Frame, {tag: 'Batch'}>['values'];
interface Unit { readonly kind: 'content' | 'fate'; readonly publisher: number; readonly version: bigint; readonly batch: Batch }
interface Sent { readonly caller: string; readonly entry: string; readonly label: string; refused?: boolean }

let exchanges = 0;
export function assertServed() {
  assert.ok(exchanges > 0, 'No served hirsel.17 Hello/Welcome exchange');
}

class Relay implements Wire {
  readonly socket: Socket;
  private readonly ws: WebSocket;
  private units: Unit[] = [];
  private readonly heldPieces: Uint8Array[] = [];
  private delivered = 0n;
  private offer?: number;
  private welcomed = false;
  private assembly?: {transfer: bigint; bytes: Uint8Array; at: number; pieces: number};
  private closed = false;
  private readonly calls = new Map<string, Sent>();
  private readonly subs = new Set<number>();
  private readonly subscribed = new Set<number>();
  private readonly net: Hirsel17;
  private readonly install: RealInstallation;

  constructor(net: Hirsel17, install: RealInstallation, caller: string, protocols: string[]) {
    this.net = net; this.install = install;
    const ws = this.ws = new WebSocket(net.place.url, protocols);
    ws.binaryType = 'arraybuffer';
    const self = this;
    this.socket = {
      binaryType: '', onopen: null, onmessage: null, onclose: null, onerror: null,
      send(data) { if (!self.closed) self.out(data, caller); },
      close() { self.hangUp(1000); },
    };
    ws.onopen = () => {
      assert.equal(ws.protocol, 'hirsel.17');
      if (!this.closed) this.socket.onopen?.();
    };
    ws.onerror = () => {};
    ws.onclose = event => {
      if (this.closed) return;
      this.install.closed();
      this.forget();
      this.socket.onclose?.({code: event.code});
    };
    ws.onmessage = event => { if (!this.closed) this.in(new Uint8Array(event.data as ArrayBuffer)); };
  }

  /** Calls and subscriptions the Place has not answered yet, or open subscriptions not yet sent on this connection. */
  get waiting() {
    return !this.closed && (this.calls.size > 0 || this.subs.size > 0 || this.install.awaitingSubscribe(this.subscribed));
  }

  get serving() { return this.subscribed.size; }

  private ended(id: number) {
    this.subs.delete(id);
    this.subscribed.delete(id);
  }

  get stagedBytes() {
    const pieces = this.heldPieces.reduce((n, data) => n + data.length, 0);
    return this.units.reduce((n, u) => n + u.batch[3].reduce((m, g) => m + Group.encode(g).length, 0)
      + u.batch[6].reduce((m, r) => m + QueueReply.encode(r).length, 0), pieces);
  }

  hangUp(code = 1006) {
    if (this.closed) return;
    this.forget();
    this.ws.close();
    queueMicrotask(() => this.socket.onclose?.({code}));
  }

  private forget() {
    this.closed = true;
    this.units = [];
    this.heldPieces.length = 0;
    this.assembly = undefined;
    this.calls.clear();
    this.subs.clear();
    this.subscribed.clear();
    this.net.forget(this);
  }

  private out(data: Uint8Array, caller: string) {
    this.net.touch();
    const frame = Frame.decode(data);
    if (frame.tag === 'Hello') {
      assert.equal(this.offer, undefined);
      assert.equal(frame.values.length, 4);
      this.offer = frame.values[3];
    }
    if (frame.tag === 'Subscribe') {
      assert.ok(this.welcomed && this.offer !== undefined);
      this.install.subscribed(frame.values[0], this.offer);
      this.subs.add(frame.values[0]);
      this.subscribed.add(frame.values[0]);
      this.install.log('out', 'subscribe');
    } else if (frame.tag === 'Unsubscribe') this.ended(frame.value);
    else if (frame.tag === 'Call') {
      for (const start of frame.values[0]) {
        if (start.tag !== 'NumberedStart' && start.tag !== 'OnceStart') continue;
        const item = start.values[1];
        const label = this.install.labelAt(item.position, start.tag === 'OnceStart' ? item.arg : undefined);
        this.install.sent(label, item.handle, item.position);
        this.calls.set(`${item.handle}:${item.position}`, this.net.sent(caller, this.net.binding.names[item.slot] ?? '?', label));
      }
      this.install.log('out', undefined);
    }
    this.ws.send(data);
  }

  // Observe the original records before the relay can split or combine held Batches.
  private observe(frame: Frame, size: number) {
    let pieces = 0;
    if (frame.tag === 'Welcome') {
      assert.ok(this.offer !== undefined && !this.welcomed);
      this.welcomed = true;
      exchanges++;
    }
    if (frame.tag === 'Reset') {
      this.install.reset();
      this.assembly = undefined;
    }
    if (frame.tag === 'Ended') {
      const [id, outcome] = frame.values;
      if (outcome.tag === 'Refused' && outcome.value.tag === 'Budget')
        this.install.served(id, {ended: ROOM});
    }
    if (frame.tag === 'Piece') {
      const [transfer, total, offset, part] = frame.values;
      assert.ok(this.offer !== undefined && total <= this.offer && part.length > 0);
      const a = this.assembly ??= {transfer, bytes: new Uint8Array(total), at: 0, pieces: 0};
      assert.deepEqual([transfer, total, offset], [a.transfer, a.bytes.length, a.at]);
      a.bytes.set(part, offset);
      a.pieces++;
      a.at += part.length;
      if (a.at < total) return;
      this.assembly = undefined;
      frame = Frame.decode(a.bytes);
      size = total;
      pieces = a.pieces;
      assert.equal(frame.tag, 'Batch');
    }
    if (frame.tag !== 'Batch') return;
    for (const group of frame.values[3]) {
      const id = group.values[0];
      this.subs.delete(id);
      if (group.tag === 'Complete') this.install.served(id, {record: size, pieces});
    }
    this.net.batch?.(this.install, frame.values);
  }

  private in(data: Uint8Array) {
    this.net.touch();
    const publisher = now();
    const frame = Frame.decode(data);
    this.observe(frame, data.length);
    if (frame.tag === 'Piece' && this.install.holding) {
      this.heldPieces.push(data);
      return;
    }
    if (frame.tag === 'Ended') this.ended(frame.values[0]);
    if (frame.tag !== 'Batch') { this.socket.onmessage?.({data}); return; }
    const [version, server, base, groups, done, localDone, replies, credit, round] = frame.values;
    for (const reply of replies) {
      const key = `${reply.handle}:${reply.position}`, sent = this.calls.get(key);
      this.calls.delete(key);
      const outcome = 'value' in reply.result && typeof reply.result.value === 'object' ? reply.result.value as Outcome : undefined;
      if (sent && outcome) sent.refused = outcome.tag !== 'Returned' || this.net.binding.refusal(sent.entry, outcome.value) !== undefined;
    }
    const kept = this.install.lossy ? [] : replies;
    if (this.install.trace && !this.install.holding && !this.install.lossy) {
      this.delivered = version;
      this.install.trace.publishers.push(publisher);
      this.socket.onmessage?.({data});
      this.install.log('in', undefined);
      return;
    }
    const rest: Batch = [version, server, base, groups, done, localDone, [], credit, round];
    // A Batch with neither content nor a kept reply carries only credit or other fates: it is never held.
    if (groups.length === 0 && round.tag === 'None' && kept.length === 0) {
      this.emit([{kind: 'content', publisher, version, batch: rest}]);
      return;
    }
    if (groups.length > 0 || round.tag === 'Some') this.units.push({kind: 'content', publisher, version, batch: rest});
    if (kept.length) {
      this.units.push({kind: 'fate', publisher, version,
        batch: [version, server, base, [], [], [], kept, {tag: 'None'}, {tag: 'None'}]});
    }
    this.install.flush(this);
  }

  private emit(units: readonly Unit[]): number | undefined {
    if (units.length === 0) return;
    let version = this.delivered, round: Round | undefined, credit: Batch[7] = {tag: 'None'};
    const [first] = units;
    const batch: Batch = [0n, first!.batch[1], first!.batch[2], [], [], [], [], {tag: 'None'}, {tag: 'None'}];
    for (const u of units) {
      if (u.version > version) version = u.version;
      batch[3].push(...u.batch[3]); batch[4].push(...u.batch[4]); batch[5].push(...u.batch[5]); batch[6].push(...u.batch[6]);
      if (u.batch[7].tag === 'Some') credit = u.batch[7];
      if (u.batch[8].tag === 'Some') round = u.batch[8].value;
    }
    batch[0] = this.delivered = version;
    batch[7] = credit;
    batch[8] = round ? {tag: 'Some', value: round} : {tag: 'None'};
    this.install.trace?.publishers.push(Math.max(...units.map(u => u.publisher)));
    this.socket.onmessage?.({data: Frame.encode({tag: 'Batch', values: batch})});
    this.install.log('in', undefined);
    return Math.max(...units.map(u => u.publisher));
  }

  send(count: number) {
    for (const data of this.heldPieces.splice(0, count)) this.socket.onmessage?.({data});
  }

  release(what: Release): number | undefined {
    if (what !== 'fate') this.send(this.heldPieces.length);
    if (what === 'all') return this.emit(this.units.splice(0));
    const i = this.units.findIndex(u => u.kind === what);
    return i < 0 ? undefined : this.emit(this.units.splice(i, 1));
  }

  drain(): number | undefined {
    this.send(this.heldPieces.length);
    let publisher: number | undefined;
    while (this.units.length) publisher = this.emit(this.units.splice(0, 1));
    return publisher;
  }
}

// --- The transport ---------------------------------------------------------------------------------------

export async function seedBoard(client: Client, b: Binding, seed: Seed) {
  for (const [command, args] of seeding(seed)) {
    const name: CommandName = COMMANDS[command];
    const outcome = await client.call(b.wants[b.names.indexOf(name)]!, b.args(name, args), bytes => bytes);
    const cause = outcome.tag === 'Failed' || outcome.tag === 'Refused' ? outcome.value : outcome;
    const reason = cause.tag === 'Returned' ? b.refusal(name, cause.value) : cause.tag;
    if (reason === undefined) continue;
    const room = cause.tag === 'OutOfBytes' || cause.tag === 'Budget'
      ? ` requested=${cause.value.requested} available=${cause.value.available}` : '';
    throw new Error(`SeedRefused ${command} ${reason}${room}`);
  }
}

export class Hirsel17 implements BoardTransport, Net {
  readonly source = 'hirsel.17';
  batch?: (install: RealInstallation, batch: Batch) => void;
  readonly crashDurable = true;
  // The served SDK's generated module is the code each installation boots offline.
  readonly release: readonly Artifact[];
  readonly place: Served;
  readonly binding: ReturnType<typeof generatedBinding>;
  private readonly ready: Promise<void>;
  private readonly relays = new Set<Relay>();
  private readonly installs = new Set<RealInstallation>();
  private readonly tokens = new Map<string, Promise<Uint8Array>>();
  private readonly dirs = new Map<string, string>();
  private readonly ledger: Sent[] = [];
  private readonly root: string;
  private owner?: {client: Client; effects: object; seeded: number};
  private last = Date.now();

  static async load(place: Served): Promise<(seed: Seed) => Hirsel17> {
    const g = await import(pathToFileURL(join(place.sdk, 'entries.js')).href) as Generated;
    const codec = await import(pathToFileURL(join(place.sdk, 'codec.js')).href) as Codecs;
    const binding = generatedBinding(g, codec);
    const release = [await artifact('entries.js', readFileSync(join(place.sdk, 'entries.js')))];
    return seed => new Hirsel17(place, binding, seed, release);
  }

  private constructor(place: Served, binding: ReturnType<typeof generatedBinding>, seed: Seed, release: readonly Artifact[]) {
    this.place = place;
    this.release = release;
    this.binding = binding;
    this.root = mkdtempSync(join(place.state, 'transport-'));
    this.ready = this.start(seed);
    this.ready.catch(() => {});
  }

  get url() { return this.place.url; }

  private async start(seed: Seed) {
    await run(this.place.hirsel, ['dev', 'restore', 'empty', this.place.board]);
    const b = this.binding;
    const client = await Client.open({url: this.url, storage: new MemoryStorage(), wants: b.wants, kinds: b.kinds,
      stubs: b.stubs, identity: b.identity, credential: () => this.credential(OWNER),
      socket: (url, protocols) => this.plain(url, protocols)});
    try {
      await seedBoard(client, b, seed);
      const effects = client.subscribe(b.wants[SLOTS.effects.index]!, b.args('board_effects', undefined), b.query('effects'));
      this.owner = {client, effects, seeded: 0};
    } catch (error) {
      await client.close();
      throw error;
    }
    await this.quiet();
    this.owner.seeded = this.rows().length;
  }

  // The owner's connection: no relay, but its frames count as traffic for `quiet`.
  private plain(url: string, protocols: string[]): Socket {
    const ws = new WebSocket(url, protocols);
    ws.binaryType = 'arraybuffer';
    const socket: Socket = {binaryType: '', onopen: null, onmessage: null, onclose: null, onerror: null,
      send: data => { this.touch(); ws.send(data); }, close: () => ws.close()};
    ws.onopen = () => socket.onopen?.();
    ws.onerror = () => {};
    ws.onclose = event => socket.onclose?.({code: event.code});
    ws.onmessage = event => { this.touch(); socket.onmessage?.({data: new Uint8Array(event.data as ArrayBuffer)}); };
    return socket;
  }

  private rows(): {caller: Caller; entry: string; op: bigint}[] {
    const state = this.owner && subscriptionReader(this.owner.effects)?.state as Sub | undefined;
    const entries = state?.image?.slots.get('effects')?.entries;
    if (!entries) return [];
    return [...entries].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)
      .map(([, row]) => row.decoded as {caller: Caller; entry: string; op: bigint});
  }

  async install(name: string, caller: string, offer?: number): Promise<RealInstallation> {
    await this.ready;
    return RealInstallation.install(this, name, caller, offer);
  }

  async effects(): Promise<readonly PlaceEffect[]> {
    await this.ready;
    await this.quiet();
    const seen = new Map<string, number>();
    return this.rows().slice(this.owner!.seeded).map(({caller, entry, op}) => {
      const who = nameOf(caller), pair = `${who}\u0000${entry}`, k = seen.get(pair) ?? 0;
      seen.set(pair, k + 1);
      const label = this.ledger.filter(s => s.caller === who && s.entry === entry && !s.refused)[k]?.label ?? `${who.toLowerCase()}?`;
      return {intent: label, op: entry === 'increment' ? Number(op) : entry};
    });
  }

  storage(id: string): NodeStorage {
    let dir = this.dirs.get(id);
    if (!dir) this.dirs.set(id, dir = mkdtempSync(join(this.root, `${id}-`)));
    return new NodeStorage(dir, {codeBytesMax: 1 << 20});
  }

  credential(caller: string): Promise<Uint8Array> {
    let token = this.tokens.get(caller);
    if (!token) {
      token = run(this.place.hirsel, ['dev', 'token', this.place.board, '--subject', caller, '--lifetime', '3600'])
        .then(({stdout}) => utf8.encode(stdout.trim()));
      this.tokens.set(caller, token);
    }
    return token;
  }

  connect(install: RealInstallation, caller: string, protocols: string[]): Wire {
    const relay = new Relay(this, install, caller, protocols);
    this.relays.add(relay);
    return relay;
  }

  forget(relay: Relay) { this.relays.delete(relay); }
  adopt(install: RealInstallation) { this.installs.add(install); }
  drop(install: RealInstallation) { this.installs.delete(install); }
  touch() { this.last = Date.now(); }

  /** The first transmission of each call, in the order the relays saw them. */
  sent(caller: string, entry: string, label: string): Sent {
    const known = this.ledger.find(s => s.label === label && s.caller === caller);
    if (known) return known;
    const sent: Sent = {caller, entry, label};
    this.ledger.push(sent);
    return sent;
  }

  async quiet() {
    const limit = Date.now() + QUIET_LIMIT_MS;
    while (Date.now() < limit) {
      await sleep(25);
      if ([...this.relays].some(r => r.waiting) || [...this.installs].some(i => i.connecting)) continue;
      if (Date.now() - this.last >= QUIET_MS) return;
    }
  }

  async close() {
    await this.ready.catch(() => {});
    for (const install of [...this.installs]) await install.stop();
    await this.owner?.client.close();
    rmSync(this.root, {recursive: true, force: true});
  }
}
