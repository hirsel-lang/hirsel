// The board's codecs and descriptors as the Loopback Place's installations use them: bigint-aware JSON
// values and `place.ts` keys, standing in for the generated bindings `hirsel17.ts` uses.
import type {Options} from '../../client/live.js';
import type {Caller, Want} from '../../client/protocol/frame.js';
import type {SubscriptionCodec} from '../../client/image.js';
import type {EntryDescriptor, LocalCodec, QueryDescriptor} from '../../client/local.js';
import {ENTRIES, QUERIES, codec as localCodec, encodeKey, type CommandName, type Query} from './place.ts';

export const utf8 = new TextEncoder(), text = new TextDecoder();
export const encodeJson = (v: unknown) => utf8.encode(JSON.stringify(v, (_, x) => typeof x === 'bigint' ? {$n: `${x}`} : x));
export const decodeJson = (bytes: Uint8Array): unknown => JSON.parse(text.decode(bytes),
  (_, x) => x !== null && typeof x === 'object' && typeof x.$n === 'string' && Object.keys(x).length === 1 ? BigInt(x.$n) : x);

export const NAMES = Object.keys(ENTRIES) as (keyof typeof ENTRIES)[];
export type QueryName = 'board_window' | 'board_all' | 'board_tally' | 'board_page';
export const QUERY_KIND = {board_window: 'window', board_all: 'all', board_tally: 'tally', board_page: 'page'} as const;
const SLOT_NAMES: Record<Query['kind'], readonly string[]> = {window: ['cards', 'comments'], all: ['cards', 'comments'],
  tally: ['tallies'], page: ['cards']};
export const slotIndex = (kind: Query['kind'], name: string) => SLOT_NAMES[kind].indexOf(name);
// As in the Runner, a row key and a cover bound are data-tree keys: the table's id as a big-endian u32,
// then the slot's key codec bytes. The ids are `board.hirsel`'s, numbered in declaration order.
const TABLE_ID: Record<string, number> = {cards: 1, comments: 2, tallies: 4};
const TABLE_KEY = 4;
export const treeKey = (slot: string, key: Uint8Array) => {
  const out = new Uint8Array(TABLE_KEY + key.length);
  new DataView(out.buffer).setUint32(0, TABLE_ID[slot]!);
  out.set(key, TABLE_KEY);
  return out;
};

// A query's value: one byte, 1 for a selection and 0 for the Place's `Denied` answer. A page's value is its JSON.
export const DENIED = 0, SELECTED = 1;
export const WITHHELD = {tag: 'Withheld'} as const;
type Decision = {tag: 'Ok'; value: unknown} | {tag: 'Error'; reason: {tag: string}};

export type BoardCodec = SubscriptionCodec<unknown, Record<string, unknown>, Record<string, unknown>>;
/** The codecs and descriptors of one Place's entries, as the installation's glue uses them. */
export interface Binding {
  readonly identity: NonNullable<Options['identity']>;
  readonly names: readonly string[];
  readonly wants: Want[];
  readonly kinds: Options['kinds'];
  readonly stubs: NonNullable<Options['stubs']>;
  readonly entries: Readonly<Record<CommandName | QueryName, EntryDescriptor>>;
  readonly queries: Readonly<Record<Query['kind'], QueryDescriptor>>;
  readonly codec: LocalCodec;
  args(name: string, args: unknown): Uint8Array;
  /** A stored intent's decoded arguments, in the board's shapes. */
  board(name: string, args: unknown): unknown;
  result(name: string, bytes: Uint8Array): unknown;
  /** The `Refusal` tag of an entry's returned bytes, or undefined for a success. */
  refusal(name: string, bytes: Uint8Array): string | undefined;
  subscription(kind: Query['kind']): BoardCodec;
  denied(value: unknown): boolean;
  caller(name: string): Caller;
}

export const callerOf = (name: string): Caller => {
  const subject = new Uint8Array(16);
  subject.set(utf8.encode(name).subarray(0, 16));
  return {issuer: 2, subject};
};

// One codec object per kind, so handles on equal arguments share one interest (keyed by entry, args, codec).
const SUBSCRIPTION_CODECS = new Map<Query['kind'], BoardCodec>();
function subscriptionCodec(kind: Query['kind']): BoardCodec {
  let c = SUBSCRIPTION_CODECS.get(kind);
  if (!c) SUBSCRIPTION_CODECS.set(kind, c = buildSubscriptionCodec(kind));
  return c;
}

function buildSubscriptionCodec(kind: Query['kind']): BoardCodec {
  const names = SLOT_NAMES[kind];
  return {
    value: kind === 'page' ? decodeJson
      : bytes => { if (bytes.length !== 1 || bytes[0]! > 1) throw new TypeError('BadValue'); return bytes[0]!; },
    slot: position => { const name = names[position]; if (name === undefined) throw new TypeError('BadSlot'); return name; },
    row: row => row.value.tag === 'Some' ? Object.freeze(decodeJson(row.value.value)) : undefined,
    key: (slot, key) => encodeKey(String(slot), key),
    keyPrefixBytes: TABLE_KEY,
  } as BoardCodec;
}

export const LOOPBACK: Binding = {
  identity: {digest: new Uint8Array(32).fill(0xb0), target: 'local-board', n_place: 1n},
  names: NAMES,
  wants: NAMES.map(n => ENTRIES[n].want),
  kinds: NAMES.map(n => ENTRIES[n].kind),
  stubs: NAMES.map(n => ({key: ENTRIES[n].key, args: {decode: decodeJson}})),
  entries: ENTRIES, queries: QUERIES, codec: localCodec,
  args: (_, args) => encodeJson(args),
  board: (_, args) => args,
  result: (_, bytes) => decodeJson(bytes),
  refusal: (_, bytes) => { const d = decodeJson(bytes) as Decision; return d.tag === 'Error' ? d.reason.tag : undefined; },
  subscription: subscriptionCodec,
  denied: value => value === DENIED || (value as {tag?: string} | null)?.tag === WITHHELD.tag,
  caller: callerOf,
};
