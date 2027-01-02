import type {Caller, StreamId} from './protocol/frame.js';
import {arrayBufferView, CorruptState, encodeState, parseRecoveryValue, randomGeneration, sameCaller, streamHex, u64,
  validCaller, type Installation, type Lease, type Snapshot, type Storage, type StreamRecord} from './persistence.js';
import {equal, key as hex} from './image.js';
import {decodeContent, encodeContent, normalizeContent, type SlotCover} from './cover.js';

const utf8Encoder = new TextEncoder();
const utf8Decoder = new TextDecoder();
const verifiedDigests = new WeakMap<Uint8Array, Uint8Array>();

// The queue a saved prefix belongs to. A prefix of one queue never answers for another.
export interface QueueProof {
  readonly caller: Caller; readonly history: {readonly hi: bigint; readonly lo: bigint};
  readonly generation: bigint; readonly token: bigint; readonly stream: StreamId;
}
// `through` is null for Through(None): every decision before position zero.
export interface Progress { readonly proof: QueueProof; readonly through: bigint | null }
export interface Basis {
  readonly deployment: Uint8Array; readonly history: {readonly hi: bigint; readonly lo: bigint};
  readonly branch: number; readonly version: bigint;
}
export interface CodeRef { readonly name: string; readonly digest: Uint8Array; readonly bytes: number }
export interface Artifact { readonly ref: CodeRef; readonly bytes: Uint8Array }

/** Default code-cache bound in bytes when `openPlace` creates offline-enabled `BrowserStorage`. */
export const DEFAULT_CODE_BYTES_MAX = 16 * 1024 * 1024;

/** Builds one verified release `Artifact` from a module name and its bytes. */
export async function releaseArtifact(name: string, bytes: Uint8Array): Promise<Artifact> {
  if (typeof name !== 'string' || !name.length) throw new TypeError('InvalidArtifactName');
  const copy = new Uint8Array(bytes);
  const digest = await sha256(copy);
  verifiedDigests.set(copy, digest);
  return {ref: {name, bytes: copy.length, digest}, bytes: copy};
}

/**
 * Fetches and hashes release modules served under `base` into `Artifact[]` for `offline: {release}`.
 * When `names` is omitted, reads `modules.json` under `base` and hashes every listed file.
 */
export async function fetchRelease(
  base: string | URL,
  names?: readonly string[],
  fetcher: typeof fetch = fetch,
): Promise<Artifact[]> {
  const root = new URL(base);
  let files: readonly string[];
  if (names !== undefined) {
    files = names;
  } else {
    const response = await fetcher(new URL('modules.json', root));
    if (!response.ok) throw new Error(`fetchRelease: modules.json returned HTTP ${response.status}`);
    const parsed: unknown = await response.json();
    if (!Array.isArray(parsed) || parsed.some(item => typeof item !== 'string' || !item.length)) {
      throw new Error('fetchRelease: invalid modules.json');
    }
    files = parsed as string[];
  }
  const unique = [...new Set(files)].sort();
  return Promise.all(unique.map(async name => {
    const response = await fetcher(new URL(name, root));
    if (!response.ok) throw new Error(`fetchRelease: ${name} returned HTTP ${response.status}`);
    return releaseArtifact(name, new Uint8Array(await response.arrayBuffer()));
  }));
}
export type KeptState = 'eligible' | 'suspended' | 'revoked';
// One image record with its keep bit set. The header names its content by digest, so a
// progress-only refresh rewrites the header alone. A revoked header holds no content.
export interface KeptHeader {
  readonly key: string; readonly caller: Caller; readonly pin: bigint; readonly generation: bigint;
  readonly state: KeptState; readonly basis: Basis | null; readonly release: readonly CodeRef[];
  readonly content: {readonly digest: Uint8Array; readonly bytes: number} | null;
  readonly progress: readonly Progress[]; readonly maxBytes: number;
}

