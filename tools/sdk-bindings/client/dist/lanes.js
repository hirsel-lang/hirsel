/**
 * @import {HttpReply} from './delivery.js'
 */
/**
 * @import {Clock} from './browser.js'
 */
/**
 * @import {Deadlines} from './deadlines.js'
 */
/**
 * @import {EntryKind, Options} from './client-api.js'
 */
import { ClientError } from './client-api.js';
import { empty } from './fifo.js';
/**
 * @import {FindWant} from './bindings.js'
 */
import { key as hex } from './image.js';
/**
 * @import {Caller, HttpRequest, Installation, Lease, Pending, Storage, StreamId, StreamRecord} from './persistence.js'
 */
import { CorruptState, fresh, intact, leaseStreams, maxU64, recover } from './persistence.js';
/**
 * @import {SendWindow} from './credit.js'
 */
import { defaultFrameMax, callHeader, callItemBytes, callsMax, entryKey, localItemBytes } from './credit.js';
/**
 * @import {CallItem, CallStart, Done, LocalDone, LocalItem, Want, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Outcome} from './outcome.js'
 */
import { intentBytes } from './publication-driver.js';
/**
 * @import {PendingCall} from './publication.js'
 */
/**
 * @import {PendingIntent, RecoveryIdentity, Scope} from './protocol/step.js'
 */
/**
 * @import {Phase} from './state.js'
 */
import { laneAttempt } from './state.js';
/**
 * @typedef {{ resolve: (outcome: Outcome<Uint8Array>) => void; reject: (error: unknown) => void; intent: bigint; order: bigint; deadlineAt?: number; validate?: (bytes: Uint8Array) => unknown }} Waiter
 */
/**
 * @typedef {{ readonly slot: number; readonly kind: EntryKind; readonly once: boolean; readonly entryKey: Uint8Array }} Binding
 */
/**
 * @typedef {readonly [stream: string, lease: Lease, binding?: Binding]} Leased
 */
/**
 * @typedef {Waiter & { want: Want; args: Uint8Array; binding?: Binding; http?: HttpRequest; slotIndex?: number; alarmAt?: number; alarmIndex?: number; queueItem?: import('./queues.js').Item; pendingRow?: PendingIntent; failed?: (bytes: Uint8Array) => boolean }} QueuedCall
 */
/**
 * @param {unknown} value
 * @returns {boolean}
 */
function domainError(value) {
    return value !== null && typeof value === 'object' && 'tag' in value && value.tag === 'Error';
}
const noError = () => false;
const yesError = () => true;
/**
 * @template R
 * @param {bigint} intent
 * @param {unknown} error
 * @returns {PendingCall<Outcome<R>>}
 */
export function refused(intent, error) {
    return Object.assign((/**
     * @type {typeof Promise.reject<Outcome<R>>}
     */
    (Promise.reject))(error), { intent, domainError: noError });
}
// The validation pass and the completion read the same decoded value. The
// bytes remain owned by this call through validation and publication.
/**
 * @template R
 * @implements {QueuedCall}
 */
