import { equal } from './bindings.js';
/**
 * @import {Option} from './protocol/codec.js'
 */
/**
 * @typedef {{ key: string; interface: string; identity: Uint8Array }} AppBinding
 */
const name = (/**
 * @param {string} s
 */
(s) => typeof s === 'string' && /^[a-z0-9][a-z0-9_.-]{0,63}$/.test(s));
/**
 * @param {AppBinding} binding
 * @returns {boolean}
 */
function valid(binding) {
    return name(binding.key) && name(binding.interface) && binding.identity instanceof Uint8Array &&
        binding.identity.length > 0 && binding.identity.length <= 1024;
}
/**
 * @param {AppBinding} a
 * @param {AppBinding} b
 * @returns {number}
 */
function compare(a, b) {
    for (const field of (/**
     * @type {const}
     */
    (['key', 'interface']))) {
        if (a[field].length !== b[field].length)
            return a[field].length - b[field].length;
        if (a[field] !== b[field])
            return a[field] < b[field] ? -1 : 1;
    }
    // An identity has at most two ULEB length bytes. Compare the first
    // byte (including continuation) before the high group.
    const x = a.identity.length, y = b.identity.length;
    if (x !== y)
        return Number(x >= 128) - Number(y >= 128) || (x & 127) - (y & 127) || (x >> 7) - (y >> 7);
    for (let i = 0; i < x; i++) {
        if (a.identity[i] !== b.identity[i])
            return a.identity[i] - b.identity[i];
    }
    return 0;
}
/** Select within one authenticated member projection, retaining its offer metadata. */
/**
 * @template {AppBinding & {member: string}} T
 * @param {string} member
 * @param {readonly T[]} offers
 * @param {AppBinding} wanted
 * @returns {T}
 */
export function selectOffer(member, offers, wanted) {
    if (!name(member) || !valid(wanted) || offers.length > 64)
        throw new Error('InvalidBinding');
    /**
     * @type {T | undefined}
     */
    let previous;
    /**
     * @type {T | undefined}
     */
    let selected;
    for (const offer of offers) {
        if (offer.member !== member)
            throw new Error('WrongMember');
        if (!valid(offer))
            throw new Error('InvalidBinding');
        if (previous) {
            const order = compare(previous, offer);
            if (order === 0)
                throw new Error('DuplicateBinding');
            if (order > 0)
                throw new Error('UnorderedBinding');
        }
        previous = offer;
        if (compare(offer, wanted) === 0)
            selected = offer;
    }
    if (!selected)
        throw new Error('MissingBinding');
    return selected;
}
/**
 * @typedef {{ tenant: string; alias: string; install_id: Uint8Array; revision: Uint8Array; root: Uint8Array; release: Option<{lineage: Uint8Array; scoped_name: string; version: string; mapping: Uint8Array}>; member: string; birth: bigint; activation: bigint; generation: bigint; digest: Uint8Array }} AppScope
 */
/**
 * @typedef {{ issuer: Uint8Array; caller: Uint8Array; session: Uint8Array; grant: Uint8Array; until_ms: bigint }} AppGrant
 */
/**
 * @typedef {AppBinding & {scope: AppScope}} AppSelection
 */
/**
 * @typedef {{ grant: AppGrant; selection: AppSelection; args: Uint8Array }} AppIntent
 */
/**
 * @typedef {{ begin(operation: Uint8Array, intent: AppIntent): Promise<{intent: AppIntent; request: Uint8Array | null}>; issued(operation: Uint8Array, request: Uint8Array): Promise<void> }} AppJournal
 */
/**
 * @typedef {| {tag: 'AppIssueAsk'; values: [AppGrant, Uint8Array, AppSelection, Uint8Array]}
  | {tag: 'AppDispatchAsk'; values: [AppGrant, AppSelection, Uint8Array, Uint8Array]}} AppAsk
 */
/**
 * @typedef {(ask: AppAsk) => Promise<{tag: 'AppRequestAnswer' | 'AppResultAnswer'; value: Uint8Array}>} AppOperator
 */
/**
 * @extends {Error}
 */
export class ConflictClass extends Error {
    constructor() {
        super('App operation already bound to a different intent');
        this.name = 'ConflictClass';
    }
}
/**
 * @param {AppScope} a
 * @param {AppScope} b
 * @returns {boolean}
 */
function sameScope(a, b) {
    const x = a.release, y = b.release;
    return a.tenant === b.tenant && a.alias === b.alias && a.member === b.member &&
        a.birth === b.birth && a.activation === b.activation && a.generation === b.generation &&
        equal(a.install_id, b.install_id) && equal(a.revision, b.revision) && equal(a.root, b.root) &&
        equal(a.digest, b.digest) && x.tag === y.tag && (x.tag === 'None' || (y.tag === 'Some' &&
        x.value.scoped_name === y.value.scoped_name && x.value.version === y.value.version &&
        equal(x.value.lineage, y.value.lineage) && equal(x.value.mapping, y.value.mapping)));
}
/**
 * @param {AppIntent} a
 * @param {AppIntent} b
 * @returns {boolean}
 */
function sameIntent(a, b) {
    const x = a.grant, y = b.grant;
    return x.until_ms === y.until_ms && equal(x.issuer, y.issuer) && equal(x.caller, y.caller) &&
        equal(x.session, y.session) && equal(x.grant, y.grant) && sameScope(a.selection.scope, b.selection.scope) &&
        compare(a.selection, b.selection) === 0 && equal(a.args, b.args);
}
/**
 * @param {Uint8Array} bytes
 * @returns {Uint8Array}
 */
function id(bytes) {
    if (!(bytes instanceof Uint8Array) || bytes.length !== 16)
        throw new Error('InvalidAppId');
    return new Uint8Array(bytes);
}
/** Resume with the original operation, including when either reply was lost.
 * The authenticated operator must reject on refusal, conflict or uncertainty. */
/**
 * @param {AppJournal} journal
 * @param {AppOperator} operator
 * @param {Uint8Array} operation
 * @param {AppIntent} intent
 * @returns {Promise<Uint8Array>}
 */
export async function callApp(journal, operator, operation, intent) {
    const op = id(operation);
    const input = structuredClone(intent);
    const { grant, selection, args } = input;
    if (!valid(selection) || !name(selection.scope.member))
        throw new Error('InvalidBinding');
    const saved = await journal.begin(op.slice(), structuredClone(input));
    if (!sameIntent(input, saved.intent))
        throw new ConflictClass();
    /**
     * @type {Uint8Array}
     */
    let request;
    if (saved.request === null) {
        const answer = await operator({ tag: 'AppIssueAsk', values: structuredClone([grant, op, selection, args]) });
        if (answer.tag !== 'AppRequestAnswer')
            throw new Error('InvalidAnswer');
        request = id(answer.value);
        await journal.issued(op, request.slice());
    }
    else {
        request = id(saved.request);
    }
    const result = await operator({ tag: 'AppDispatchAsk', values: [grant, selection, request, args] });
    if (result.tag !== 'AppResultAnswer' || !(result.value instanceof Uint8Array))
        throw new Error('InvalidAnswer');
    return result.value;
}
