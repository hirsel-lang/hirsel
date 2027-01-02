import { Fifo, KeyTable } from './fifo.js';
/**
 * @import {FindWant} from './bindings.js'
 */
import { copyWant, indexWants } from './bindings.js';
/**
 * @import {StorePosition, StreamId, Want, WindowWant} from './protocol/frame.js'
 */
/**
 * @import {Option} from './protocol/codec.js'
 */
/**
 * @import {Budget, Capability, Completion, DriverRequest, EndReason, IntentPhase, Open, PendingIntent, Publication, PullResult, RecoveryIdentity, Scope, StepEffect, StepInput, StepOutput, StreamState} from './protocol/step.js'
 */
/**
 * @import {Action, Event, Phase, StepContext} from './state.js'
 */
import { initialPhase, transition } from './state.js';
export { Frame } from './protocol/frame.js';
export { Fate, HostCommand, Publication, PullResult, StepEffect, StepInput, StepOutput, clientContractDigest } from './protocol/step.js';
const none = (/**
 * @type {const}
 */
({ tag: 'None' }));
const some = (/**
 * @template T
 * @param {T} value
 * @returns {Option<T>}
 */
(value) => ({ tag: 'Some', value }));
/**
 * @type {IntentPhase}
 */
const queuedPhase = { tag: 'Queued' };
/**
 * @type {IntentPhase}
 */
const preparingPhase = { tag: 'Preparing' };
/**
 * @type {IntentPhase}
 */
const sentPhase = { tag: 'Sent', value: 0n };
const deferredIntent = new Uint8Array(0);
const maxU64 = 0xffffffffffffffffn;
const add = (/**
 * @param {Budget} a
 * @param {Budget} b
 */
(a, b) => ({ bytes: a.bytes + b.bytes, work: a.work + b.work }));
const subtract = (/**
 * @param {Budget} a
 * @param {Budget} b
 */
(a, b) => ({ bytes: a.bytes - b.bytes, work: a.work - b.work }));
const fits = (/**
 * @param {Budget} required
 * @param {Budget} cap
 */
(required, cap) => required.bytes <= cap.bytes && required.work <= cap.work);
const valid = (/**
 * @param {Budget} budget
 */
(budget) => budget.bytes >= 0n && budget.bytes <= maxU64 && budget.work >= 0n && budget.work <= maxU64);
/**
 * @param {bigint} intent
 * @returns {Uint8Array}
 */
function encodeIntentId(intent) {
    const bytes = new Uint8Array(16), view = new DataView(bytes.buffer);
    view.setBigUint64(0, intent >> 64n);
    view.setBigUint64(8, intent & maxU64);
    return bytes;
}
/**
 * @typedef {{ slotIndex?: number; readonly unit: Publication; readonly cost: Budget; readonly fates?: readonly {intent: bigint}[] }} Head
 */
/**
 * @typedef {{ readonly request: DriverRequest; readonly epoch: number }} Operation
 */
/**
 * @typedef {bigint | string} IntentKey
 */
/**
 * @typedef {PendingIntent & {sentPosition?: bigint; directSlot?: number}} PendingRow
 */