export class TypedCall {
    intent;
    pendingRow;
    binding;
    http;
    decode;
    /**
     * @returns {Want}
     */
    get want() { return this.pendingRow.entry; }
    /**
     * @returns {Uint8Array}
     */
    get args() { return this.pendingRow.arguments; }
    /**
     * @returns {bigint}
     */
    get order() { return this.pendingRow.order; }
    /**
     * @type {PendingCall<Outcome<R>>}
     */
    answer;
    /**
     * @type {(number) | undefined}
     */
    slotIndex = undefined;
    /**
     * @type {(number) | undefined}
     */
    alarmAt = undefined;
    /**
     * @type {(number) | undefined}
     */
    alarmIndex = undefined;
    /**
     * @type {(number) | undefined}
     */
    deadlineAt = undefined;
    /**
     * @type {(import('./queues.js').Item) | undefined}
     */
    queueItem = undefined;
    /**
     * @type {(outcome: Outcome<R>) => void}
     */
    accept = (/**
     * @type {(outcome: Outcome<R>) => void}
     */
    ((/**
     * @type {unknown}
     */
    (undefined))));
    /**
     * @type {(error: unknown) => void}
     */
    reject = (/**
     * @type {(error: unknown) => void}
     */
    ((/**
     * @type {unknown}
     */
    (undefined))));
    /**
     * @type {(Uint8Array) | undefined}
     */
    bytes = undefined;
    /**
     * @type {(R) | undefined}
     */
    decodedValue = undefined;
    isError = false;
    /**
     * @param {bigint} intent
     * @param {PendingIntent} pendingRow
     * @param {Binding | undefined} binding
     * @param {HttpRequest | undefined} http
     * @param {(bytes: Uint8Array) => R} decode
     */
    constructor(intent, pendingRow, binding, http, decode) {
        this.intent = intent;
        this.pendingRow = pendingRow;
        this.binding = binding;
        this.http = http;
        this.decode = decode;
        const answer = (/**
         * @type {PendingCall<Outcome<R>> & {intent: bigint; domainError: () => boolean}}
         */
        ((/**
         * @type {Promise<Outcome<R>>}
         */
        (new Promise((ok, fail) => { this.accept = ok; this.reject = fail; })))));
        answer.intent = intent;
        answer.domainError = noError;
        this.answer = answer;
    }
    /**
     * @param {Uint8Array} bytes
     * @returns {R}
     */
    read(bytes) {
        if (this.bytes !== bytes) {
            const value = this.decode(bytes);
            this.decodedValue = value;
            this.bytes = bytes;
            const err = domainError(value);
            this.isError = err;
            if (err)
                ((/**
                 * @type {{domainError: () => boolean}}
                 */
                (this.answer))).domainError = yesError;
        }
        return (/**
         * @type {NonNullable<R>}
         */
        (this.decodedValue));
    }
    /**
     * @param {Uint8Array} bytes
     * @returns {void}
     */
    validate(bytes) { if (!this.http)
        this.read(bytes); }
    /**
     * @param {Uint8Array} bytes
     * @returns {boolean}
     */
    failed(bytes) { return this.bytes === bytes ? this.isError : domainError(this.read(bytes)); }
    /**
     * @param {Outcome<Uint8Array>} outcome
     * @returns {void}
     */
    resolve(outcome) {
        try {
            if (outcome.tag === 'Returned') {
                const value = this.bytes === outcome.value ? (/**
                 * @type {NonNullable<R>}
                 */
                (this.decodedValue)) : this.read(outcome.value);
                this.bytes = undefined;
                this.decodedValue = undefined;
                this.accept({ tag: 'Returned', value });
            }
            else {
                this.accept(outcome);
            }
        }
        catch (error) {
            this.reject(error);
        }
    }
}
/**
 * @typedef {{ readonly id: number; stream: string; record: StreamRecord; lease: Lease; call?: Waiter; binding?: Binding; abort?: AbortController; retry?: unknown; forbidden?: boolean }} Lane
 */
/**
 * @typedef {{ lane: Lane; outcome: Outcome<Uint8Array>; advance: boolean; retire?: boolean; http?: HttpReply; deliveryVersion?: bigint }} Completion
 */
/**
 * @param {Lane} lane
 * @param {Error} error
 * @returns {void}
 */
export function rejectLaneCall(lane, error) {
    const call = lane.call;
    lane.call = undefined;
    call?.reject(error);
}
/**
 * @param {FindWant} findWant
 * @param {readonly EntryKind[]} kinds
 * @param {readonly Want[]} wants
 */
export function indexBindings(findWant, kinds, wants) {
    const bindings = kinds.map((/**
     * @returns {Binding}
     */
    (kind, slot) => ({ slot, kind, once: unrecovered(wants[slot]), entryKey: entryKey(wants[slot]) })));
    return (/**
     * @param {Want} want
     * @returns {Binding | undefined}
     */
    (want) => bindings[findWant(want) ?? -1]);
}
/**
 * @typedef {ReturnType<typeof indexBindings>} FindBinding
 */
// The stored installation, or a fresh one in place of a missing or corrupt one.
/**
 * @param {Storage} storage
 * @returns {Promise<{state: Installation; reset: boolean}>}
 */