// The strict primitives a crash-durable host supplies. Content and code are immutable and named
// by SHA-256, and `put*` returns once the bytes are durable. `swap` replaces the header under `key`
// only when the stored header bytes still equal `expect` (null: none stored), and returns once the
// replacement or deletion is durable. Code lives in a cache of its own bound.
export interface KeptDriver {
  readonly codeBytesMax: number;
  header(key: string): Promise<Uint8Array | null>;
  headers(): Promise<Array<[key: string, bytes: Uint8Array]>>;
  putContent(digest: Uint8Array, bytes: Uint8Array): Promise<void>;
  content(digest: Uint8Array): Promise<Uint8Array | null>;
  hasContent?(digest: Uint8Array): Promise<boolean>;
  contents(): Promise<Map<string, number>>;
  putCode(digest: Uint8Array, bytes: Uint8Array): Promise<void>;
  code(digest: Uint8Array): Promise<Uint8Array | null>;
  hasCode?(digest: Uint8Array): Promise<boolean>;
  codes(): Promise<Map<string, number>>;
  swap(key: string, expect: Uint8Array | null, next: Uint8Array | null): Promise<boolean>;
  // Evicts the least recently stored ordinary snapshots until they hold at most `keep` bytes.
  evictOrdinary(keep: number): Promise<void>;
  deleteContent(digest: string): Promise<void>;
  deleteCode(digest: string): Promise<void>;
  policy(caller: Caller): Promise<OfflinePolicy>;
  setPolicy(caller: Caller, policy: OfflinePolicy): Promise<void>;
}
export type OfflinePolicy = 'allow' | 'locked';

export type PinResult =
  | {tag: 'Ready'; basis: Basis; bytes: number; pin: bigint; unpin: () => Promise<boolean>}
  | {tag: 'Incomplete'; needs: readonly string[]}
  | {tag: 'Capacity'; required: number; available: number}
  | {tag: 'Unsupported'; capability: 'durable-storage' | 'offline-release'}
  | {tag: 'Refused'; reason: string};
// Through holds only while the installation still runs the very queue the proof names.
export type Attestation = {tag: 'Through'; through: bigint | null} | {tag: 'Unattested'};
export interface Restored { readonly proof: QueueProof; readonly through: bigint | null; readonly attestation: Attestation }
export type OpenResult =
  | {tag: 'Saved'; basis: Basis; snapshot: Snapshot; cover: readonly SlotCover[]; progress: readonly Restored[];
     pin: bigint; maxBytes: number; historical: boolean}
  | {tag: 'Unsupported'; capability: 'durable-storage' | 'offline-release'}
  | {tag: 'Refused'; reason: string};

// What the client hands over for a pin: a verified committed image at one basis.
export interface PinRequest {
  readonly key: string; readonly caller: Caller; readonly snapshot: Snapshot; readonly cover: readonly SlotCover[];
  readonly basis: Basis; readonly progress: readonly Progress[]; readonly release: readonly Artifact[];
  // The query's Pinnable max_bytes, or null when its declaration forbids a durable pin.
  readonly maxBytes: number | null; readonly needs: readonly string[];
}
// The authority a commit rechecks under the installation lease.
export interface Authority {
  readonly caller: Caller | null;
  readonly generation: bigint;
}

const magic = [0x48, 0x53, 0x4b, 0x31]; // HSK1
export const digestHex = hex;
export async function sha256(bytes: Uint8Array): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', arrayBufferView(bytes)));
}