const retained = (/**
 * @param {PendingIntent} row
 */
(row) => row.phase.tag === 'Retained');
const slotBits = 6;
class PendingTable {
    // Live IDs advance by one. Keep a window of them in direct slots, with
    // the full ID alongside each row. Wraparound, gaps and long-lived retained
    // calls can collide, so an occupied slot spills to the general table.
    keys = (/**
     * @type {(bigint | undefined)[]}
     */
    (new Array(1 << slotBits)));
    slots = (/**
     * @type {(PendingRow | undefined)[]}
     */
    (new Array(1 << slotBits)));
    /**
     * @type {(IntentKey) | undefined}
     */
    singleKey;
    /**
     * @type {(PendingRow) | undefined}
     */
    singleRow;
    count = 0;
    rows = (/**
     * @type {KeyTable<PendingRow>}
     */
    (new KeyTable()));
    /**
     * @returns {number}
     */
    get size() { return this.singleRow ? 1 : this.count + this.rows.size; }
    /**
     * @returns {Array<readonly [IntentKey, PendingRow]>}
     */
    snapshotEntries() {
        if (this.singleRow)
            return [[(/**
                     * @type {IntentKey}
                     */
                    (this.singleKey)), this.singleRow]];
        const out = this.rows.snapshotEntries();
        for (let i = 0; i < this.keys.length; i++) {
            const key = this.keys[i];
            if (key !== undefined)
                out.push([key, (/**
                     * @type {PendingRow}
                     */
                    (this.slots[i]))]);
        }
        return out;
    }
    /**
     * @param {IntentKey} key
     * @returns {PendingRow | undefined}
     */
    get(key) {
        if (this.singleRow)
            return this.singleKey === key ? this.singleRow : undefined;
        if (this.count && typeof key === 'bigint') {
            const i = Number(BigInt.asUintN(slotBits, key));
            if (this.keys[i] === key)
                return this.slots[i];
        }
        return this.rows.get(key);
    }
    /**
     * @param {IntentKey} key
     * @param {PendingRow} row
     * @returns {void}
     */
    add(key, row) {
        if (this.singleRow) {
            this.insert((/**
             * @type {IntentKey}
             */
            (this.singleKey)), this.singleRow);
            this.singleKey = this.singleRow = undefined;
        }
        else if (this.count === 0 && this.rows.size === 0) {
            this.singleKey = key;
            this.singleRow = row;
            row.directSlot = -1;
            return;
        }
        this.insert(key, row);
    }
    /**
     * @param {bigint} key
     * @param {PendingRow} row
     * @param {number} slot
     * @returns {void}
     */
    addDirect(key, row, slot) {
        if (this.singleRow) {
            const prev = this.singleRow;
            const prevKey = (/**
             * @type {IntentKey}
             */
            (this.singleKey));
            this.singleKey = this.singleRow = undefined;
            prev.directSlot = undefined;
            this.insert(prevKey, prev);
        }
        else if (this.count === 0 && this.rows.size === 0) {
            this.singleKey = key;
            this.singleRow = row;
            row.directSlot = -1;
            return;
        }
        if (this.keys[slot] === undefined) {
            this.keys[slot] = key;
            this.slots[slot] = row;
            row.directSlot = slot;
            this.count++;
            return;
        }
        this.rows.set(key, row);
    }
    /**
     * @param {bigint} key
     * @param {number} slot
     * @returns {boolean}
     */
    hasDirect(key, slot) {
        if (this.singleRow)
            return this.singleKey === key;
        if (this.count && this.keys[slot] === key)
            return true;
        return this.rows.size !== 0 && this.rows.has(key);
    }
    /**
     * @param {IntentKey} key
     * @param {PendingRow} row
     * @returns {void}
     */
    insert(key, row) {
        // Keep restored rows in insertion order even when their orders tie.
        if (row.intent === deferredIntent && typeof key === 'bigint') {
            const i = Number(BigInt.asUintN(slotBits, key));
            if (this.keys[i] === undefined) {
                this.keys[i] = key;
                this.slots[i] = row;
                row.directSlot = i;
                this.count++;
                return;
            }
        }
        row.directSlot = undefined;
        this.rows.set(key, row);
    }
    /**
     * @param {IntentKey} key
     * @returns {PendingRow | undefined}
     */
    remove(key, keepRetained = false) {
        if (this.singleRow) {
            const row = this.singleRow;
            if (this.singleKey !== key || (keepRetained && row.phase.tag === 'Retained'))
                return;
            this.singleKey = this.singleRow = undefined;
            row.directSlot = undefined;
            return row;
        }
        if (this.count && typeof key === 'bigint') {
            const i = Number(BigInt.asUintN(slotBits, key));
            if (this.keys[i] === key) {
                const row = (/**
                 * @type {PendingRow}
                 */
                (this.slots[i]));
                if (keepRetained && row.phase.tag === 'Retained')
                    return;
                this.keys[i] = this.slots[i] = undefined;
                row.directSlot = undefined;
                this.count--;
                return row;
            }
        }
        return this.rows.take(key, keepRetained ? retained : undefined);
    }
    /**
     * @param {bigint} key
     * @param {PendingRow} [row]
     * @returns {PendingRow | undefined}
     */
    removeDirect(key, row) {
        if (this.singleRow) {
            const current = this.singleRow;
            if (this.singleKey !== key || current.phase.tag === 'Retained')
                return;
            this.singleKey = this.singleRow = undefined;
            current.directSlot = undefined;
            return current;
        }
        const i = row?.directSlot;
        if (i !== undefined && i >= 0 && this.keys[i] === key) {
            const current = (/**
             * @type {PendingRow}
             */
            (this.slots[i]));
            if (current.phase.tag === 'Retained')
                return;
            this.keys[i] = this.slots[i] = undefined;
            current.directSlot = undefined;
            this.count--;
            return current;
        }
        return this.remove(key, true);
    }
    /**
     * @returns {void}
     */
    clear() {
        if (this.singleRow)
            this.singleRow.directSlot = undefined;
        this.singleKey = this.singleRow = undefined;
        for (let i = 0; i < this.slots.length; i++) {
            const row = this.slots[i];
            if (row)
                row.directSlot = undefined;
            this.keys[i] = this.slots[i] = undefined;
        }
        this.count = 0;
        this.rows.clear();
    }
}
// Count is bounded by the pending table. Restores can exceed today's byte
// limit, so promote the sum before it loses integer precision.
class StoredUsage {
    count = 0;
    /**
     * @type {number | bigint}
     */
    size = 0;
    /**
     * @returns {bigint}
     */
    get work() { return BigInt(this.count); }
    /**
     * @returns {bigint}
     */
    get bytes() { return BigInt(this.size); }
    /**
     * @param {number} length
     * @param {Budget} [bounds]
     * @returns {boolean}
     */
    admit(length, bounds) {
        const next = typeof this.size === 'number' && this.size <= Number.MAX_SAFE_INTEGER - length
            ? this.size + length : this.bytes + BigInt(length);
        if (bounds && (next > bounds.bytes || this.count + 1 > bounds.work))
            return false;
        this.size = next;
        this.count++;
        return true;
    }
    /**
     * @param {number} length
     * @returns {void}
     */
    remove(length) {
        this.size = typeof this.size === 'number' ? this.size - length : this.size - BigInt(length);
        this.count--;
    }
}
/**
 * @typedef {{ readonly bindings: StepContext; readonly identity: Pick<Scope, 'place' | 'history'>; readonly capabilities: readonly Capability['tag'][]; phase: Phase; positionDomain?: Omit<StorePosition, 'version'>; bookmark?: StorePosition; readonly queue: Fifo<Head>; readonly held: Map<bigint, Budget>; charged: Budget; page: bigint; operation: bigint; readonly operations: Map<bigint, Operation>; attempt?: bigint; lease?: bigint; scope?: Scope; streams: readonly StreamState[]; open?: Open; ended: boolean; order: bigint; readonly wants: Want[]; readonly findWant: FindWant; demand: WindowWant; readonly handles: Map<number, {id?: number; slot: number; args: Uint8Array}>; nextWire: number; readonly pending: PendingTable; pendingBytes: bigint; stored: StoredUsage; readonly bounds: Budget; latest?: StreamId }} KernelState
 */
/**
 * @type {Budget}
 */
export const defaultQueueBounds = { bytes: 8388608n, work: 1024n };
/**
 * @param {StepContext} bindings
 * @param {readonly Capability['tag'][]} capabilities
 * @param {Want[]} [wants]
 * @param {Pick<Scope, 'place' | 'history'>} [identity]
 * @param {Budget} [bounds]
 * @returns {KernelState}
 */
export function initialState(bindings, capabilities, wants = [], identity = { place: new Uint8Array(), history: new Uint8Array() }, bounds = defaultQueueBounds) {
    return { bindings, identity, capabilities, phase: initialPhase, queue: (/**
         * @type {Fifo<Head>}
         */
        (new Fifo())), held: new Map(), charged: { bytes: 0n, work: 0n },
        page: 0n, operation: 0n, operations: new Map(), ended: false,
        order: 0n, wants, findWant: indexWants(wants), demand: { calls: 0, byte_count: 0n, head_bytes: 0 },
        handles: new Map(), nextWire: 0, pending: new PendingTable(), pendingBytes: 0n, stored: new StoredUsage(), bounds, streams: [] };
}
/**
 * @typedef {| StepInput
  | {tag: 'Phase'; event: Event}
  | {tag: 'Request'; request: DriverRequest}
  | {tag: 'Demand'; value: WindowWant}
  | {tag: 'RetireInstances'}
  | {tag: 'IntentPhases'; updates: readonly {intent: bigint; phase: IntentPhase}[]}
  | {tag: 'Restore'; intent: PendingIntent}
  // Intents that leave `pending` with no Fate: withdrawn before dispatch, or every intent when
  // the session's Caller changes.
  | {tag: 'Forget'; intents?: readonly bigint[]}
  | {tag: 'Offer'; unit: Publication; fates?: readonly {intent: bigint}[]; frame?: Frame; owed?: RecoveryIdentity[]}
  | {tag: 'Overflow'; required: Budget; owed?: RecoveryIdentity[]}} KernelEvent
 */
/**
 * @typedef {(Action & {readonly effect?: StepEffect}) | {tag: 'ReadWelcomeClock'; effect: StepEffect}} SessionAction
 */
