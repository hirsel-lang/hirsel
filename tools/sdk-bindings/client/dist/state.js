/**
 * @import {CodecDefinition, CodecShape} from './protocol/codec.js'
 */
import { frameDefinitions, makeCodec } from './protocol/codec.js';
/**
 * @import {Frame, StorePosition} from './protocol/frame.js'
 */
/**
 * @typedef {Extract<Frame, {tag: 'Welcome'}>} Welcome
 */
/**
 * @typedef {Extract<Frame, {tag: 'Batch' | 'Reset' | 'Live' | 'Ended' | 'SendCredit' | 'LatestPosition'}>} Update
 */
/**
 * @typedef {{bytes: Uint8Array; refused?: Uint8Array}} Credential
 */
/**
 * @typedef {'Initial' | 'Refused'} CredentialReason
 */
/**
 * @typedef {{ readonly epoch: number }} Epoch
 */
/**
 * @typedef {Epoch & { backoff: number; credential?: Credential }} Dormant
 */
/**
 * @typedef {{tag: 'Idle' | 'Preparing' | 'WebSocket' | 'Retry'} | {tag: 'Http'; p: bigint}} Attempt
 */
/**
 * @typedef {{ attempt: Attempt; backoff: number }} Lane
 */
/**
 * @typedef {'Fenced' | 'StorageUnavailable' | 'Closed'} Stopped
 */
/**
 * @typedef {{tag: 'Behind'; applied: StorePosition} | {tag: 'BookmarkReset'}} OpenRefusal
 */
/**
 * @typedef {(Dormant & ({tag: 'Backoff' | 'Incompatible' | 'ConnectDenied'} | OpenRefusal)) |
  (Epoch & {tag: 'Unbound' | 'BindingRevoked'; backoff: number})} Reconnectable
 */
/**
 * @typedef {'LocallyUnknown'} LostCall
 */
/**
 * @typedef {| (Dormant & {tag: 'Opening' | 'AwaitWelcome' | 'Binding'})
  | (Dormant & {tag: 'Placing'; remaining: number; welcomedAt: number})
  | (Dormant & {tag: 'Ready'; welcomedAt: number; version: bigint; attempts: Map<number, Lane>})} Connection
 */
/**
 * @typedef {({tag: 'ConnectDenied'} | {tag: 'BindingRevoked'} | {tag: 'Transient'} | {tag: 'Incompatible'; code: number} |
  {tag: 'CredentialLost'}) & {closeCode?: number}} Loss
 */
/**
 * @typedef {| Connection
  | Reconnectable
  | (Dormant & {tag: 'Starting'})
  | (Epoch & {tag: 'Initial'; backoff: number})
  | (Dormant & {tag: 'Acquiring'; backoff: number; request: {tag: 'Initial'} | {tag: 'Refresh'; refused?: Uint8Array}})
  | (Dormant & {tag: 'Losing'; loss: Loss})
  | (Epoch & {tag: 'SubjectTooLong'; limit: bigint; actual: bigint})
  | (Epoch & {tag: Stopped})} Phase
 */
/**
 * @typedef {| {tag: 'Start' | 'Reconnect'}
  | (Epoch & {tag: 'Begin' | 'SocketOpen' | 'LossRecorded' | 'BackoffElapsed'})
  | (Epoch & {tag: 'RetryElapsed' | 'CallFinished' | 'RetryCall'; lane: number})
  | (Epoch & {tag: 'StableElapsed'; at: number})
  | (Epoch & {tag: 'CredentialResult'; bytes?: Uint8Array})
  | (Epoch & {tag: 'SocketLost'; code?: number})
  | (Epoch & {tag: 'Frame'; frame: Frame})
  | (Epoch & {tag: 'WelcomeBound'; at: number})
  | (Epoch & {tag: 'PublishedVersion'; version: bigint})
  | (Epoch & {tag: 'PrepareCall'; lane: number})
  | (Epoch & {tag: 'SendCall'; lane: number; delivery: {tag: 'WebSocket'} | {tag: 'Http'; p: bigint}})
  | (Epoch & {tag: 'Transient'})
  | (Epoch & {tag: 'Incompatible'; code: number})
  | {tag: 'CredentialLost'; cause: string}
  | {tag: 'Unbound'; cause: string}
  | {tag: 'Stop'; state: Stopped; outcome?: LostCall; cause?: unknown}} Event
 */