export async function encodeHeader(header: KeptHeader): Promise<Uint8Array> {
  const payload = utf8Encoder.encode(encodeState(header));
  const out = new Uint8Array(36 + payload.length);
  out.set(magic); out.set(await sha256(payload), 4); out.set(payload, 36);
  return out;
}
// A header that fails its checksum or its shape is corrupt, never a usable claim.
export async function decodeHeader(bytes: Uint8Array, key: string): Promise<KeptHeader> {
  if (bytes.length < 36 || magic.some((b, i) => bytes[i] !== b)) throw new CorruptState('kept header');
  const payload = bytes.subarray(36);
  if (!equal(await sha256(payload), bytes.subarray(4, 36))) throw new CorruptState('kept header checksum');
  const h = parseRecoveryValue(utf8Decoder.decode(payload)) as KeptHeader;
  if (!validHeader(h, key)) throw new CorruptState('kept header');
  return h;
}
const digest32 = (d: unknown) => d instanceof Uint8Array && d.length === 32;
const count = (n: unknown) => Number.isSafeInteger(n) && (n as number) >= 0;
const token = (n: unknown) => typeof n === 'bigint' && n >= 0n && n < 1n << 128n;
function validHeader(h: KeptHeader, key: string): boolean {
  if (!h || h.key !== key || !validCaller(h.caller) || !token(h.pin) || !u64(h.generation) || !count(h.maxBytes)
      || !['eligible', 'suspended', 'revoked'].includes(h.state) || !Array.isArray(h.release) || !Array.isArray(h.progress)) return false;
  if (h.state === 'revoked') return h.content === null && h.basis === null && h.release.length === 0 && h.progress.length === 0;
  const b = h.basis;
  return !!b && digest32(b.deployment) && u64(b.history?.hi) && u64(b.history?.lo) && count(b.branch) && u64(b.version)
    && !!h.content && digest32(h.content.digest) && count(h.content.bytes) && h.release.length > 0
    && h.release.every(r => typeof r?.name === 'string' && digest32(r.digest) && count(r.bytes))
    && h.progress.every(p => !!p?.proof && validCaller(p.proof.caller) && sameCaller(p.proof.caller, h.caller)
      && u64(p.proof.history?.hi) && u64(p.proof.history?.lo) && token(p.proof.generation) && token(p.proof.token)
      && u64(p.proof.stream?.t) && u64(p.proof.stream?.n) && (p.through === null || u64(p.through)));
}

const sameRelease = (a: readonly CodeRef[], b: readonly CodeRef[]) => a.length === b.length
  && a.every((r, i) => r.name === b[i].name && r.bytes === b[i].bytes && equal(r.digest, b[i].digest));
const proofName = ({history, generation, token, stream}: QueueProof) =>
  `${history.hi}.${history.lo}.${generation}.${token}.${stream.t}.${stream.n}`;

const incRef = (refs: Map<string, number>, key: string): number => {
  const next = (refs.get(key) ?? 0) + 1;
  refs.set(key, next);
  return next;
};
const decRef = (refs: Map<string, number>, key: string): void => {
  const count = refs.get(key);
  if (count === undefined) return;
  if (count <= 1) refs.delete(key);
  else refs.set(key, count - 1);
};
interface KeptUsage {
  bytes: number;
  content: Map<string, number>;
  code: Map<string, number>;
  corrupt: boolean;
}
type HeaderCache = Map<string, {raw: Uint8Array; header: KeptHeader | null}>;

// Kept images of one installation. Content is staged outside the
// installation lease; ownership, scope and generation are rechecked under it before the strict
// pointer swap. A revocation or a suspension is counted before it awaits anything, so a commit
// staged before it can never land after it, and an open waits for it to be durable.
export class KeptImages {
  private revocations = 0;
  private suspensions = 0;
  private invalidating: Promise<void> = Promise.resolve();
  constructor(private readonly storage: Storage, private readonly bytesMax: number,
    private readonly authority: () => Authority | null) {}

  // Moves on every revocation and suspension: a reopen read before a move is never shown after it.
  get epoch(): number { return this.revocations + this.suspensions; }

  private get driver(): KeptDriver | undefined {
    return this.storage.durability === 'crash' ? this.storage.kept : undefined;
  }