/**
 * @typedef {StepOutput & { readonly state: KernelState; readonly actions: readonly SessionAction[]; readonly completed?: Completion }} Transition
 */
/**
 * @param {KernelState} state
 * @param {readonly SessionAction[]} [actions]
 * @param {StepEffect[]} [effects]
 * @param {Option<PullResult>} [pull]
 * @param {Option<EndReason>} [refusal]
 * @param {Completion} [completed]
 * @returns {Transition}
 */
function result(state, actions = [], effects = [], pull = none, refusal = none, completed) {
    return { state, actions, effects, pull, refusal, completed };
}
/**
 * @param {KernelState} state
 * @param {Event} event
 * @returns {Transition}
 */
function advance(state, event) {
    const { phase, actions } = transition(state.phase, event, state.bindings);
    if (phase.epoch !== state.phase.epoch) {
        state.operations.clear();
        state.attempt = undefined;
        state.positionDomain = undefined;
    }
    state.phase = phase;
    if (event.tag === 'PublishedVersion' && event.epoch === phase.epoch && phase.tag === 'Ready' && state.positionDomain)
        state.bookmark = { ...state.positionDomain, version: event.version };
    if (!actions.length)
        return result(state);
    /**
     * @type {StepEffect[]}
     */
    const effects = [];
    /**
     * @type {SessionAction[]}
     */
    const planned = [];
    for (const action of actions) {
        /**
         * @type {DriverRequest | undefined}
         */
        let request;
        switch (action.tag) {
            case 'OpenSocket':
                request = { tag: 'Connect' };
                break;
            case 'CloseSocket':
                request = { tag: 'Hangup' };
                break;
            case 'ClearSubscriptions':
                retireInstances(state);
                break;
            case 'RefreshCredential':
                request = { tag: 'Credential' };
                break;
            case 'BindWelcome': {
                const [, , , , , , , , , , store, branch] = action.frame.values;
                state.positionDomain = { store, branch };
                request = { tag: 'Storage', value: { tag: 'Acquire', value: { ...state.identity, principal: action.frame.values[0] } } };
                break;
            }
            case 'SendHello': {
                request = { tag: 'Send', value: { tag: 'Hello', values: [state.wants, state.demand,
                            state.bookmark ? some(state.bookmark) : none, state.open ? recordOffer(state.open) : 0] } };
                break;
            }
        }
        if (action.tag === 'BecomeReady' && state.latest)
            request = { tag: 'Send', value: { tag: 'Latest', value: state.latest } };
        if (request) {
            const next = issue(state, request);
            effects.push(...next.effects);
            planned.push({ ...action, effect: next.effects[0] });
        }
        else {
            planned.push(action);
        }
    }
    return result(state, planned, effects);
}
/**
 * @param {KernelState} state
 * @param {DriverRequest} request
 * @returns {Transition}
 */
function issue(state, request) {
    if (state.operation === maxU64)
        throw new RangeError('Driver operation IDs exhausted');
    const operation = ++state.operation;
    state.operations.set(operation, { request, epoch: state.phase.epoch });
    if (request.tag === 'Connect')
        state.attempt = operation;
    if (request.tag === 'Hangup')
        state.attempt = undefined;
    return result(state, [], [{ operation, request }]);
}
/**
 * @param {KernelState} state
 * @param {bigint} operation
 * @param {Completion} completed
 * @returns {Transition}
 */
function finish(state, operation, completed) {
    const pending = state.operations.get(operation);
    if (!pending || pending.epoch !== state.phase.epoch)
        return result(state);
    const { request, epoch } = pending;
    if (request.tag === 'Credential' && completed.tag !== 'Credential' && completed.tag !== 'Failed')
        return result(state);
    if (request.tag === 'Clock' && completed.tag !== 'Time' && completed.tag !== 'Failed')
        return result(state);
    if (request.tag === 'Storage' && request.value.tag === 'Acquire' &&
        completed.tag !== 'Acquired' && completed.tag !== 'Fenced' && completed.tag !== 'Failed')
        return result(state);
    if (request.tag !== 'Clock' && request.tag !== 'Credential' &&
        !(request.tag === 'Storage' && request.value.tag === 'Acquire') &&
        completed.tag !== 'Done' && completed.tag !== 'Fenced' && completed.tag !== 'Failed')
        return result(state);
    state.operations.delete(operation);
    if (request.tag === 'Storage') {
        if (request.value.tag === 'Acquire' && completed.tag === 'Acquired') {
            state.lease = completed.values[0];
            state.scope = request.value.value;
            state.streams = completed.values[1].streams;
        }
        else if (completed.tag === 'Done') {
            const storage = request.value;
            if (storage.tag === 'Persist' && storage.value.lease === state.lease)
                state.streams = storage.value.streams;
            if (storage.tag === 'Settle' && storage.values[0].lease === state.lease)
                state.streams = storage.values[0].streams;
            if (storage.tag === 'Release' && storage.value === state.lease) {
                state.lease = undefined;
                state.streams = [];
            }
        }
    }
    if (request.tag === 'Storage' && request.value.tag === 'Acquire' && state.phase.tag === 'Binding') {
        if (completed.tag === 'Acquired') {
            const next = issue(state, { tag: 'Clock' });
            return result(next.state, [{ tag: 'ReadWelcomeClock', effect: next.effects[0] }], next.effects);
        }
        return advance(state, { tag: 'Stop', state: completed.tag === 'Fenced' ? 'Fenced' : 'StorageUnavailable',
            outcome: 'LocallyUnknown' });
    }
    if (request.tag === 'Clock' && state.phase.tag === 'Binding' && completed.tag === 'Time') {
        return advance(state, { tag: 'WelcomeBound', epoch, at: Number(completed.value) });
    }
    if (request.tag === 'Connect') {
        /**
         * @type {Event}
         */
        const event = completed.tag === 'Done' ? { tag: 'SocketOpen', epoch } : { tag: 'SocketLost', epoch, code: 1006 };
        return advance(state, event);
    }
    if (request.tag === 'Credential') {
        const bytes = completed.tag === 'Credential' && completed.value.tag === 'Some' ? completed.value.value : undefined;
        return advance(state, { tag: 'CredentialResult', epoch, bytes });
    }
    return result(state, [], [], none, none, completed);
}
const HEX = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, '0'));
const utf8LenEncoder = new TextEncoder();
/**
 * @param {string} s
 * @returns {number}
 */