export async function readInstallation(storage) {
    /**
     * @type {Installation | null}
     */
    let state;
    try {
        state = await storage.read();
    }
    catch (error) {
        if (!(error instanceof CorruptState))
            throw error;
        state = null;
    }
    return state && intact(state) ? { state, reset: false } : { state: fresh(state?.installation), reset: true };
}
/**
 * @param {Options} options
 * @param {FindBinding} bindingFor
 * @param {Array<[string, Lease]>} leased
 * @param {Installation} state
 * @param {boolean} reset
 */
export async function loadLanes(options, bindingFor, leased, state, reset) {
    leased.push(...await leaseStreams(options.storage, state));
    if (leased.length === 0)
        throw new ClientError('StreamLeaseUnavailable');
    /**
     * @type {(bigint | undefined)[]}
     */
    const lost = [];
    const { changed, lanes } = recoverLanes(state, leased, bindingFor, intent => lost.push(intent));
    if (changed)
        await options.storage.write(state);
    if (reset)
        lost.push(undefined);
    return { lanes, lost };
}
/**
 * @param {Installation} state
 * @param {readonly Leased[]} leased
 * @param {FindBinding} bindingFor
 * @param {(intent: bigint) => void} onLost
 * @returns {{changed: boolean; lanes: Leased[]}}
 */
export function recoverLanes(state, leased, bindingFor, onLost) {
    let changed = false;
    const lanes = leased.map(([stream, lease]) => {
        const pending = state.streams[stream].pending;
        const binding = pending && !pending.http ? bindingFor(pending.want) : undefined;
        changed = recover(state, stream, binding?.kind === 'granted', onLost) || changed;
        return (/**
         * @type {const}
         */
        ([stream, lease, state.streams[stream].pending ? binding : undefined]));
    });
    return { changed, lanes };
}
// A call sent once as a LocalItem: an unrecovered entry, participating or not (RUNNER-SPEC H5, H6).
export const unrecovered = (/**
 * @param {Want} w
 */
(w) => w.recovery.tag === 'Some' && w.recovery.value.tag !== 'Recovered');
export const callSize = (/**
 * @param {QueuedCall} call
 * @param {number} frameMax
 */
(call, frameMax) => unrecovered(call.want) ? localItemBytes(call.args, frameMax) : callItemBytes(call.args, frameMax));
/**
 * @param {WindowWant} out
 * @param {PendingLanes} pending
 * @param {ReadonlyMap<number, Lane>} lanes
 * @param {ReadonlyMap<bigint, QueuedCall>} local
 * @param {{readonly size: number; [Symbol.iterator](): IterableIterator<QueuedCall>}} queue
 * @returns {WindowWant}
 */
export function callDemandInto(out, pending, lanes, local, queue) {
    if (pending.wireCalls === 0 && pending.unsent === 0 && local.size === 0 && queue.size === 0) {
        out.calls = 0;
        out.byte_count = 0n;
        out.head_bytes = 0;
        return out;
    }
    let calls = pending.wireCalls, bytes = pending.wireBytes, head = 0;
    if (pending.unsent)
        for (const lane of lanes.values()) {
            const row = lane.record.pending;
            if (row && !row.http && !row.inflight) {
                head = callItemBytes(row.args, pending.frameMax);
                break;
            }
        }
    if (local.size)
        for (const call of local.values()) {
            calls++;
            bytes += callSize(call, pending.frameMax);
        }
    if (queue.size)
        for (const call of queue) {
            if (calls >= callsMax)
                break;
            if (call.http)
                continue;
            calls++;
            const size = callSize(call, pending.frameMax);
            bytes += size;
            if (head === 0)
                head = size;
        }
    out.calls = Math.min(calls, callsMax);
    out.byte_count = BigInt(bytes);
    out.head_bytes = head;
    return out;
}
/**
 * @param {PendingLanes} pending
 * @param {Iterable<Lane>} lanes
 * @param {Iterable<QueuedCall>} local
 * @param {Iterable<QueuedCall>} queue
 * @returns {WindowWant}
 */