/**
 * @typedef {| {tag: 'CancelTimers' | 'ClearSubscriptions' | 'CloseSocket' | 'OpenSocket' | 'SendHello' | 'ResetReady' | 'ContinueFrame'}
  | {tag: 'RecordLoss'}
  | {tag: 'CloseCode'; closeCode?: number}
  | {tag: 'Begin' | 'SendPending'}
  | {tag: 'State'; state: 'Connecting' | 'Ready' | 'Backoff' | 'ConnectDenied' | 'BindingRevoked' | 'CredentialNeeded' | 'Incompatible' | 'Unbound' | 'SubjectTooLong' | OpenRefusal['tag'] | Stopped}
  | {tag: 'RefreshCredential'; reason: CredentialReason}
  | {tag: 'BindWelcome'; frame: Welcome}
  | {tag: 'Credit'; frame: Extract<Frame, {tag: 'Credit'}>}
  | {tag: 'WindowRefused'; frame: Extract<Frame, {tag: 'WindowRefused'}>}
  | {tag: 'Placed'; index: number; entry: Extract<Frame, {tag: 'Placed'}>['value']}
  | {tag: 'QueueControl'; frame: Extract<Frame, {tag: 'QueueReady' | 'Revoked'}>}
  | {tag: 'Update'; frame: Update}
  | {tag: 'ArmBackoff'; maxMs: number}
  | {tag: 'ArmRetry'; lane: number; maxMs: number}
  | {tag: 'BecomeReady'; welcomedAt: number}
  | {tag: 'Finish'; outcome: LostCall}
  | {tag: 'RejectReady'; code: string}
  | {tag: 'RejectCalls'; code: string}} Action
 */
const initialBackoff = 100;
/**
 * @type {Phase}
 */
export const initialPhase = { tag: 'Initial', epoch: 0, backoff: initialBackoff };
export const stableMs = 30000;
/**
 * @typedef {{ readonly wants: number; readonly hasCredentialSource: boolean }} StepContext
 */
/**
 * @typedef {{ readonly phase: Phase; readonly actions: readonly Action[] }} Transition
 */
const change = (/**
 * @param {Phase} phase
 * @param {...Action} actions
 * @returns {Transition}
 */
(phase, ...actions) => ({ phase, actions }));
export const current = (/**
 * @param {Phase} phase
 * @param {Epoch} arg1
 * @returns {boolean}
 */
(phase, { epoch }) => phase.epoch === epoch);
export const canReconnect = (/**
 * @param {Phase} phase
 * @returns {phase is Reconnectable}
 */
(phase) => phase.tag === 'Backoff' || phase.tag === 'Incompatible' || phase.tag === 'ConnectDenied' ||
    phase.tag === 'Unbound' || phase.tag === 'BindingRevoked' || phase.tag === 'Behind' || phase.tag === 'BookmarkReset');
export const credential = (/**
 * @param {Phase} phase
 * @returns {Uint8Array | undefined}
 */
(phase) => 'credential' in phase ? phase.credential?.bytes : undefined);
const nextBackoff = (/**
 * @param {number} maxMs
 */
(maxMs) => Math.min(10000, maxMs * 2));
/**
 * @type {readonly Action[]}
 */
const teardown = [{ tag: 'CancelTimers' }, { tag: 'CloseSocket' }, { tag: 'ClearSubscriptions' }];
// The client ends this connection itself, so its loss has no peer Close code (sdk.md `lastCloseCode`).
const hangUp = (/**
 * @param {Transition} arg0
 * @returns {Transition}
 */
({ phase, actions }) => change(phase, { tag: 'CloseCode' }, ...actions));
/**
 * @param {Dormant} phase
 * @param {StepContext} arg1
 * @returns {Transition}
 */
function begin(phase, { hasCredentialSource }) {
    const epoch = phase.epoch + 1;
    if (hasCredentialSource) {
        const refused = phase.credential?.refused;
        return change({ tag: 'Acquiring', epoch, backoff: phase.backoff, credential: phase.credential,
            request: refused ? { tag: 'Refresh', refused } : { tag: 'Initial' } }, { tag: 'State', state: 'Connecting' }, { tag: 'RefreshCredential', reason: refused ? 'Refused' : 'Initial' });
    }
    return change({ tag: 'Opening', epoch, backoff: phase.backoff, credential: phase.credential }, { tag: 'State', state: 'Connecting' }, { tag: 'ClearSubscriptions' }, { tag: 'OpenSocket' });
}
/**
 * @param {Dormant | Extract<Phase, {tag: 'Acquiring'}>} phase
 * @returns {Transition}
 */
