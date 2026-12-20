import {equal} from './bindings.js';
import type {Option} from './protocol/codec.js';

export interface AppBinding {
  key: string;
  interface: string;
  identity: Uint8Array;
}

const name = (s: string) => typeof s === 'string' && /^[a-z0-9][a-z0-9_.-]{0,63}$/.test(s);
function valid(binding: AppBinding): boolean {
  return name(binding.key) && name(binding.interface) && binding.identity instanceof Uint8Array &&
    binding.identity.length > 0 && binding.identity.length <= 1024;
}

function compare(a: AppBinding, b: AppBinding): number {
  for (const field of ['key', 'interface'] as const) {
    if (a[field].length !== b[field].length) return a[field].length - b[field].length;
    if (a[field] !== b[field]) return a[field] < b[field] ? -1 : 1;
  }
  // An identity has at most two ULEB length bytes. Compare the first
  // byte (including continuation) before the high group.
  const x = a.identity.length, y = b.identity.length;
  if (x !== y) return Number(x >= 128) - Number(y >= 128) || (x & 127) - (y & 127) || (x >> 7) - (y >> 7);
  for (let i = 0; i < x; i++) {
    if (a.identity[i] !== b.identity[i]) return a.identity[i] - b.identity[i];
  }
  return 0;
}

/** Select within one authenticated member projection, retaining its offer metadata. */
export function selectOffer<T extends AppBinding & {member: string}>(
  member: string, offers: readonly T[], wanted: AppBinding,
): T {
  if (!name(member) || !valid(wanted) || offers.length > 64) throw new Error('InvalidBinding');
  let previous: T | undefined;
  let selected: T | undefined;
  for (const offer of offers) {
    if (offer.member !== member) throw new Error('WrongMember');
    if (!valid(offer)) throw new Error('InvalidBinding');
    if (previous) {
      const order = compare(previous, offer);
      if (order === 0) throw new Error('DuplicateBinding');
      if (order > 0) throw new Error('UnorderedBinding');
    }
    previous = offer;
    if (compare(offer, wanted) === 0) selected = offer;
  }
  if (!selected) throw new Error('MissingBinding');
  return selected;
}

export interface AppScope {
  tenant: string;
  alias: string;
  install_id: Uint8Array;
  revision: Uint8Array;
  root: Uint8Array;
  release: Option<{lineage: Uint8Array; scoped_name: string; version: string; mapping: Uint8Array}>;
  member: string;
  birth: bigint;
  activation: bigint;
  generation: bigint;
  digest: Uint8Array;
}

export interface AppGrant {
  issuer: Uint8Array;
  caller: Uint8Array;
  session: Uint8Array;
  grant: Uint8Array;
  until_ms: bigint;
}

export type AppSelection = AppBinding & {scope: AppScope};
export interface AppIntent {
  grant: AppGrant;
  selection: AppSelection;
  args: Uint8Array;
}

export interface AppJournal {
  /** Atomically insert if absent. Always return the original durable record, even on conflict. */
  begin(operation: Uint8Array, intent: AppIntent): Promise<{intent: AppIntent; request: Uint8Array | null}>;
  /** Commit before resolving. Refuse replacement of a previously saved request. */
  issued(operation: Uint8Array, request: Uint8Array): Promise<void>;
}

export type AppAsk =
  | {tag: 'AppIssueAsk'; values: [AppGrant, Uint8Array, AppSelection, Uint8Array]}
  | {tag: 'AppDispatchAsk'; values: [AppGrant, AppSelection, Uint8Array, Uint8Array]};
export type AppOperator = (ask: AppAsk) => Promise<{tag: 'AppRequestAnswer' | 'AppResultAnswer'; value: Uint8Array}>;

export class ConflictClass extends Error {
  constructor() {
    super('App operation already bound to a different intent');
    this.name = 'ConflictClass';
  }
}

function sameScope(a: AppScope, b: AppScope): boolean {
  const x = a.release, y = b.release;
  return a.tenant === b.tenant && a.alias === b.alias && a.member === b.member &&
    a.birth === b.birth && a.activation === b.activation && a.generation === b.generation &&
    equal(a.install_id, b.install_id) && equal(a.revision, b.revision) && equal(a.root, b.root) &&
    equal(a.digest, b.digest) && x.tag === y.tag && (x.tag === 'None' || (y.tag === 'Some' &&
      x.value.scoped_name === y.value.scoped_name && x.value.version === y.value.version &&
      equal(x.value.lineage, y.value.lineage) && equal(x.value.mapping, y.value.mapping)));
}

function sameIntent(a: AppIntent, b: AppIntent): boolean {
  const x = a.grant, y = b.grant;
  return x.until_ms === y.until_ms && equal(x.issuer, y.issuer) && equal(x.caller, y.caller) &&
    equal(x.session, y.session) && equal(x.grant, y.grant) && sameScope(a.selection.scope, b.selection.scope) &&
    compare(a.selection, b.selection) === 0 && equal(a.args, b.args);
}

function id(bytes: Uint8Array): Uint8Array {
  if (!(bytes instanceof Uint8Array) || bytes.length !== 16) throw new Error('InvalidAppId');
  return new Uint8Array(bytes);
}

/** Resume with the original operation, including when either reply was lost.
 * The authenticated operator must reject on refusal, conflict or uncertainty. */
export async function callApp(
  journal: AppJournal, operator: AppOperator, operation: Uint8Array, intent: AppIntent,
): Promise<Uint8Array> {
  const op = id(operation);
  const input = structuredClone(intent);
  const {grant, selection, args} = input;
  if (!valid(selection) || !name(selection.scope.member)) throw new Error('InvalidBinding');
  const saved = await journal.begin(op.slice(), structuredClone(input));
  if (!sameIntent(input, saved.intent)) throw new ConflictClass();
  let request: Uint8Array;
  if (saved.request === null) {
    const answer = await operator({tag: 'AppIssueAsk', values: structuredClone([grant, op, selection, args])});
    if (answer.tag !== 'AppRequestAnswer') throw new Error('InvalidAnswer');
    request = id(answer.value);
    await journal.issued(op, request.slice());
  } else {
    request = id(saved.request);
  }
  const result = await operator({tag: 'AppDispatchAsk', values: [grant, selection, request, args]});
  if (result.tag !== 'AppResultAnswer' || !(result.value instanceof Uint8Array)) throw new Error('InvalidAnswer');
  return result.value;
}