export function callDemand(pending, lanes, local, queue) {
    let calls = pending.wireCalls, bytes = pending.wireBytes, head = 0;
    if (pending.unsent)
        for (const lane of lanes) {
            const row = lane.record.pending;
            if (row && !row.http && !row.inflight) {
                head = callItemBytes(row.args, pending.frameMax);
                break;
            }
        }
    for (const call of local) {
        calls++;
        bytes += callSize(call, pending.frameMax);
    }
    for (const call of queue) {
        if (calls >= callsMax)
            break;
        if (call.http)
            continue;
        calls++;
        const size = callSize(call, pending.frameMax);
        bytes += size;
        if (head === 0)
            head = size;
    }
    return { calls: Math.min(calls, callsMax), byte_count: BigInt(bytes), head_bytes: head };
}
// Owned by the serial session pump. The selected rows stay live through the
// storage receipt, then clear before the next pump or idle period.
export class CallSelection {
    /**
     * @type {Lane[]}
     */
    ready = [];
    /**
     * @type {QueuedCall[]}
     */
    stored = [];
    /**
     * @type {QueuedCall[]}
     */
    local = [];
    /**
     * @type {(Lane | undefined)[]}
     */
    free = [];
    /**
     * @param {Iterable<Lane>} recovery
     * @param {readonly QueuedCall[]} waiting
     * @param {SendWindow} window
     * @param {Extract<Phase, {tag: 'Ready'}>} phase
     * @returns {void}
     */
    select(recovery, waiting, window, phase) {
        const room = window.available();
        let count = 0, bytes = 0;
        for (const lane of recovery) {
            const row = lane.record.pending;
            if (!row || lane.forbidden || laneAttempt(phase, lane.id).attempt.tag !== 'Idle')
                continue;
            if (!row.http) {
                const size = callItemBytes(row.args, window.frameMax);
                if (count === callsMax || BigInt(count + 1) > room.calls || BigInt(bytes + size) > room.bytes ||
                    row.args.length > window.argumentMax || size > window.itemMax || (count > 0 && bytes + size + callHeader > window.frameMax))
                    break;
                count++;
                bytes += size;
            }
            this.ready.push(lane);
        }
        for (const call of waiting) {
            if (call.http) {
                this.stored.push(call);
                continue;
            }
            const size = callSize(call, window.frameMax);
            if (count === callsMax || BigInt(count + 1) > room.calls || BigInt(bytes + size) > room.bytes ||
                size > window.itemMax || (count > 0 && bytes + size + callHeader > window.frameMax))
                break;
            count++;
            bytes += size;
            (call.binding?.kind === 'transact' || unrecovered(call.want) ? this.local : this.stored).push(call);
        }
    }
    // A lane without a pending call for each stored call, while there are any.
    /**
     * @param {Iterable<Lane>} lanes
     * @returns {void}
     */
    takeLanes(lanes) {
        this.free.length = this.stored.length;
        this.free.fill(undefined);
        let i = 0;
        for (const lane of lanes) {
            if (i === this.free.length)
                return;
            if (!lane.record.pending && !lane.call)
                this.free[i++] = lane;
        }
    }
    /**
     * @param {bigint} installation
     * @param {bigint} now
     * @param {bigint} age
     * @returns {boolean}
     */
    needsDirectory(installation, now, age) {
        for (const lane of this.free)
            if (!lane?.record.id || needsRemint(lane.record, installation, now, age))
                return true;
        for (const lane of this.ready)
            if (needsRemint(lane.record, installation, now, age))
                return true;
        return false;
    }
    /**
     * @returns {void}
     */
    clear() { empty(this.ready); empty(this.stored); empty(this.local); empty(this.free); }
}
/**
 * @param {StreamRecord} arg0
 * @param {bigint} installation
 * @param {bigint} now
 * @param {bigint} age
 * @returns {boolean}
 */
export function needsRemint({ id, sent, minter }, installation, now, age) {
    return !!id && !sent && minter === installation && now - id.t > age;
}
/**
 * @param {CallItem[]} calls
 * @param {LocalItem[]} local
 * @returns {CallStart[]}
 */