function unbound(phase) {
    return change({ tag: 'Unbound', epoch: phase.epoch + 1, backoff: phase.backoff }, ...teardown, { tag: 'State', state: 'Unbound' }, { tag: 'RejectReady', code: 'Unbound' });
}
/**
 * @param {Dormant} phase
 * @param {Loss} loss
 * @param {StepContext} ctx
 * @returns {Transition}
 */
function lose(phase, loss, ctx) {
    const { backoff, credential } = phase;
    const epoch = phase.epoch + 1;
    switch (loss.tag) {
        case 'ConnectDenied':
            return change({ tag: 'ConnectDenied', epoch, backoff, credential }, ...teardown, { tag: 'State', state: 'ConnectDenied' }, { tag: 'RejectCalls', code: 'ConnectDenied' }, { tag: 'RejectReady', code: 'ConnectDenied' });
        // The place said this binding is no longer allowed (Close 4402). The revoked bytes are
        // dropped and the credential source is not asked: only an explicit reconnect binds again.
        case 'BindingRevoked':
            return change({ tag: 'BindingRevoked', epoch, backoff }, ...teardown, { tag: 'State', state: 'BindingRevoked' }, { tag: 'RejectCalls', code: 'BindingRevoked' }, { tag: 'RejectReady', code: 'BindingRevoked' });
        case 'Transient':
            return change({ tag: 'Backoff', epoch, backoff: nextBackoff(backoff), credential }, ...teardown, { tag: 'ArmBackoff', maxMs: backoff }, { tag: 'State', state: 'Backoff' });
        case 'Incompatible': {
            const { code } = loss;
            return change({ tag: 'Incompatible', epoch, backoff, credential }, ...teardown, { tag: 'State', state: 'Incompatible' }, ...(code === 1009 ? [(/**
                 * @type {const}
                 */
                ({ tag: 'RejectCalls', code: 'ReplyTooLarge' }))] : []), { tag: 'RejectReady', code: code === 1009 ? 'ReplyTooLarge' : 'Incompatible' });
        }
        case 'CredentialLost':
            if (!ctx.hasCredentialSource || credential?.refused)
                return unbound(phase);
            return change({ tag: 'Acquiring', epoch, backoff, request: { tag: 'Refresh', refused: credential?.bytes } }, ...teardown, { tag: 'State', state: 'CredentialNeeded' }, { tag: 'RefreshCredential', reason: 'Refused' });
    }
}
/**
 * @typedef {| {tag: 'Transient'; closeCode?: number}
  | {tag: 'RefreshCredential'; closeCode: number}
  | {tag: 'BindingRevoked'; closeCode: number}
  | {tag: 'ConnectDenied'; closeCode: number}
  | {tag: 'Incompatible'; code: number; closeCode: number}} ReconnectOutcome
 */
/**
 * @param {boolean} welcomed
 * @param {number} [code]
 * @returns {ReconnectOutcome}
 */
export function classifyClose(welcomed, code) {
    if (code === 4403)
        return { tag: 'ConnectDenied', closeCode: code };
    if (code === 4401)
        return { tag: 'RefreshCredential', closeCode: code };
    if (code === 4402)
        return { tag: 'BindingRevoked', closeCode: code };
    if (code === 1008 && !welcomed)
        return { tag: 'RefreshCredential', closeCode: code };
    if (code === 1002 || code === 1003 || code === 1007 || code === 1008 || code === 1009 || code === 4404 || code === 4405)
        return { tag: 'Incompatible', code, closeCode: code };
    const closeCode = code === 0 || code === 1005 || code === 1006 || code === 1015 ? undefined : code;
    return { tag: 'Transient', closeCode };
}
/**
 * @param {Connection} phase
 * @param {number} [code]
 * @returns {Loss}
 */