function utf8ByteLength(s) {
    let bytes = 0;
    for (let i = 0; i < s.length; i++) {
        const code = s.charCodeAt(i);
        if (code < 0x80)
            bytes += 1;
        else if (code < 0x800)
            bytes += 2;
        else if (code >= 0xd800 && code <= 0xdbff && i + 1 < s.length) {
            const low = s.charCodeAt(i + 1);
            if (low >= 0xdc00 && low <= 0xdfff) {
                bytes += 4;
                i++;
            }
            else
                return utf8LenEncoder.encode(s).byteLength;
        }
        else if (code >= 0xd800 && code <= 0xdfff) {
            return utf8LenEncoder.encode(s).byteLength;
        }
        else {
            bytes += 3;
        }
    }
    return bytes;
}
/**
 * @param {import('./protocol/frame.js').Outcome} outcome
 * @returns {number}
 */
function outcomeCostBytes(outcome) {
    switch (outcome.tag) {
        case 'Returned': return 8 + outcome.value.byteLength;
        case 'Abandoned':
        case 'InDoubt': return 4;
        case 'Failed': {
            const fault = outcome.value;
            switch (fault.tag) {
                case 'Raised': return 12;
                case 'OutOfBytes':
                case 'ReplyMax': return 24;
                case 'OutOfTime': return 16;
                case 'Gone': return 8;
                case 'Conflict': return 12 + utf8ByteLength(fault.value);
            }
        }
        case 'Refused': {
            const r = outcome.value;
            switch (r.tag) {
                case 'NoEntry':
                case 'Overloaded':
                case 'Deadline':
                case 'NotAllowed':
                case 'RequestMismatch':
                case 'HistoryUnavailable': return 8;
                case 'Malformed': return 20;
                case 'Budget': return 24;
                case 'StreamFuture': return 16;
                case 'Behind': return 36;
                case 'RoomMembershipQuota': return 12;
            }
        }
    }
}
/**
 * @param {readonly import('./protocol/frame.js').Row[]} rows
 * @returns {number}
 */
function rowsCostBytes(rows) {
    let bytes = 4;
    for (let i = 0; i < rows.length; i++) {
        const row = (/**
         * @type {import("./protocol/codec.js").Row}
         */
        (rows[i]));
        bytes += 10 + row.key.byteLength + (row.value.tag === 'Some' ? 4 + row.value.value.byteLength : 0);
    }
    return bytes;
}
/**
 * @param {readonly import('./protocol/frame.js').SlotCover[]} covers
 * @returns {number}
 */
function coversCostBytes(covers) {
    let bytes = 4;
    for (let i = 0; i < covers.length; i++) {
        const cover = (/**
         * @type {import("./protocol/codec.js").SlotCover}
         */
        (covers[i])).cover;
        bytes += 6; // u16 slot + u32 Coverage tag
        if (cover.tag === 'Covered') {
            const [spans, tail] = cover.values;
            bytes += 8 + (tail.tag === 'Some' ? 8 : 0); // list len + Option<u64> tag + optional u64
            for (let j = 0; j < spans.length; j++) {
                const span = (/**
                 * @type {import("./protocol/codec.js").KeySpan}
                 */
                (spans[j]));
                bytes += 8
                    + (span.lo.tag === 'Some' ? 4 + span.lo.value.byteLength : 0)
                    + (span.hi.tag === 'Some' ? 4 + span.hi.value.byteLength : 0);
            }
        }
    }
    return bytes;
}
/**
 * @param {import('./protocol/frame.js').RoomUpdate} u
 * @returns {number}
 */
function roomUpdateCostBytes(u) {
    let bytes = 49; // incarnation(16) + revision(8) + snapshot(1) + 4 list lens(16) + gap(4) + lost(4)
    for (let i = 0; i < u.joined.length; i++)
        bytes += 9 + (/**
         * @type {[number, import("./protocol/codec.js").Caller]}
         */
        (u.joined[i]))[1].subject.byteLength;
    for (let i = 0; i < u.states.length; i++) {
        const state = (/**
         * @type {[number, Option<Uint8Array<ArrayBufferLike>>]}
         */
        (u.states[i]))[1];
        bytes += 8 + (state.tag === 'Some' ? 4 + state.value.byteLength : 0);
    }
    for (let i = 0; i < u.msgs.length; i++)
        bytes += 9 + (/**
         * @type {[number, boolean, Uint8Array<ArrayBufferLike>]}
         */
        (u.msgs[i]))[2].byteLength;
    bytes += u.left.length * 4;
    return bytes;
}
/**
 * @param {Frame} frame
 * @returns {number}
 */