export function callStarts(calls, local) {
    /**
     * @type {CallStart[]}
     */
    const starts = [];
    for (const item of calls)
        starts.push({ tag: 'StreamStart', values: [item.arg.length, item] });
    for (const item of local)
        starts.push({ tag: 'LocalStart', values: [item.arg.length, item] });
    return starts;
}
/**
 * @type {Outcome<Uint8Array>}
 */
export const deadlineRefused = { tag: 'Refused', value: { tag: 'Deadline' } };
export const expired = (/**
 * @param {Waiter | undefined} call
 * @param {number} now
 * @returns {boolean}
 */
(call, now) => call?.deadlineAt !== undefined && now >= call.deadlineAt);
/**
 * @param {Clock} clock
 * @param {Deadlines} deadlines
 * @param {QueuedCall} call
 * @param {AbortSignal | undefined} signal
 * @param {number | undefined} deadlineMs
 * @param {(why: {error?: unknown}) => void} drop
 * @returns {void}
 */
export function watchWaiter(clock, deadlines, call, signal, deadlineMs, drop) {
    const { resolve, reject } = call;
    const cancel = () => drop({ error: (/**
         * @type {AbortSignal}
         */
        (signal)).reason });
    const done = () => {
        deadlines.remove(call);
        signal?.removeEventListener('abort', cancel);
    };
    call.resolve = outcome => { done(); resolve.call(call, outcome); };
    call.reject = error => { done(); reject(error); };
    signal?.addEventListener('abort', cancel, { once: true });
    if (deadlineMs !== undefined) {
        call.deadlineAt = clock.now() + deadlineMs;
        deadlines.set(call, call.deadlineAt);
    }
}
const wantPrefixes = (/**
 * @type {WeakMap<Want, string>}
 */
(new WeakMap()));
/**
 * @param {Want} want
 * @returns {string}
 */
function wantPrefix(want) {
    let prefix = wantPrefixes.get(want);
    if (prefix === undefined) {
        const rec = want.recovery.tag === 'Some' ? want.recovery.value.tag : '';
        prefix = `${want.args_fp}:${want.result_fp}:${hex(want.identity)}:${rec}`;
        wantPrefixes.set(want, prefix);
    }
    return prefix;
}
/**
 * @param {Want} want
 * @param {HttpRequest} request
 * @returns {string}
 */
function httpKey(want, request) {
    const ct = request.contentType ?? '';
    const body = request.body;
    return `${wantPrefix(want)}\0${request.path.length}:${request.path}\0${ct.length}:${ct}\0${body === undefined ? 'u' : `s${body}`}`;
}
export class PendingLanes {
    frameMax = defaultFrameMax;
    /**
     * @param {number} frameMax
     * @param {Iterable<Lane>} lanes
     * @returns {void}
     */
    reprice(frameMax, lanes) {
        if (frameMax === this.frameMax)
            return;
        this.frameMax = frameMax;
        this.wireBytes = 0;
        for (const { record: { pending } } of lanes)
            if (pending && !pending.http)
                this.wireBytes += callItemBytes(pending.args, frameMax);
    }
    wireCalls = 0;
    wireBytes = 0;
    unsent = 0;
    // A lane leaves this set on send and re-enters on retry or a new connection.
    candidates = (/**
     * @type {Set<Lane>}
     */
    (new Set()));
    pending = (/**
     * @type {Map<string, Set<Lane>>}
     */
    (new Map()));
    laneHttpKey = (/**
     * @type {WeakMap<Lane, string>}
     */
    (new WeakMap()));
    /**
     * @param {Lane} lane
     * @returns {void}
     */
    add(lane, record = lane.record) {
        const pending = record.pending;
        if (!pending)
            return;
        this.candidates.add(lane);
        if (!pending.http) {
            this.wireCalls++;
            this.wireBytes += callItemBytes(pending.args, this.frameMax);
            if (!pending.inflight)
                this.unsent++;
            return;
        }
        const key = httpKey(pending.want, pending.http);
        this.laneHttpKey.set(lane, key);
        let lanes = this.pending.get(key);
        if (!lanes)
            this.pending.set(key, lanes = new Set());
        lanes.add(lane);
    }
    /**
     * @param {Lane} lane
     * @returns {void}
     */
    remove(lane) {
        const pending = lane.record.pending;
        if (!pending)
            return;
        this.candidates.delete(lane);
        if (!pending.http) {
            this.wireCalls--;
            this.wireBytes -= callItemBytes(pending.args, this.frameMax);
            if (!pending.inflight)
                this.unsent--;
            return;
        }
        const key = this.laneHttpKey.get(lane) ?? httpKey(pending.want, pending.http);
        this.laneHttpKey.delete(lane);
        const lanes = (/**
         * @type {Set<Lane>}
         */
        (this.pending.get(key)));
        lanes.delete(lane);
        if (lanes.size === 0)
            this.pending.delete(key);
    }
    /**
     * @param {Lane} lane
     * @param {StreamRecord} record
     * @returns {void}
     */
    replace(lane, record) {
        if (lane.record.pending !== record.pending) {
            this.remove(lane);
            this.add(lane, record);
        }
        lane.record = record;
    }
    /**
     * @param {Want} want
     * @param {HttpRequest} request
     * @returns {Lane | undefined}
     */
    find(want, request) {
        return this.pending.get(httpKey(want, request))?.values().next().value;
    }
}
/**
 * @param {Iterable<Lane>} lanes
 * @param {Scope | undefined} scope
 * @returns {RecoveryIdentity[]}
 */
