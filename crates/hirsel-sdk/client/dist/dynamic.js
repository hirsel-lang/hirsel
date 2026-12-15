export { decodeDescribe } from './describe.js';
/**
 * @import {EventTransport} from './client-api.js'
 */
/**
 * @import {Describe, DescribeEntry, DescribeSlot} from './describe.js'
 */
/**
 * @import {CallOptions, Subscription, SubscriptionCodec} from './image.js'
 */
import { equal } from './image.js';
/**
 * @import {Outcome} from './outcome.js'
 */
/**
 * @import {PendingCall} from './publication.js'
 */
/**
 * @import {Option} from './protocol/codec.js'
 */
import { Malformed } from './protocol/codec.js';
/**
 * @import {LiveRoom, RoomHandlers} from './room.js'
 */
/**
 * @typedef {{ readonly slot: string; readonly key: unknown; readonly value: Option<unknown> }} DynamicRow
 */
/**
 * @typedef {Record<string, DynamicRow>} Rows
 */
/**
 * @typedef {Record<string, unknown>} Keys
 */
/**
 * @typedef {{ call(key: string, args: unknown, options?: CallOptions): PendingCall<Outcome<unknown>>; subscribe(key: string, args: unknown): Subscription<unknown, Rows, Keys>; room(key: string, args: unknown, handlers?: RoomHandlers<unknown, unknown>): LiveRoom<unknown, unknown, unknown, Rows, Keys> }} DynamicBindings
 */
/**
 * @param {DescribeEntry & {slots: readonly DescribeSlot[]}} entry
 */
function projection(entry) {
    const names = new Map(entry.slots.map(slot => [slot.name, slot]));
    /**
     * @param {string} name
     */
    function named(name) {
        const slot = names.get(name);
        if (!slot)
            throw new Malformed('unknown row slot');
        return slot;
    }
    /**
     * @param {number} i
     */
    function at(i) {
        if (!Number.isInteger(i) || i < 0 || i >= entry.slots.length)
            throw new Malformed('unknown row slot');
        return entry.slots[i];
    }
    const decode = (/**
     * @param {DescribeSlot} slot
     * @param {Uint8Array} key
     * @param {Option<Uint8Array>} value
     * @returns {DynamicRow}
     */
    (slot, key, value) => ({
        slot: slot.name, key: slot.key.decode(key),
        value: value.tag === 'Some' ? { tag: 'Some', value: slot.row.decode(value.value) } : value,
    }));
    /**
     * @type {SubscriptionCodec<unknown, Rows, Keys>}
     */
    const codec = {
        value: entry.result.decode, encodeValue: entry.result.encode,
        slot: i => at(i).name, key: (name, value) => named(name).key.encode(value),
        keyPrefixBytes: 4,
        row(row) {
            if (row.key.length < 4)
                throw new Malformed('truncated collection key');
            return decode(at(row.slot), row.key.subarray(4), row.value);
        },
        encodeRow(name, key, row) {
            const slot = named(name);
            if (row.slot !== name || row.value.tag !== 'Some' || !equal(slot.key.encode(row.key), key))
                throw new Malformed('invalid projection row');
            const raw = slot.row.encode(row.value.value);
            return { raw, decoded: decode(slot, key, { tag: 'Some', value: raw }) };
        },
    };
    return { codec, local: {
            key: codec.key,
            /**
             * @param {string} name
             * @param {Uint8Array} _key
             * @param {unknown} value
             */
            row(name, _key, value) {
                named(name).row.encode(value);
                return value;
            },
        } };
}
/** Bind by canonical export key (escaped module path, slash, escaped entry name). */
/**
 * @param {Describe} description
 * @param {EventTransport} client
 * @returns {DynamicBindings}
 */
export function bindDynamic(description, client) {
    const entries = new Map(description.stubs.map(entry => [entry.key, entry]));
    // Equal subscriptions share interest only when their codec object is the same.
    const projections = (/**
     * @type {Map<string, { codec: SubscriptionCodec<unknown, Rows, Keys>; local: { key: <S extends string>(slot: S, value: unknown) => Uint8Array; row(name: string, _key: Uint8Array, value: unknown): unknown; }; }>}
     */
    (new Map()));
    for (const entry of description.stubs)
        if ('slots' in entry)
            projections.set(entry.key, projection(entry));
    return {
        call(key, args, options) {
            const e = entries.get(key);
            if (!e || 'slots' in e)
                throw new TypeError('unknown call: ' + key);
            return client.call(e.want, e.args.encode(args), e.result.decode, options);
        },
        subscribe(key, args) {
            const e = entries.get(key);
            if (e?.kind !== 'query' && e?.kind !== 'event')
                throw new TypeError('unknown subscription: ' + key);
            const { codec, local } = (/**
             * @type {{ codec: SubscriptionCodec<unknown, Rows, Keys>; local: { key: <S extends string>(slot: S, value: unknown) => Uint8Array; row(name: string, _key: Uint8Array, value: unknown): unknown; }; }}
             */
            (projections.get(key)));
            const encoded = e.args.encode(args);
            return e.kind === 'event' ? client.subscribeEvent(e.want, encoded, e.payload.decode, codec)
                : client.subscribe(e.want, encoded, codec, { query: e, args, codec: local });
        },
        room(key, args, handlers = {}) {
            const e = entries.get(key);
            if (e?.kind !== 'room')
                throw new TypeError('unknown room: ' + key);
            return client.room(e.want, e.args.encode(args), handlers, (/**
             * @type {{ codec: SubscriptionCodec<unknown, Rows, Keys>; local: { key: <S extends string>(slot: S, value: unknown) => Uint8Array; row(name: string, _key: Uint8Array, value: unknown): unknown; }; }}
             */
            (projections.get(key))).codec, e.room);
        },
    };
}