function frameCostBytes(frame) {
    switch (frame.tag) {
        case 'Batch': {
            const [, , , groups, done, local, ordered, credit, round] = frame.values;
            let bytes = 48 + (credit.tag === 'Some' ? 28 : 0);
            for (let i = 0; i < groups.length; i++) {
                const group = (/**
                 * @type {import("./protocol/codec.js").Group}
                 */
                (groups[i]));
                if (group.tag === 'Complete') {
                    bytes += 12 + group.values[1].byteLength + rowsCostBytes(group.values[2]) + coversCostBytes(group.values[3]);
                }
                else {
                    const [, value, rows, events, covers] = group.values;
                    bytes += 16 + (value.tag === 'Some' ? 4 + value.value.byteLength : 0) + rowsCostBytes(rows) + coversCostBytes(covers);
                    for (let j = 0; j < events.length; j++)
                        bytes += 8 + (/**
                         * @type {import("./protocol/codec.js").GroupEvent}
                         */
                        (events[j])).payload.byteLength;
                }
            }
            for (let i = 0; i < done.length; i++)
                bytes += 24 + outcomeCostBytes((/**
                 * @type {import("./protocol/codec.js").Done}
                 */
                (done[i])).outcome);
            for (let i = 0; i < local.length; i++)
                bytes += 8 + outcomeCostBytes((/**
                 * @type {import("./protocol/codec.js").LocalDone}
                 */
                (local[i])).outcome);
            for (let i = 0; i < ordered.length; i++) {
                const res = (/**
                 * @type {import("./protocol/codec.js").QueueReply}
                 */
                (ordered[i])).result;
                bytes += 36 + (res.tag === 'Settled' ? 8 : outcomeCostBytes(res.value));
            }
            if (round.tag === 'Some') {
                const { advances, due } = round.value;
                bytes += 8 + due.length * 4;
                for (let i = 0; i < advances.length; i++)
                    bytes += (/**
                     * @type {[bigint, Option<bigint>]}
                     */
                    (advances[i]))[1].tag === 'Some' ? 20 : 12;
            }
            return bytes;
        }
        case 'Reset': {
            const [, , , done, local, ordered] = frame.values;
            let bytes = 36;
            for (let i = 0; i < done.length; i++)
                bytes += 24 + outcomeCostBytes((/**
                 * @type {import("./protocol/codec.js").Done}
                 */
                (done[i])).outcome);
            for (let i = 0; i < local.length; i++)
                bytes += 8 + outcomeCostBytes((/**
                 * @type {import("./protocol/codec.js").LocalDone}
                 */
                (local[i])).outcome);
            for (let i = 0; i < ordered.length; i++) {
                const res = (/**
                 * @type {import("./protocol/codec.js").QueueReply}
                 */
                (ordered[i])).result;
                bytes += 36 + (res.tag === 'Settled' ? 8 : outcomeCostBytes(res.value));
            }
            return bytes;
        }
        case 'Live': {
            let bytes = 8;
            for (let i = 0; i < frame.value.length; i++) {
                const part = (/**
                 * @type {import("./protocol/codec.js").Part}
                 */
                (frame.value[i]));
                if (part.tag === 'Waiting')
                    bytes += 12;
                else if (part.tag === 'Complete')
                    bytes += 12 + (part.values[1].tag === 'Some' ? 4 : 0) + roomUpdateCostBytes(part.values[2]);
                else
                    bytes += 8 + roomUpdateCostBytes(part.values[1]);
            }
            return bytes;
        }
        case 'Ended': return 8 + outcomeCostBytes(frame.values[1]);
        case 'Welcome': return 125 + frame.values[0].subject.byteLength + frame.values[5].byteLength + utf8ByteLength(frame.values[6]);
        case 'Placed': {
            const entry = frame.value;
            return entry.tag === 'Gone' ? 8 : entry.tag === 'Ready' ? 12 : 16 + entry.values[1].byteLength;
        }
        case 'Credit': return 40;
        case 'WindowRefused': return 20;
        case 'SubjectTooLong': return 20;
        case 'SendCredit':
        case 'Ping':
        case 'Pong':
        case 'Revoked': return 12;
        case 'Latest': return 20;
        case 'LatestPosition': {
            const pos = frame.values[1];
            return 24 + (pos.tag === 'Some' ? 12 + pos.value[1].byteLength : 0);
        }
        case 'RefusedOpen': {
            const r = frame.value;
            switch (r.tag) {
                case 'NoEntry':
                case 'Overloaded':
                case 'Deadline':
                case 'NotAllowed':
                case 'RequestMismatch':
                case 'HistoryUnavailable': return 8;
                case 'Malformed': return 20;
                case 'Budget': return 24;
                case 'StreamFuture': return 16;
                case 'Behind': return 36;
                case 'RoomMembershipQuota': return 12;
            }
        }
        case 'QueueReady': {
            const s = frame.values[2];
            switch (s.tag) {
                case 'Owned': return 48 + (s.values[1].tag === 'Some' ? 8 : 0) + (s.values[2].tag === 'Some' ? 8 : 0);
                case 'OwnershipLost':
                case 'HistoryMissing':
                case 'InvalidCursor':
                case 'QueueFull': return 32;
                case 'TooEarly': return 40;
                case 'QueueCapacity': return 56;
            }
        }
        case 'Piece': return 24 + frame.values[3].byteLength;
        case 'CallPiece': return 20 + frame.values[2].byteLength;
        case 'Hello': {
            const [wants, , bookmark] = frame.values;
            let bytes = 32 + (bookmark.tag === 'Some' ? 28 : 0);
            for (let i = 0; i < wants.length; i++) {
                const w = (/**
                 * @type {Want}
                 */
                (wants[i]));
                bytes += 24 + w.identity.byteLength + (w.recovery.tag === 'Some' ? 4 : 0);
            }
            return bytes;
        }
        case 'Call': {
            const [starts, cursors] = frame.values;
            let bytes = 12 + cursors.length * 24;
            for (let i = 0; i < starts.length; i++) {
                const start = (/**
                 * @type {import("./protocol/codec.js").CallStart}
                 */
                (starts[i]));
                if (start.tag === 'StreamStart') {
                    const item = start.values[1];
                    bytes += 48 + item.arg.byteLength + (item.trace.tag === 'Some' ? 25 : 0);
                }
                else if (start.tag === 'LocalStart') {
                    const item = start.values[1];
                    bytes += 32 + item.arg.byteLength + (item.trace.tag === 'Some' ? 25 : 0);
                }
                else {
                    const item = start.values[1];
                    bytes += 52 + item.key.byteLength + item.arg.byteLength + (item.trace.tag === 'Some' ? 25 : 0);
                }
            }
            return bytes;
        }
        case 'Subscribe': {
            const [, , arg, bookmark, freshness, trace] = frame.values;
            return 28 + arg.byteLength
                + (bookmark.tag === 'Some' ? 4 + bookmark.value.byteLength : 0)
                + (freshness.tag === 'Some' ? 4 + (freshness.value.tag === 'AtLeast' ? 28 : freshness.value.tag === 'BoundedStale' ? 8 : 0) : 0)
                + (trace.tag === 'Some' ? 25 : 0);
        }
        case 'Unsubscribe': return 8;
        case 'Set': return 12 + (frame.values[1].tag === 'Some' ? 4 + frame.values[1].value.byteLength : 0);
        case 'Send': return 16 + (frame.values[1].tag === 'Some' ? 4 : 0) + frame.values[2].byteLength;
        case 'Window': return 48 + frame.values[4].length * 24;
        case 'QueueResume': {
            const q = frame.value;
            return 93 + (q.settled.tag === 'Some' ? 8 : 0) + (q.allocated.tag === 'Some' ? 8 : 0) + q.pending.length * 16;
        }
    }
}
/**
 * @param {Frame} frame
 * @returns {number}
 */
function frameCostWork(frame) {
    if (frame.tag === 'Batch') {
        const [, , , groups, done, local, ordered] = frame.values;
        let work = done.length + local.length + ordered.length;
        for (let i = 0; i < groups.length; i++) {
            const group = groups[i];
            work += 1 + group.values[2].length;
            if (group.tag === 'Delta')
                work += group.values[3].length;
        }
        return work;
    }
    if (frame.tag === 'Reset')
        return frame.values[3].length + frame.values[4].length + frame.values[5].length;
    if (frame.tag === 'Live') {
        let work = 0;
        for (let i = 0; i < frame.value.length; i++) {
            const part = frame.value[i];
            if (part.tag === 'Waiting') {
                work += 1;
                continue;
            }
            const update = part.tag === 'Complete' ? part.values[2] : part.values[1];
            work += 1 + update.joined.length + update.states.length + update.msgs.length + update.left.length;
        }
        return work;
    }
    return 0;
}
// Runner refuses a `socket.max_frame` below this, so every Piece but the last carries at least
// `pieceFrameFloor - pieceHeader` record bytes.
const pieceFrameFloor = 41248n;
const pieceHeader = 24n;
/** The largest Batch carrying a Complete a connection offers in its Hello: the largest record
 * whose frames, sent back to back, fit the receiver's room. A record past the frame floor may
 * arrive as Pieces, each adding its header. */
/**
 * @param {Open} arg0
 * @returns {number}
 */