function socketLoss(phase, code) {
    const welcomed = phase.tag === 'Binding' || phase.tag === 'Placing' || phase.tag === 'Ready';
    const outcome = classifyClose(welcomed, code);
    return outcome.tag === 'RefreshCredential' ? { tag: 'CredentialLost', closeCode: outcome.closeCode } : outcome;
}
const connected = (/**
 * @param {Phase} phase
 * @returns {phase is Connection}
 */
(phase) => phase.tag === 'Opening' || phase.tag === 'AwaitWelcome' || phase.tag === 'Binding' ||
    phase.tag === 'Placing' || phase.tag === 'Ready');
/**
 * @param {Dormant} phase
 * @param {number} welcomedAt
 * @returns {Transition}
 */
function ready(phase, welcomedAt) {
    const { epoch, backoff, credential } = phase;
    return change({ tag: 'Ready', epoch, backoff, credential, welcomedAt, version: 0n, attempts: new Map() }, { tag: 'State', state: 'Ready' }, { tag: 'BecomeReady', welcomedAt }, { tag: 'ContinueFrame' });
}
/**
 * @type {Lane}
 */
const idleLane = { attempt: { tag: 'Idle' }, backoff: initialBackoff };
export const laneAttempt = (/**
 * @param {Extract<Phase, {tag: 'Ready'}>} phase
 * @param {number} id
 * @returns {Lane}
 */
(phase, id) => phase.attempts.get(id) ?? idleLane);
const owes = (/**
 * @param {Attempt} attempt
 */
(attempt) => attempt.tag === 'Preparing' || attempt.tag === 'WebSocket' || attempt.tag === 'Http');
// Whether the place owes this lane's send an Outcome, so its answer comes by the deadline it was sent.
export const ownsHttp = (/**
 * @param {Phase} phase
 * @param {number} id
 * @param {bigint} p
 * @returns {boolean}
 */
(phase, id, p) => {
    if (phase.tag !== 'Ready')
        return false;
    const { attempt } = laneAttempt(phase, id);
    return attempt.tag === 'Http' && attempt.p === p;
});
export const laneOwed = (/**
 * @param {Phase} phase
 * @param {number} id
 * @returns {boolean}
 */
(phase, id) => phase.tag === 'Ready' && owes(laneAttempt(phase, id).attempt));
/**
 * @param {Extract<Phase, {tag: 'Ready'}>} phase
 * @param {number} id
 * @param {Attempt} attempt
 * @param {number} backoff
 * @param {...Action} actions
 * @returns {Transition}
 */
function setAttempt(phase, id, attempt, backoff, ...actions) {
    const lane = phase.attempts.get(id);
    if (lane) {
        lane.attempt = attempt;
        lane.backoff = backoff;
    }
    else
        phase.attempts.set(id, { attempt, backoff });
    return { phase, actions };
}
/**
 * @param {Phase} phase
 * @param {Event} event
 * @param {StepContext} ctx
 * @returns {Transition}
 */
