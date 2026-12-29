export {decodeDescribe, type Describe, type DescribeEntry, type DescribeHook, type DescribeHostEntry,
  type DescribeHttpBinding, type DescribeRetention, type DescribeSchema, type DescribeSlot} from './describe.js';
import type {EventTransport} from './client-api.js';
import type {Describe, DescribeEntry, DescribeSlot} from './describe.js';
import {equal, type CallOptions, type Subscription, type SubscriptionCodec} from './image.js';
import type {Outcome} from './outcome.js';
import type {PendingCall} from './publication.js';
import {Malformed, type Option} from './protocol/codec.js';
import type {LiveRoom, RoomHandlers} from './room.js';

export interface DynamicRow {
  readonly slot: string;
  readonly key: unknown;
  readonly value: Option<unknown>;
}
type Rows = Record<string, DynamicRow>;
type Keys = Record<string, unknown>;
export interface DynamicBindings {
  call(key: string, args: unknown, options?: CallOptions): PendingCall<Outcome<unknown>>;
  subscribe(key: string, args: unknown): Subscription<unknown, Rows, Keys>;
  room(key: string, args: unknown, handlers?: RoomHandlers<unknown, unknown>): LiveRoom<unknown, unknown, unknown, Rows, Keys>;
}

function projection(entry: DescribeEntry & {slots: readonly DescribeSlot[]}) {
  const names = new Map(entry.slots.map(slot => [slot.name, slot]));
  function named(name: string) {
    const slot = names.get(name);
    if (!slot) throw new Malformed('unknown row slot');
    return slot;
  }
  function at(i: number) {
    if (!Number.isInteger(i) || i < 0 || i >= entry.slots.length) throw new Malformed('unknown row slot');
    return entry.slots[i];
  }
  const decode = (slot: DescribeSlot, key: Uint8Array, value: Option<Uint8Array>): DynamicRow => ({
    slot: slot.name, key: slot.key.decode(key),
    value: value.tag === 'Some' ? {tag: 'Some', value: slot.row.decode(value.value)} : value,
  });
  const codec: SubscriptionCodec<unknown, Rows, Keys> = {
    value: entry.result.decode, encodeValue: entry.result.encode,
    slot: i => at(i).name, key: (name, value) => named(name).key.encode(value),
    keyPrefixBytes: 4,
    row(row) {
      if (row.key.length < 4) throw new Malformed('truncated collection key');
      return decode(at(row.slot), row.key.subarray(4), row.value);
    },
    encodeRow(name, key, row) {
      const slot = named(name);
      if (row.slot !== name || row.value.tag !== 'Some' || !equal(slot.key.encode(row.key), key))
        throw new Malformed('invalid projection row');
      const raw = slot.row.encode(row.value.value);
      return {raw, decoded: decode(slot, key, {tag: 'Some', value: raw})};
    },
  };
  return {codec, local: {
    key: codec.key,
    row(name: string, _key: Uint8Array, value: unknown) {
      named(name).row.encode(value);
      return value;
    },
  }};
}

/** Bind by canonical export key (escaped module path, slash, escaped entry name). */
export function bindDynamic(description: Describe, client: EventTransport): DynamicBindings {
  const entries = new Map(description.stubs.map(entry => [entry.key, entry]));
  // Equal subscriptions share interest only when their codec object is the same.
  const projections = new Map<string, ReturnType<typeof projection>>();
  for (const entry of description.stubs) if ('slots' in entry) projections.set(entry.key, projection(entry));
  return {
    call(key, args, options) {
      const e = entries.get(key);
      if (!e || 'slots' in e) throw new TypeError('unknown call: ' + key);
      return client.call(e.want, e.args.encode(args), e.result.decode, options);
    },
    subscribe(key, args) {
      const e = entries.get(key);
      if (e?.kind !== 'query' && e?.kind !== 'event') throw new TypeError('unknown subscription: ' + key);
      const {codec, local} = projections.get(key)!;
      const encoded = e.args.encode(args);
      return e.kind === 'event' ? client.subscribeEvent(e.want, encoded, e.payload.decode, codec)
        : client.subscribe(e.want, encoded, codec, {query: e, args, codec: local});
    },
    room(key, args, handlers = {}) {
      const e = entries.get(key);
      if (e?.kind !== 'room') throw new TypeError('unknown room: ' + key);
      return client.room(e.want, e.args.encode(args), handlers, projections.get(key)!.codec, e.room);
    },
  };
}