export function recordOffer({ hard, reserve }) {
    const room = hard.bytes - reserve.bytes;
    let offer = room;
    if (room > pieceFrameFloor) {
        const full = room / pieceFrameFloor;
        offer = pieceFrameFloor;
        if (full * (pieceFrameFloor - pieceHeader) > offer)
            offer = full * (pieceFrameFloor - pieceHeader);
        if (room - pieceHeader * (full + 1n) > offer)
            offer = room - pieceHeader * (full + 1n);
    }
    return Number(offer < 0xffffffffn ? offer : 0xffffffffn);
}
/**
 * @param {Frame} frame
 * @returns {Budget}
 */
export function frameCost(frame) {
    return { bytes: BigInt(frameCostBytes(frame)), work: BigInt(frameCostWork(frame)) };
}
/**
 * @param {KernelState} state
 * @param {Frame} frame
 * @returns {boolean}
 */
export function frameFits(state, frame) {
    if (!state.open || state.ended)
        return false;
    const { hard, reserve } = state.open;
    return BigInt(frameCostBytes(frame)) <= hard.bytes - reserve.bytes &&
        BigInt(frameCostWork(frame)) <= hard.work - reserve.work;
}
/**
 * @param {KernelState} state
 * @param {Frame} frame
 * @returns {number}
 */
export function frameFitCost(state, frame) {
    if (!state.open || state.ended)
        return -1;
    const { hard, reserve } = state.open;
    const bytes = frameCostBytes(frame);
    if (BigInt(bytes) > hard.bytes - reserve.bytes)
        return -1;
    if (BigInt(frameCostWork(frame)) > hard.work - reserve.work)
        return -1;
    return bytes;
}
/**
 * @param {KernelState} state
 * @returns {RecoveryIdentity[]}
 */
function owedRecoveries(state) {
    const scope = state.scope;
    return scope ? state.streams.flatMap(({ stream, pending }) => {
        if (pending.tag === 'None')
            return [];
        const { intent, phase } = pending.value;
        if (phase.tag !== 'Persisted' && phase.tag !== 'Sent')
            return [];
        return [{ scope, intent, position: { stream, p: phase.value } }];
    }) : [];
}
/**
 * @param {Uint8Array} bytes
 * @returns {string}
 */
function hexBytes(bytes) {
    let out = '';
    for (let i = 0; i < bytes.length; i++)
        out += (/**
         * @type {string}
         */
        (HEX[(/**
         * @type {number}
         */
        (bytes[i]))]));
    return out;
}
/**
 * @param {Uint8Array} intent
 * @returns {bigint | string}
 */
function intentKey(intent) {
    if (intent.byteLength !== 16)
        return hexBytes(intent);
    const view = new DataView(intent.buffer, intent.byteOffset, 16);
    return (view.getBigUint64(0) << 64n) | view.getBigUint64(8);
}
const intentBytes = (/**
 * @param {PendingIntent} entry
 */
(entry) => BigInt((entry.intent.byteLength || 16) + entry.entry.identity.byteLength + entry.arguments.byteLength));
// A stored intent belongs to a queue; any other call names none.
const isStored = (/**
 * @param {PendingIntent} entry
 */
(entry) => entry.queue.byteLength !== 0);
/**
 * @param {KernelState} state
 * @param {boolean} includeArguments
 */
export function pendingIntents(state, includeArguments) {
    const intents = state.pending.snapshotEntries().sort(([, a], [, b]) => a.order < b.order ? -1 : a.order > b.order ? 1 : 0);
    return intents.map(([key, { arguments: bytes, ...record }]) => {
        const id = record.intent.byteLength === 16 ? record.intent.slice()
            : typeof key === 'bigint' ? encodeIntentId(key) : record.intent.slice();
        /**
         * @type {IntentPhase}
         */
        const phase = record.phase === sentPhase
            ? { tag: 'Sent', value: (/**
                 * @type {bigint}
                 */
                (record.sentPosition)) }
            : structuredClone(record.phase);
        const safe = { intent: id, queue: record.queue.slice(), order: record.order,
            entry: copyWant(record.entry), phase };
        return includeArguments ? { ...safe, arguments: bytes.slice() } : safe;
    });
}
// Direct zero-AST call admission for non-tapped live clients. Preserves exact kernel checks and argument isolation.
/**
 * @param {KernelState} state
 * @param {bigint} key
 * @param {Want} entry
 * @param {boolean} copyEntry
 * @param {Uint8Array} args
 * @param {Uint8Array} queue
 * @param {number} [slotHint]
 * @returns {PendingIntent | 'Malformed' | 'Capacity'}
 */
export function admitCallDirect(state, key, entry, copyEntry, args, queue, slotHint) {
    const slot = slotHint ?? Number(BigInt.asUintN(slotBits, key));
    if (state.order === maxU64 || (queue.byteLength !== 0 && queue.byteLength !== 16) ||
        !state.open || state.ended || state.pending.hasDirect(key, slot))
        return 'Malformed';
    if (queue.byteLength !== 0) {
        if (!state.stored.admit(args.byteLength, state.bounds))
            return 'Capacity';
    }
    else {
        const { hard, reserve } = state.open;
        const bytes = state.pendingBytes + 16n + BigInt(entry.identity.byteLength) + BigInt(args.byteLength);
        const count = BigInt(state.pending.size + 1 - state.stored.count);
        if (bytes > hard.bytes - reserve.bytes || count > hard.work - reserve.work)
            return 'Capacity';
        state.pendingBytes = bytes;
    }
    const order = ++state.order;
    // Isolate caller-supplied argument bytes at admission so later caller mutation cannot affect stored/sent bytes.
    /**
     * @type {PendingRow}
     */
    const row = { intent: deferredIntent, queue, entry: copyEntry ? copyWant(entry) : entry,
        arguments: new Uint8Array(args), order, phase: queuedPhase, sentPosition: undefined, directSlot: undefined };
    state.pending.addDirect(key, row, slot);
    return row;
}
// The IntentPhases update of a send-once intent on the wire, without the reduction.
/**
 * @param {KernelState} state
 * @param {bigint} intent
 * @param {PendingIntent} [row]
 * @returns {void}
 */
export function setPreparingPhase(state, intent, row) {
    const target = (/**
     * @type {PendingRow | undefined}
     */
    ((row ?? state.pending.get(intent))));
    if (target) {
        target.phase = preparingPhase;
        target.sentPosition = undefined;
    }
}
/**
 * @param {KernelState} state
 * @param {bigint} intent
 * @param {bigint} position
 * @param {PendingIntent} [row]
 * @returns {void}
 */
export function setSentPhase(state, intent, position, row) {
    const target = (/**
     * @type {PendingRow | undefined}
     */
    ((row ?? state.pending.get(intent))));
    if (!target)
        return;
    target.phase = sentPhase;
    target.sentPosition = position;
}
/**
 * @param {KernelState} state
 * @param {bigint} key
 * @param {PendingIntent} [row]
 * @returns {void}
 */