  /** The pin a stored record of `key` holds for `caller`, null when none is stored, or 'other' for a
   * record this client cannot claim: corrupt, revoked or another account's. */
  async held(key: string, caller: Caller): Promise<bigint | null | 'other'> {
    const driver = this.driver;
    if (!driver) return null;
    const {header: h} = await this.read(driver, key);
    if (!h) return null;
    return h !== 'corrupt' && h.state !== 'revoked' && sameCaller(h.caller, caller) ? h.pin : 'other';
  }

  pin(request: PinRequest): Promise<PinResult> { return this.store(request, undefined); }
  // An automatic refresh keeps the pin identity, and identical content rewrites the header only.
  // A suspended pin takes a refresh only from a new authorized Complete.
  refresh(request: PinRequest, pin: bigint, complete: boolean): Promise<PinResult> {
    return this.store(request, {pin, complete});
  }

  private async store(request: PinRequest, refresh: {pin: bigint; complete: boolean} | undefined): Promise<PinResult> {
    const driver = this.driver;
    if (!driver) return {tag: 'Unsupported', capability: 'durable-storage'};
    if (request.release.length === 0 || driver.codeBytesMax <= 0) return {tag: 'Unsupported', capability: 'offline-release'};
    if (request.maxBytes === null) return {tag: 'Refused', reason: 'NotPinnable'};
    if (request.needs.length) return {tag: 'Incomplete', needs: request.needs};
    const revocations = this.revocations, suspensions = this.suspensions, scope = this.authority();
    if (!scope?.caller || !sameCaller(scope.caller, request.caller)) return {tag: 'Refused', reason: 'Caller'};
    const content = normalizeContent(request.snapshot, request.cover);
    if (!content) return {tag: 'Refused', reason: 'Cover'};
    const blob = encodeContent(content);
    if (blob.length > request.maxBytes) return {tag: 'Capacity', required: blob.length, available: request.maxBytes};
    const digest = await sha256(blob);
    const digestName = hex(digest);
    for (const {ref, bytes} of request.release) {
      if (bytes.length !== ref.bytes) return {tag: 'Refused', reason: 'CodeDigest'};
      let cached = verifiedDigests.get(bytes);
      if (!cached) {
        cached = await sha256(bytes);
        verifiedDigests.set(bytes, cached);
      }
      if (!equal(cached, ref.digest)) return {tag: 'Refused', reason: 'CodeDigest'};
    }
    const {raw, header: old} = await this.read(driver, request.key);
    // A record this client cannot read is refused, never replaced: only an explicit removal or a
    // revocation deletes it.
    if (old === 'corrupt') return {tag: 'Refused', reason: 'Corrupt'};
    if (refresh && (!old || old.pin !== refresh.pin || old.state === 'revoked')) return {tag: 'Refused', reason: 'Stale'};
    // Only a refresh from a new authorized Complete makes a suspended record eligible again.
    if (old?.state === 'suspended' && !refresh?.complete) return {tag: 'Refused', reason: 'Suspended'};
    const prior = old ?? undefined;
    const next: KeptHeader = {
      key: request.key, caller: request.caller, pin: refresh ? refresh.pin : randomGeneration(),
      generation: prior ? prior.generation + 1n : 0n, state: 'eligible', basis: request.basis,
      release: request.release.map(a => a.ref), content: {digest, bytes: blob.length},
      progress: request.progress, maxBytes: request.maxBytes,
    };
    // A header this client could not read back is never written.
    if (!validHeader(next, request.key)) return {tag: 'Refused', reason: 'Basis'};
    const header = await encodeHeader(next);
    const headerCache: HeaderCache = new Map();
    if (raw) headerCache.set(request.key, {raw, header: prior ?? null});
    const staged = await this.room(driver, digestName, blob.length, header.length, request.release, headerCache);
    if ('result' in staged) return staged.result;
    // Immutable code and content are durable before any header can name them.
    for (const {ref, bytes} of request.release) {
      const present = driver.hasCode ? await driver.hasCode(ref.digest) : await driver.code(ref.digest) !== null;
      if (!present) await driver.putCode(ref.digest, bytes);
    }
    if (!staged.shared) {
      const present = driver.hasContent ? await driver.hasContent(digest) : false;
      if (!present) await driver.putContent(digest, blob);
    }
    let swapped = false;
    let refused: PinResult | undefined;
    const outer = await this.storage.lock('install', true) as Lease;
    let outerReleased = false;
    const releaseOuter = async () => {
      if (!outerReleased) { outerReleased = true; await outer.release(); }
    };
    let keptLease: Lease;
    try { keptLease = await this.storage.lock('kept', true) as Lease; }
    catch (error) { await releaseOuter(); throw error; }
    let sweepPlan: {usage: KeptUsage; contents?: Map<string, number>; codes?: Map<string, number>} | undefined;
    try {
      const state = await this.storage.read(), now = this.authority();
      if (revocations !== this.revocations || !state || state.generation !== scope.generation
          || !sameCaller(state.caller, request.caller)
          || !now?.caller || !sameCaller(now.caller, request.caller)) {
        refused = {tag: 'Refused', reason: 'Revoked'};
      } else if (suspensions !== this.suspensions) {
        refused = {tag: 'Refused', reason: 'Suspended'};
      } else {
        const room = await this.room(driver, digestName, blob.length, header.length, request.release, headerCache);
        if ('result' in room) {
          refused = room.result;
          sweepPlan = {usage: room.usage, codes: room.codes};
        } else {
          // A collection between staging and this lease may have deleted the staged bytes.
          const codes = room.codes;
          for (const {ref, bytes} of request.release) {
            const name = hex(ref.digest);
            if (!codes.has(name)) {
              await driver.putCode(ref.digest, bytes);
              codes.set(name, bytes.length);
            }
          }
          const contents = await driver.contents();
          if (!contents.has(digestName)) {
            await driver.putContent(digest, blob);
            contents.set(digestName, blob.length);
          }
          await driver.evictOrdinary(this.bytesMax - room.peak);
          swapped = await driver.swap(request.key, raw, header);
          if (swapped) {
            if (prior?.content) decRef(room.usage.content, hex(prior.content.digest));
            if (prior) for (const r of prior.release) decRef(room.usage.code, hex(r.digest));
            incRef(room.usage.content, digestName);
            for (const r of next.release) incRef(room.usage.code, hex(r.digest));
          }
          sweepPlan = {usage: room.usage, contents, codes};
        }
      }
    } finally {
      await releaseOuter();
      try {
        if (sweepPlan) await this.sweepFrom(driver, sweepPlan.usage, sweepPlan.contents, sweepPlan.codes);
        else await this.sweep(driver);
      } finally {
        await keptLease.release();
      }
    }
    if (refused) return refused;
    if (!swapped) return {tag: 'Refused', reason: 'Stale'};
    const pin = next.pin;
    return {tag: 'Ready', basis: request.basis, bytes: blob.length, pin, unpin: () => this.unpin(request.key, pin)};
  }