export function transition(phase, event, ctx) {
    if ('epoch' in event && !current(phase, event))
        return change(phase);
    switch (event.tag) {
        case 'Start':
            if (phase.tag === 'Initial')
                return begin(phase, ctx);
            break;
        case 'Reconnect':
            if (canReconnect(phase)) {
                return change({ tag: 'Starting', epoch: phase.epoch + 1, backoff: phase.backoff,
                    credential: 'credential' in phase ? phase.credential : undefined }, { tag: 'CancelTimers' }, { tag: 'ResetReady' }, { tag: 'State', state: 'Connecting' }, { tag: 'Begin' });
            }
            break;
        case 'Begin':
            if (phase.tag === 'Starting')
                return begin(phase, ctx);
            break;
        case 'SocketOpen':
            if (phase.tag === 'Opening')
                return change({ ...phase, tag: 'AwaitWelcome' }, { tag: 'SendHello' });
            break;
        case 'CredentialResult':
            if (phase.tag === 'Acquiring') {
                const refused = phase.request.tag === 'Refresh' ? phase.request.refused : undefined;
                const { bytes } = event;
                if (!bytes?.length)
                    return unbound(phase);
                if (refused && refused.length === bytes.length && refused.every((byte, i) => byte === bytes[i]))
                    return unbound(phase);
                return change({ tag: 'Opening', epoch: phase.epoch + 1, backoff: phase.backoff,
                    credential: { bytes: bytes.slice(), refused } }, { tag: 'State', state: 'Connecting' }, { tag: 'ClearSubscriptions' }, { tag: 'OpenSocket' });
            }
            break;
        case 'SocketLost':
            if (connected(phase)) {
                const { credential, backoff } = phase;
                const loss = socketLoss(phase, event.code);
                return change({ tag: 'Losing', epoch: phase.epoch + 1, credential, backoff, loss }, { tag: 'CloseCode', closeCode: loss.closeCode }, ...teardown, { tag: 'RecordLoss' });
            }
            break;
        case 'LossRecorded':
            if (phase.tag === 'Losing')
                return lose(phase, phase.loss, ctx);
            break;
        case 'BackoffElapsed':
            if (phase.tag === 'Backoff') {
                const next = begin(phase, ctx);
                return change(next.phase, { tag: 'CancelTimers' }, ...next.actions);
            }
            break;
        case 'StableElapsed':
            if (phase.tag === 'Ready' && event.at - phase.welcomedAt >= stableMs)
                phase.backoff = initialBackoff;
            break;
        case 'Transient':
        case 'Incompatible':
            if (connected(phase))
                return hangUp(lose(phase, event, ctx));
            break;
        case 'CredentialLost':
        case 'Unbound':
            if (phase.tag === 'Acquiring' && phase.credential) {
                if (event.tag === 'Unbound' || phase.credential.refused)
                    return unbound(phase);
                return change({ ...phase, credential: undefined, request: { tag: 'Refresh', refused: phase.credential.bytes } }, ...teardown, { tag: 'State', state: 'CredentialNeeded' });
            }
            if (connected(phase) || phase.tag === 'Backoff') {
                const next = event.tag === 'Unbound' ? unbound(phase) : lose(phase, event, ctx);
                return phase.tag === 'Backoff' ? next : hangUp(next);
            }
            break;
        case 'Frame': {
            if (!connected(phase))
                break;
            const { frame } = event;
            if (phase.tag === 'AwaitWelcome') {
                /**
                 * @type {OpenRefusal | undefined}
                 */
                let refusal;
                if (frame.tag === 'RefusedOpen' && frame.value.tag === 'Behind')
                    refusal = { tag: 'Behind', applied: frame.value.value };
                if (frame.tag === 'Reset' && frame.values[3].length === 0 && frame.values[4].length === 0)
                    refusal = { tag: 'BookmarkReset' };
                if (refusal)
                    return hangUp(change({ ...phase, ...refusal, epoch: phase.epoch + 1 }, ...teardown, { tag: 'State', state: refusal.tag }, { tag: 'RejectReady', code: refusal.tag }));
            }
            if (phase.tag === 'AwaitWelcome' && frame.tag === 'SubjectTooLong') {
                const [limit, actual] = frame.values;
                if (actual <= limit)
                    return hangUp(lose(phase, { tag: 'Incompatible', code: 1008 }, ctx));
                return hangUp(change({ tag: 'SubjectTooLong', epoch: phase.epoch + 1, limit, actual }, ...teardown, { tag: 'State', state: 'SubjectTooLong' }, { tag: 'RejectReady', code: 'SubjectTooLong' }, { tag: 'RejectCalls', code: 'SubjectTooLong' }));
            }
            if (phase.tag === 'AwaitWelcome' && frame.tag === 'Welcome')
                return change({ ...phase, tag: 'Binding' }, { tag: 'BindWelcome', frame });
            if ((phase.tag === 'Placing' || phase.tag === 'Ready') && frame.tag === 'Credit')
                return change(phase, { tag: 'Credit', frame });
            if ((phase.tag === 'Placing' || phase.tag === 'Ready') && frame.tag === 'WindowRefused')
                return change(phase, { tag: 'WindowRefused', frame });
            if (phase.tag === 'Placing' && frame.tag === 'Placed') {
                const placed = (/**
                 * @type {const}
                 */
                ({ tag: 'Placed', index: ctx.wants - phase.remaining, entry: frame.value }));
                if (phase.remaining === 1) {
                    const next = ready(phase, phase.welcomedAt);
                    return change(next.phase, placed, ...next.actions);
                }
                return change({ ...phase, remaining: phase.remaining - 1 }, placed);
            }
            if (phase.tag === 'Ready') {
                switch (frame.tag) {
                    case 'QueueReady':
                    case 'Revoked': return change(phase, { tag: 'QueueControl', frame });
                    case 'Batch':
                    case 'Reset':
                        if (frame.values[0] < phase.version)
                            break;
                        return change(phase, { tag: 'Update', frame }, { tag: 'ContinueFrame' });
                    case 'Live':
                    case 'Ended':
                    case 'SendCredit':
                    case 'LatestPosition':
                        return change(phase, { tag: 'Update', frame }, { tag: 'ContinueFrame' });
                }
            }
            return hangUp(lose(phase, { tag: 'Incompatible', code: 1008 }, ctx));
        }
        case 'WelcomeBound':
            if (phase.tag === 'Binding') {
                const accepted = { ...phase, credential: phase.credential && { bytes: phase.credential.bytes } };
                return ctx.wants === 0 ? ready(accepted, event.at)
                    : change({ ...accepted, tag: 'Placing', remaining: ctx.wants, welcomedAt: event.at });
            }
            break;
        case 'PublishedVersion':
            if (phase.tag === 'Ready')
                phase.version = event.version;
            break;
        case 'PrepareCall':
            if (phase.tag === 'Ready') {
                const { attempt, backoff } = laneAttempt(phase, event.lane);
                if (attempt.tag !== 'Idle')
                    break;
                return setAttempt(phase, event.lane, { tag: 'Preparing' }, backoff);
            }
            break;
        case 'SendCall':
            if (phase.tag === 'Ready') {
                const { attempt, backoff } = laneAttempt(phase, event.lane);
                if (attempt.tag !== 'Preparing')
                    break;
                return setAttempt(phase, event.lane, event.delivery, backoff);
            }
            break;
        case 'CallFinished':
            if (phase.tag === 'Ready') {
                phase.attempts.delete(event.lane);
                return change(phase, { tag: 'SendPending' });
            }
            break;
        case 'RetryCall':
            if (phase.tag === 'Ready') {
                const { attempt, backoff } = laneAttempt(phase, event.lane);
                return setAttempt(phase, event.lane, { tag: 'Retry' }, nextBackoff(backoff), { tag: 'ArmRetry', lane: event.lane, maxMs: backoff }, { tag: 'SendPending' });
            }
            break;
        case 'RetryElapsed':
            if (phase.tag === 'Ready') {
                const { attempt, backoff } = laneAttempt(phase, event.lane);
                if (attempt.tag !== 'Retry')
                    break;
                return setAttempt(phase, event.lane, { tag: 'Idle' }, backoff, { tag: 'SendPending' });
            }
            break;
        case 'Stop':
            if (phase.tag !== 'Closed' || event.state === 'Closed')
                return change({ tag: event.state, epoch: phase.epoch + 1 }, ...teardown, { tag: 'State', state: event.state }, ...(event.outcome === undefined ? [] : [(/**
                     * @type {const}
                     */
                    ({ tag: 'Finish', outcome: event.outcome }))]), { tag: 'RejectReady', code: event.state });
            break;
    }
    return change(phase);
}
/**
 * @typedef {{ readonly mode: 'Subscribe' | 'Call'; readonly recovery: boolean }} Admission
 */