export function forgetDirect(state, key, row) {
    const removed = state.pending.removeDirect(key, (/**
     * @type {PendingRow | undefined}
     */
    (row)));
    if (!removed)
        return;
    if (removed.queue.byteLength !== 0)
        state.stored.remove(removed.arguments.byteLength);
    else
        state.pendingBytes -= intentBytes(removed);
}
// Fast-path Offer+Pull+Release for steady-state non-tapped reply batches when the queue is empty and within budget.
/**
 * @param {KernelState} state
 * @param {Frame | undefined} frame
 * @param {readonly {readonly fate: {readonly intent: bigint}}[]} deliveries
 * @param {boolean} withObservers
 * @param {number} [precomputedBytes]
 * @returns {true | Budget | undefined}
 */
export function publishBatchDirect(state, frame, deliveries, withObservers, precomputedBytes) {
    if (!state.open || state.ended || state.queue.size !== 0)
        return undefined;
    const zeroCharged = state.charged.bytes === 0n && state.charged.work === 0n;
    let costBytes = 0n, costWork = 0n;
    if (withObservers || !zeroCharged || precomputedBytes === undefined) {
        costBytes = frame ? BigInt(precomputedBytes !== undefined ? precomputedBytes : frameCostBytes(frame)) : 0n;
        costWork = frame ? BigInt(precomputedBytes !== undefined ? deliveries.length : frameCostWork(frame)) : BigInt(deliveries.length);
        const { hard, reserve } = state.open;
        const capBytes = hard.bytes - reserve.bytes, capWork = hard.work - reserve.work;
        if (costBytes > capBytes || costWork > capWork)
            return undefined;
        if (state.charged.bytes + costBytes > capBytes || state.charged.work + costWork > capWork)
            return undefined;
    }
    if (state.page === maxU64)
        throw new RangeError('Page IDs exhausted');
    state.page++;
    for (let i = 0; i < deliveries.length; i++) {
        forget(state, deliveries[i].fate.intent, true);
    }
    if (!withObservers)
        return true;
    state.charged.bytes += costBytes;
    state.charged.work += costWork;
    return { bytes: costBytes, work: costWork };
}
/**
 * @param {KernelState} state
 * @param {Budget} cost
 * @returns {void}
 */
export function releaseBatchDirect(state, cost) {
    state.charged.bytes -= cost.bytes;
    state.charged.work -= cost.work;
}
// `bounded` is false for an intent restored from storage: it was accepted when it was submitted.
/**
 * @param {KernelState} state
 * @param {PendingIntent} intent
 * @param {boolean} bounded
 * @param {IntentKey} [key]
 * @returns {Transition}
 */
function enqueueIntent(state, intent, bounded, key = intentKey(intent.intent)) {
    if (!state.open || state.ended || state.pending.get(key))
        return result(state, [], [], none, some({ tag: 'Malformed' }));
    const order = intent.order > state.order ? intent.order : state.order;
    if (isStored(intent)) {
        const length = intent.arguments.byteLength;
        if (!state.stored.admit(length, bounded ? state.bounds : undefined)) {
            const required = add(state.stored, { bytes: BigInt(length), work: 1n });
            return result(state, [], [], none, some({ tag: 'Capacity', value: { required, hard: state.bounds, owed: [] } }));
        }
    }
    else {
        const { hard, reserve } = state.open;
        const bytes = state.pendingBytes + intentBytes(intent), count = BigInt(state.pending.size + 1 - state.stored.count);
        if (bounded && (bytes > hard.bytes - reserve.bytes || count > hard.work - reserve.work)) {
            /**
             * @type {EndReason}
             */
            const reason = { tag: 'Capacity', value: { required: { bytes, work: count }, hard, owed: [] } };
            return result(state, [], [], none, some(reason));
        }
        state.pendingBytes = bytes;
    }
    state.order = order;
    state.pending.add(key, intent);
    return result(state);
}
/**
 * @param {KernelState} state
 * @param {IntentKey} key
 * @returns {void}
 */
function forget(state, key, keepRetained = false) {
    const intent = state.pending.remove(key, keepRetained);
    if (!intent)
        return;
    if (isStored(intent))
        state.stored.remove(intent.arguments.byteLength);
    else
        state.pendingBytes -= intentBytes(intent);
}
/**
 * @param {KernelState} state
 * @param {Budget} required
 * @param {RecoveryIdentity[]} [owed]
 * @returns {Transition}
 */
function capacityEnd(state, required, owed) {
    if (!state.open || state.ended)
        return result(state);
    const { hard, reserve } = state.open;
    /**
     * @type {EndReason}
     */
    const reason = { tag: 'Capacity', value: { required, hard, owed: owed ?? owedRecoveries(state) } };
    /**
     * @type {Head}
     */
    const end = { unit: { tag: 'Ended', value: { reason, fates: [] } }, cost: reserve };
    state.ended = true;
    state.queue.add(end);
    state.charged = add(state.charged, reserve);
    return result(state, [], [], none, some(reason));
}
// `Room` and `Latest` units carry no Fate.
const fatesOf = (/**
 * @param {Publication} unit
 */
(unit) => unit.tag === 'Room' || unit.tag === 'Latest' ? [] : unit.value.fates);
/**
 * @param {KernelState} state
 * @param {Extract<KernelEvent, {tag: 'Offer'}>} arg1
 * @returns {Transition}
 */
function offer(state, { unit, fates, frame, owed }) {
    if (!state.open || state.ended)
        return result(state);
    const cost = frame ? frameCost(frame) : { bytes: 0n, work: BigInt(fatesOf(unit).length) };
    const { hard, reserve } = state.open;
    const capacity = subtract(hard, reserve);
    if (!fits(cost, capacity))
        return capacityEnd(state, cost, owed);
    const charged = add(state.charged, cost);
    if (!fits(charged, capacity))
        return result(state, [], [], some({ tag: 'NeedBudget', value: cost }));
    state.queue.add({ unit, fates, cost });
    state.charged = charged;
    if (unit.tag === 'Latest')
        state.latest = undefined;
    return result(state);
}
/**
 * @param {KernelState} state
 * @param {Budget} budget
 * @returns {Transition}
 */
function pull(state, budget) {
    const head = state.queue.first;
    if (!head)
        return result(state, [], [], some({ tag: 'Empty' }));
    if (!fits(head.cost, budget))
        return result(state, [], [], some({ tag: 'NeedBudget', value: head.cost }));
    if (state.page === maxU64)
        throw new RangeError('Page IDs exhausted');
    const id = ++state.page;
    state.queue.delete(head);
    state.held.set(id, head.cost);
    for (const fate of head.fates ?? fatesOf(head.unit)) {
        const key = typeof fate.intent === 'bigint' ? fate.intent : intentKey(fate.intent);
        forget(state, key, true);
    }
    return result(state, [], [], some({ tag: 'Page', value: { id, unit: head.unit } }));
}
/**
 * @param {KernelState} state
 * @returns {void}
 */