  // Kept records change under their own lease. A commit also holds the installation lease, taken
  // first, so it sees the Caller and generation another process may have changed.
  private async leased<T>(install: boolean, work: () => Promise<T>): Promise<T> {
    const outer = install ? await this.storage.lock('install', true) as Lease : undefined;
    try {
      const lease = await this.storage.lock('kept', true) as Lease;
      try { return await work(); } finally { await lease.release(); }
    } finally { await outer?.release(); }
  }

  private async read(driver: KeptDriver, key: string): Promise<{raw: Uint8Array | null; header: KeptHeader | null | 'corrupt'}> {
    const raw = await driver.header(key);
    if (!raw) return {raw, header: null};
    try { return {raw, header: await decodeHeader(raw, key)}; }
    catch (error) { if (error instanceof CorruptState) return {raw, header: 'corrupt'}; throw error; }
  }

  // Every header and each distinct content blob a header names, charged once.
  private async usage(driver: KeptDriver, cache?: HeaderCache): Promise<KeptUsage> {
    const content = new Map<string, number>(), code = new Map<string, number>();
    let bytes = 0, corrupt = false;
    for (const [key, raw] of await driver.headers()) {
      bytes += raw.length;
      const cached = cache?.get(key);
      let h: KeptHeader | null;
      if (cached && equal(cached.raw, raw)) {
        h = cached.header;
      } else {
        h = await decodeHeader(raw, key).catch(() => null);
        cache?.set(key, {raw, header: h});
      }
      if (!h) { corrupt = true; continue; }
      const d = h.content && hex(h.content.digest);
      if (d && incRef(content, d) === 1) bytes += h.content!.bytes;
      for (const r of h.release) incRef(code, hex(r.digest));
    }
    return {bytes, content, code, corrupt};
  }