// The managed wire appends u8 mode and bool recovery to Welcome. Its decoder
// never accepts a shorter Welcome or changes the ordinary Frame descriptor.
export const managedProtocol = 'hirsel.18';
export function managedFrames() {
    const definitions = frameDefinitions.slice();
    const frame = (/**
     * @type {CodecDefinition}
     */
    (structuredClone(definitions[0])));
    if (frame.kind !== 1)
        throw new TypeError('Expected Frame');
    const fields = frame.body.find(row => row.name === 'Welcome')?.fields;
    if (fields?.length !== 13 || !fields.every((/**
     * @returns {field is CodecShape}
     */
    (field) => Array.isArray(field))))
        throw new TypeError('Expected positional Welcome');
    fields.push([3], [1]);
    definitions[0] = frame;
    return (/**
     * @type {typeof makeCodec<Frame>}
     */
    (makeCodec))([19, 0], definitions);
}
/**
 * @param {Welcome} frame
 * @returns {Admission | undefined}
 */
export function admission(frame) {
    /**
     * @type {readonly unknown[]}
     */
    const fields = frame.values;
    const mode = fields[13], recovery = fields[14];
    if (fields.length !== 15 || typeof recovery !== 'boolean' ||
        (mode !== 1 && mode !== 2) || (mode === 1 && recovery))
        return;
    return { mode: mode === 1 ? 'Subscribe' : 'Call', recovery };
}