export function owedRecoveries(lanes, scope) {
    /**
     * @type {RecoveryIdentity[]}
     */
    const owed = [];
    if (!scope)
        return owed;
    for (const { record: { id, pending, retired } } of lanes) {
        if (id && pending && !retired) {
            owed.push({ scope, intent: intentBytes(pending.intent), position: { stream: id, p: pending.p } });
        }
    }
    return owed;
}
// A minted stream's storage name is its two u64 fields in hex. Parse it at
// lease acquisition; incoming Done rows already carry the two integers.
export class LeasedStreams {
    lanes = (/**
     * @type {Map<string | bigint, Lane>}
     */
    (new Map()));
    /**
     * @param {string} name
     * @returns {string | bigint}
     */
    key(name) { return name.startsWith('pending-') ? name : BigInt('0x' + name); }
    /**
     * @param {string} name
     * @returns {boolean}
     */
    has(name) { return this.lanes.has(this.key(name)); }
    /**
     * @param {string} name
     * @param {Lane} lane
     * @returns {void}
     */
    set(name, lane) { this.lanes.set(this.key(name), lane); }
    /**
     * @param {string} name
     * @returns {void}
     */
    delete(name) { this.lanes.delete(this.key(name)); }
    /**
     * @param {StreamId} id
     * @returns {Lane | undefined}
     */
    get(id) { return this.lanes.get((id.t << 64n) | id.n); }
}
// The lane whose in-flight WebSocket send this row answers.
/**
 * @param {LeasedStreams} lanes
 * @param {Done} row
 * @returns {Lane | undefined}
 */
export function owner(lanes, row) {
    const lane = lanes.get(row.stream);
    const pending = lane?.record.pending;
    if (pending?.inflight && !pending.http && pending.p === row.p)
        return lane;
}
// A new call at the stream's next position. It is untouched while only this installation has held its key.
export const pendingFor = (/**
 * @param {StreamRecord} record
 * @param {QueuedCall} call
 * @param {bigint} installation
 * @returns {Pending}
 */
(record, call, installation) => ({
    p: record.next, intent: call.intent, order: call.order, want: call.want, args: call.args, slot: call.binding?.slot ?? 0, inflight: false,
    untouched: record.minter === installation, remintsLeft: 1, ...(call.http && { http: call.http }),
}));
/**
 * @param {Completion} arg0
 * @returns {StreamRecord}
 */