  // Capacity at the peak, with both generations and the new bytes present. Ordinary snapshots
  // are evictable; a promised pin never is. Code is bounded by its own cache limit.
  private async room(driver: KeptDriver, digestName: string, blob: number, header: number,
    release: readonly Artifact[], cache?: HeaderCache): Promise<
      {peak: number; shared: boolean; usage: KeptUsage; codes: Map<string, number>}
      | {result: PinResult; usage: KeptUsage; codes?: Map<string, number>}> {
    const use = await this.usage(driver, cache), shared = use.content.has(digestName);
    const fresh = header + (shared ? 0 : blob);
    if (use.bytes + fresh > this.bytesMax) {
      return {result: {tag: 'Capacity', required: fresh, available: Math.max(0, this.bytesMax - use.bytes)}, usage: use};
    }
    const codes = await driver.codes();
    let code = 0, needed = 0;
    for (const d of use.code.keys()) code += codes.get(d) ?? 0;
    const added = new Set<string>();
    for (const {ref} of release) {
      const name = hex(ref.digest);
      if (use.code.has(name) || added.has(name)) continue;
      added.add(name); needed += ref.bytes;
    }
    if (code + needed > driver.codeBytesMax) {
      return {result: {tag: 'Capacity', required: needed, available: Math.max(0, driver.codeBytesMax - code)}, usage: use, codes};
    }
    return {peak: use.bytes + fresh, shared, usage: use, codes};
  }

  // Deletes content and code no header names. It runs after every swap, so a crash between a
  // swap and its collection leaves only unreferenced bytes for the next one.
  async collect(driver = this.driver): Promise<void> {
    if (driver) await this.leased(false, () => this.sweep(driver));
  }
  private async sweep(driver: KeptDriver): Promise<void> {
    await this.sweepFrom(driver, await this.usage(driver));
  }
  private async sweepFrom(driver: KeptDriver, use: KeptUsage,
    contents?: Map<string, number>, codes?: Map<string, number>): Promise<void> {
    // A corrupt header could name anything; keep every blob until it is resolved.
    if (use.corrupt) return;
    for (const name of (contents ?? await driver.contents()).keys()) if (!use.content.has(name)) await driver.deleteContent(name);
    for (const name of (codes ?? await driver.codes()).keys()) if (!use.code.has(name)) await driver.deleteCode(name);
  }

  // Releases the pin `pin` names, and nothing else: a newer pin of the same key keeps its record.
  async unpin(key: string, pin: bigint): Promise<boolean> {
    const driver = this.driver;
    if (!driver) return false;
    const removed = await this.leased(false, async () => {
      const {raw, header: h} = await this.read(driver, key);
      return !!h && h !== 'corrupt' && h.pin === pin && h.state !== 'revoked' && await driver.swap(key, raw, null);
    });
    if (removed) await this.collect(driver);
    return removed;
  }