function retireInstances(state) {
    for (const handle of state.handles.values())
        handle.id = undefined;
}
/**
 * @param {KernelState} state
 * @param {number} handle
 * @param {Want} want
 * @param {Uint8Array} args
 * @returns {Transition}
 */
function subscribe(state, handle, want, args) {
    const slot = state.findWant(want), prior = state.handles.get(handle);
    if (slot === undefined || (prior && prior.slot !== slot))
        return result(state, [], [], none, some({ tag: 'Malformed' }));
    if (prior?.id !== undefined)
        return result(state);
    const record = prior ?? { slot, args: args.slice() };
    if (state.phase.tag !== 'Ready') {
        state.handles.set(handle, record);
        return result(state);
    }
    if (state.nextWire > 0xffffffff)
        return result(state, [], [], none, some({ tag: 'Malformed' }));
    const wire = state.nextWire++;
    state.handles.set(handle, { ...record, id: wire });
    return issue(state, { tag: 'Send', value: { tag: 'Subscribe', values: [wire, slot, record.args, none, none, none] } });
}
/**
 * @param {KernelState['capabilities']} capabilities
 * @param {Open} arg1
 * @returns {EndReason | undefined}
 */
export function openRefusal(capabilities, { required, hard, reserve }) {
    const missing = required.find(({ tag }) => !capabilities.includes(tag));
    if (missing)
        return { tag: 'CapabilityUnavailable', value: missing };
    if (!valid(hard) || !valid(reserve) || !fits(reserve, hard) ||
        reserve.work === 0n || hard.work === reserve.work || hard.bytes <= reserve.bytes) {
        return { tag: 'Malformed' };
    }
}
/** Advance the owned session in place. Effects and publications outlive the step. */
/**
 * @param {KernelState} state
 * @param {KernelEvent} input
 * @param {bigint} [callKey]
 * @returns {Transition}
 */
export function step(state, input, callKey) {
    switch (input.tag) {
        case 'Phase': return advance(state, input.event);
        case 'Request': return issue(state, input.request);
        case 'Demand':
            state.demand = input.value;
            return result(state);
        case 'RetireInstances':
            retireInstances(state);
            return result(state);
        case 'Offer': return offer(state, input);
        case 'Overflow': return capacityEnd(state, input.required, input.owed);
        case 'Restore': return enqueueIntent(state, input.intent, false);
        case 'Forget': {
            if (input.intents)
                for (const key of input.intents)
                    forget(state, key);
            else {
                state.pending.clear();
                state.pendingBytes = 0n;
                state.stored = new StoredUsage();
            }
            return result(state);
        }
        case 'IntentPhases': {
            for (const { intent, phase } of input.updates) {
                const row = state.pending.get(intent);
                if (row) {
                    row.phase = phase;
                    row.sentPosition = undefined;
                }
            }
            return result(state);
        }
        case 'Completed': return finish(state, ...input.values);
        case 'LeaseLost':
            return input.value === (state.lease ?? 0n) ? advance(state, { tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' }) : result(state);
        case 'Lost': {
            const [attempt, code] = input.values;
            return state.attempt === attempt
                ? advance(state, { tag: 'SocketLost', epoch: state.phase.epoch, code })
                : result(state);
        }
        case 'Received': {
            const [attempt, frame] = input.values;
            return state.attempt === attempt ? advance(state, { tag: 'Frame', epoch: state.phase.epoch, frame }) : result(state);
        }
        case 'Host': {
            const command = input.value;
            switch (command.tag) {
                case 'Open': {
                    if (state.open)
                        return result(state);
                    const refusal = openRefusal(state.capabilities, command.value);
                    if (refusal)
                        return result(state, [], [], none, some(refusal));
                    state.open = command.value;
                    return advance(state, { tag: 'Start' });
                }
                case 'Call': {
                    const [intent, entry, args, , queue] = command.values;
                    // A durable transact call carries the 128-bit token of its queue and is stored. Any other
                    // call carries none.
                    if (state.order === maxU64 || (queue.byteLength !== 0 && queue.byteLength !== 16))
                        return result(state, [], [], none, some({ tag: 'Malformed' }));
                    return enqueueIntent(state, { intent: callKey === undefined ? intent.slice() : intent, queue: callKey === undefined ? queue.slice() : queue, entry: copyWant(entry), arguments: new Uint8Array(args),
                        order: state.order + 1n, phase: { tag: 'Queued' } }, true, callKey);
                }
                case 'Acknowledge': {
                    const key = intentKey(command.value);
                    if (state.pending.get(key)?.phase.tag !== 'Retained')
                        return result(state, [], [], none, some({ tag: 'Malformed' }));
                    forget(state, key);
                    return result(state);
                }
                case 'Latest': {
                    // One ask is outstanding at a time, as the Runner allows one per session.
                    if (state.latest)
                        return result(state, [], [], none, some({ tag: 'Malformed' }));
                    state.latest = command.value;
                    return state.phase.tag === 'Ready' ? issue(state, { tag: 'Send', value: { tag: 'Latest', value: command.value } })
                        : result(state);
                }
                case 'Subscribe': return subscribe(state, ...command.values);
                case 'Unsubscribe': {
                    const prior = state.handles.get(command.value);
                    state.handles.delete(command.value);
                    return prior?.id === undefined || state.phase.tag !== 'Ready' ? result(state)
                        : issue(state, { tag: 'Send', value: { tag: 'Unsubscribe', value: prior.id } });
                }
                case 'Set':
                case 'Send': {
                    const id = state.handles.get(command.values[0])?.id;
                    if (id === undefined || state.phase.tag !== 'Ready')
                        return result(state);
                    return issue(state, { tag: 'Send', value: command.tag === 'Set'
                            ? { tag: 'Set', values: [id, command.values[1]] }
                            : { tag: 'Send', values: [id, command.values[1], command.values[2]] } });
                }
                case 'Detach':
                    return result(state);
                case 'Close': return advance(state, { tag: 'Stop', state: 'Closed', outcome: 'LocallyUnknown' });
                case 'Reconnect': return state.ended ? result(state) : advance(state, { tag: 'Reconnect' });
                case 'Pull': return pull(state, command.value);
                case 'Release': {
                    const cost = state.held.get(command.value);
                    if (!cost)
                        return result(state);
                    state.held.delete(command.value);
                    state.charged = subtract(state.charged, cost);
                    return result(state);
                }
            }
        }
    }
}