export function settledRecord({ lane, advance, retire }) {
    const { id, caller, pending, next, retired, minter, sent } = lane.record, p = (/**
     * @type {Pending}
     */
    (pending)).p;
    return { ...(id && { id }), caller, minter, sent, next: advance && p !== maxU64 ? p + 1n : next,
        retired: retired || !!retire || (advance && p === maxU64) };
}
// Only the head's admission gives these. A lane call is compute or granted, which the session never
// admits (RUNNER-SPEC §1.3 "Positions"), so a peer that sends one breaks the protocol.
/**
 * @type {ReadonlySet<string>}
 */
const headRefusals = new Set(['RequestMismatch', 'HistoryUnavailable', 'StreamFuture']);
// LocalStart IDs are u64. A memory-only StreamStart uses its own disjoint key until the first reply.
export const transientKey = (/**
 * @param {StreamId} stream
 */
(stream) => ~((stream.t << 64n) | stream.n));
/**
 * @param {LeasedStreams} lanes
 * @param {ReadonlyMap<bigint, QueuedCall>} local
 * @param {readonly Done[]} done
 * @param {readonly LocalDone[]} replies
 * @returns {ReadonlyMap<bigint, number> | undefined}
 */
export function inspectOutcomes(lanes, local, done, replies) {
    const order = (/**
     * @type {Map<bigint, number>}
     */
    (new Map()));
    try {
        for (const [index, row] of done.entries()) {
            const lane = owner(lanes, row);
            if (!lane) {
                const call = row.p === 0n && local.get(transientKey(row.stream));
                if (call) {
                    order.set(call.intent, index);
                    if (row.outcome.tag === 'Returned')
                        call.validate?.(row.outcome.value);
                }
                continue;
            }
            if ((row.outcome.tag === 'InDoubt' && lane.binding?.kind !== 'granted') || (row.outcome.tag === 'Refused' && headRefusals.has(row.outcome.value.tag)))
                return;
            order.set(lane.call?.intent ?? (/**
             * @type {Pending}
             */
            (lane.record.pending)).intent, index);
            if (row.outcome.tag === 'Returned')
                lane.call?.validate?.(row.outcome.value);
        }
        for (const [index, { id, outcome }] of replies.entries()) {
            const call = local.get(id);
            if (!call)
                continue;
            order.set(call.intent, done.length + index);
            if (outcome.tag === 'Returned')
                call.validate?.(outcome.value);
        }
        return order;
    }
    catch {
        return;
    }
}
/**
 * @param {LeasedStreams} lanes
 * @param {readonly Done[]} rows
 * @param {bigint} deliveryVersion
 * @param {Set<Lane>} seen
 * @param {Completion[]} complete
 * @param {boolean} validate
 * @returns {void}
 */
export function collectAnswers(lanes, rows, deliveryVersion, seen, complete, validate) {
    for (const row of rows) {
        const lane = owner(lanes, row);
        if (!lane)
            continue;
        const { outcome } = row;
        if (validate && outcome.tag === 'Returned')
            lane.call?.validate?.(outcome.value);
        if (!seen.has(lane) && (outcome.tag === 'Returned' || outcome.tag === 'Failed'
            || (outcome.tag === 'InDoubt' && lane.binding?.kind === 'granted'))) {
            seen.add(lane);
            complete.push({ lane, outcome, deliveryVersion, advance: false });
        }
    }
}
// The Place's keyed time: its last sample, advanced by the local clock since.
export class KeyedTime {
    clock;
    at = 0n;
    retention = 0n;
    atClock = 0;
    /**
     * @param {Clock} clock
     */
    constructor(clock) {
        this.clock = clock;
    }
    /**
     * @param {bigint} at
     * @returns {void}
     */
    sample(at, retention = this.retention) {
        this.at = at;
        this.atClock = this.clock.now();
        this.retention = retention;
    }
    /**
     * @returns {bigint}
     */
    now() {
        const at = this.at + BigInt(Math.max(0, Math.floor(this.clock.now() - this.atClock)));
        return at > maxU64 ? maxU64 : at;
    }
}
/**
 * @param {bigint} t
 * @returns {StreamId}
 */
export function mintStream(t) {
    return { t, n: crypto.getRandomValues(new BigUint64Array(1))[0] };
}