  // A server Reset, an ambiguous invalidation or lost history: every eligible pin of `caller` is
  // durably suspended before the invalidation is published, so no later transport loss reopens it.
  suspend(caller: Caller | null): Promise<void> {
    this.suspensions++;
    const driver = this.driver;
    if (!driver || !caller) return Promise.resolve();
    return this.invalidate(() => this.rewrite(driver,
      h => sameCaller(h.caller, caller) && h.state === 'eligible' ? {...h, state: 'suspended'} : undefined, 'keep'));
  }

  private invalidate(work: () => Promise<void>): Promise<void> {
    const done = this.invalidating.then(work);
    this.invalidating = done.catch(() => {});
    return done;
  }

  // An account change, Unbound or BindingRevoked: every kept record becomes a tombstone before this
  // resolves. The count moves first, so a staged commit cannot follow it.
  revoke(): Promise<void> {
    this.revocations++;
    const driver = this.driver;
    if (!driver) return Promise.resolve();
    return this.invalidate(async () => {
      await this.rewrite(driver, h => h.state === 'revoked' ? undefined : tombstone(h), 'delete');
      await this.collect(driver);
    });
  }

  // The Place withdrew one interest's scope: `caller`'s record of `key` becomes a tombstone, which a
  // reopen refuses and never answers with the ordinary snapshot. A commit staged against the old
  // header loses its swap. A record this client cannot read is left for a revocation.
  withdraw(key: string, caller: Caller): Promise<void> {
    const driver = this.driver;
    if (!driver) return Promise.resolve();
    return this.invalidate(async () => {
      const changed = await this.leased(false, async () => {
        const {raw, header: h} = await this.read(driver, key);
        if (!h || h === 'corrupt' || h.state === 'revoked' || !sameCaller(h.caller, caller)) return false;
        return driver.swap(key, raw, await encodeHeader(tombstone(h)));
      });
      if (changed) await this.collect(driver);
    });
  }

  // A header this client cannot read is kept as it is, except by a revocation: no record of an
  // unknown account may outlive one.
  private rewrite(driver: KeptDriver, change: (h: KeptHeader) => KeptHeader | undefined, unreadable: 'keep' | 'delete'): Promise<void> {
    return this.leased(false, async () => {
      for (const [key, bytes] of await driver.headers()) {
        const h = await decodeHeader(bytes, key).catch(() => null);
        const next = h ? change(h) : unreadable === 'delete' ? null : undefined;
        if (next !== undefined) await driver.swap(key, bytes, next && await encodeHeader(next));
      }
    });
  }

  // The device policy for reopening `caller`'s kept images offline. Locking keeps the records;
  // removal deletes them strictly.
  async setOffline(caller: Caller, policy: OfflinePolicy): Promise<void> {
    await this.driver?.setPolicy(caller, policy);
  }
  async remove(caller: Caller): Promise<void> {
    const driver = this.driver;
    if (!driver) return;
    await this.leased(false, async () => {
      for (const [key, bytes] of await driver.headers()) {
        const h = await decodeHeader(bytes, key).catch(() => null);
        if (h && sameCaller(h.caller, caller)) await driver.swap(key, bytes, null);
      }
    });
    await this.collect(driver);
  }

  async list(caller: Caller): Promise<KeptHeader[]> {
    const driver = this.driver, out: KeptHeader[] = [];
    for (const [key, bytes] of await driver?.headers() ?? []) {
      const h = await decodeHeader(bytes, key).catch(() => null);
      if (h && sameCaller(h.caller, caller) && h.state !== 'revoked') out.push(h);
    }
    return out;
  }

  // Cold offline open: the verified code of `release` and the saved data must both match, and the
  // device policy must permit this Caller. Nothing is written. `state` supplies the settled
  // cursors: a saved prefix behind one of them is historical.
  async open(key: string, caller: Caller, release: readonly CodeRef[], state: Installation | null): Promise<OpenResult> {
    const driver = this.driver;
    if (!driver) return {tag: 'Unsupported', capability: 'durable-storage'};
    if (driver.codeBytesMax <= 0) return {tag: 'Unsupported', capability: 'offline-release'};
    // A suspension or revocation already started is durable before anything is read.
    await this.invalidating;
    if (await driver.policy(caller) !== 'allow') return {tag: 'Refused', reason: 'Policy'};
    const {header: h} = await this.read(driver, key);
    if (!h) return {tag: 'Refused', reason: 'NotKept'};
    if (h === 'corrupt') return {tag: 'Refused', reason: 'Corrupt'};
    const scope = this.authority();
    if (!sameCaller(h.caller, caller) || !state || !sameCaller(state.caller, caller)) return {tag: 'Refused', reason: 'Caller'};
    if (h.state !== 'eligible') return {tag: 'Refused', reason: h.state === 'revoked' ? 'Revoked' : 'Suspended'};
    if (!sameRelease(h.release, release)) return {tag: 'Refused', reason: 'Release'};
    for (const ref of h.release) {
      const code = await driver.code(ref.digest);
      if (!code) return {tag: 'Refused', reason: 'CodeMissing'};
      if (code.length !== ref.bytes || !equal(await sha256(code), ref.digest)) return {tag: 'Refused', reason: 'CodeCorrupt'};
    }
    const blob = await driver.content(h.content!.digest);
    if (!blob) return {tag: 'Refused', reason: 'DataMissing'};
    if (blob.length !== h.content!.bytes || !equal(await sha256(blob), h.content!.digest)) return {tag: 'Refused', reason: 'DataCorrupt'};
    const content = decodeContent(blob);
    if (!content) return {tag: 'Refused', reason: 'DataCorrupt'};
    const byStream = new Map<string, StreamRecord>();
    for (const record of Object.values(state.streams)) if (record.id) byStream.set(streamHex(record.id), record);
    const progress = h.progress.map(p => restore(p, state, byStream));
    const historical = progress.some(p => p.attestation.tag === 'Unattested') || behind(h, caller, state);
    return {tag: 'Saved', basis: h.basis!, snapshot: content.snapshot, cover: content.cover, progress, pin: h.pin, maxBytes: h.maxBytes, historical};
  }
}

// A revoked record keeps its key, owner and pin identity and nothing it could reopen.
const tombstone = (h: KeptHeader): KeptHeader => ({key: h.key, caller: h.caller, pin: h.pin, generation: h.generation + 1n,
  state: 'revoked', basis: null, release: [], content: null, progress: [], maxBytes: h.maxBytes});

// A saved prefix is attested only by the same Caller, history, generation, token and stream.
function restore(p: Progress, state: Installation, byStream: ReadonlyMap<string, StreamRecord>): Restored {
  const record = byStream.get(streamHex(p.proof.stream));
  const q = record?.ordered;
  const same = !!q && !!record && sameCaller(record.caller, p.proof.caller) && state.generation === p.proof.generation
    && q.history.hi === p.proof.history.hi && q.history.lo === p.proof.history.lo && q.token === p.proof.token;
  return {proof: p.proof, through: p.through, attestation: same ? {tag: 'Through', through: p.through} : {tag: 'Unattested'}};
}

// Only a settled Some(p) of this Caller's queues creates a catch-up obligation; a saved prefix
// that is missing or behind it makes the image historical.
function behind(h: KeptHeader, caller: Caller, state: Installation): boolean {
  const saved = new Map(h.progress.map(p => [proofName(p.proof), p.through]));
  for (const record of Object.values(state.streams)) {
    const q = record.ordered;
    if (!q || q.settled === undefined || !record.id || !sameCaller(record.caller, caller)) continue;
    const through = saved.get(proofName({caller, history: q.history, generation: state.generation, token: q.token, stream: record.id}));
    if (through === undefined || through === null || through < q.settled) return true;
  }
  return false;
}
