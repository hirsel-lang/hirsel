// Bounded board pages (`board.hirsel` `board_page`) and the consumer that navigates them. Each anchor is a
// fresh subscription; the pager shows only the latest requested page once its Complete validates, retires
// every other attempt, and releases the old page first unless overlap is funded. Expected pages are derived
// by hand from the seed, never read back from the Place model.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import type {Access} from '../../client/image.js';
import type {Bound, Coverage} from '../../client/local.js';
import {local, type View, type Viewable} from '../../client/local.js';
import {pageIds, type Card, type Paged, type PageQuery} from './board.ts';
import {Loopback, RealInstallation} from './real-client.ts';
import type {BoardTransport, Installation, Seed} from './transport.ts';

type Open = (s: Seed) => BoardTransport;
export type Request = Readonly<{anchor?: bigint; direction: 'Ascending' | 'Descending'; count: bigint}>;
export type Display =
  | {readonly tag: 'Pending'}
  | {readonly tag: 'Unavailable'; readonly reason: string}
  | {readonly tag: 'Page'; readonly attempt: number; readonly ids: readonly bigint[]; readonly last: bigint | null;
      readonly more: boolean};
/** Deliberately wrong pagers, each of which a law below must catch. */
export type Mutant = 'stale' | 'leak' | 'saved';

interface Attempt {
  readonly n: number;
  readonly request: Request;
  readonly handle: Viewable<PageQuery>;
  readonly view: View<PageQuery>;
  seen?: string;
  changed: number;
}

const P = 7n;
const RW = {read: true, write: true};
const card = (id: bigint): Card => ({card: id, column: 'todo', title: `c${id}`, revision: 1n});
const SEED: Seed = {project: P, cards: [10n, 20n, 30n, 40n].map(card), comments: [[20n, 1n, 'private']],
  roster: {A: RW, B: RW}};

export class Pager {
  private attempts: Attempt[] = [];
  private shown?: Attempt;
  private n = 0;
  private tick = 0;
  private readonly install: Installation;
  private readonly overlap: boolean;
  private readonly mutant?: Mutant;

  constructor(install: Installation, overlap: boolean, mutant?: Mutant) {
    this.install = install; this.overlap = overlap; this.mutant = mutant;
  }

  /** Navigate: a fresh subscription for the new anchor, after releasing what the funding cannot keep. */
  open(request: Request) {
    const keep = this.mutant === 'stale' ? this.attempts : this.overlap && this.shown ? [this.shown] : [];
    for (const a of this.attempts) if (!keep.includes(a)) this.retire(a);
    this.attempts = this.attempts.filter(a => keep.includes(a));
    const handle = this.install.api.boardPage({project: P, count: request.count,
      direction: {tag: request.direction},
      anchor: request.anchor === undefined ? {tag: 'None'} : {tag: 'Some', value: request.anchor}});
    this.attempts.push({n: ++this.n, request, handle, view: local(handle), changed: 0});
  }

  /** What the board shows now; a terminal answer for the latest request retires every other attempt. */
  refresh(): Display {
    for (const a of this.attempts) {
      const seen = JSON.stringify(this.display(a), (_, v) => typeof v === 'bigint' ? `${v}` : v);
      if (seen !== a.seen) { a.seen = seen; a.changed = ++this.tick; }
    }
    if (this.mutant === 'stale') {
      const pages = this.attempts.filter(a => this.display(a).tag === 'Page');
      const newest = pages.sort((x, y) => y.changed - x.changed)[0];
      return newest ? this.display(newest) : {tag: 'Pending'};
    }
    const latest = this.attempts.at(-1);
    if (!latest) return {tag: 'Pending'};
    const now = this.display(latest);
    if (now.tag !== 'Pending') {
      for (const a of this.attempts) if (a !== latest) this.retire(a);
      this.attempts = [latest];
      this.shown = now.tag === 'Page' ? latest : undefined;
      return now;
    }
    return this.shown && this.attempts.includes(this.shown) ? this.display(this.shown) : now;
  }

  coverage(): Coverage | undefined {
    const latest = this.attempts.at(-1);
    return latest && this.install.coverage(latest.handle)?.cards;
  }

  close() {
    for (const a of this.attempts.splice(0)) this.retire(a);
    this.shown = undefined;
  }

  private retire(a: Attempt) {
    if (this.mutant === 'leak') return;
    a.view.close();
  }

  private display(a: Attempt): Display {
    const answer = a.view.read(pageIds, undefined);
    if (answer.tag === 'Unavailable') return {tag: 'Unavailable', reason: answer.reason};
    if (answer.tag !== 'Ready') return {tag: 'Pending'};
    // A saved image is no validated Complete: a revisited page waits for the live answer.
    if (answer.observation.basis.freshness !== 'live' && this.mutant !== 'saved') return {tag: 'Pending'};
    const value = (a.handle as unknown as {value(): Access<Paged>}).value();
    if (value.tag !== 'Ready') return {tag: 'Pending'};
    if (value.value.tag !== 'Shown') return {tag: 'Unavailable', reason: value.value.tag};
    const {last, has_more: more} = value.value.value;
    const ids = answer.observation.value;
    const end = last.tag === 'Some' ? last.value[1] : null;
    if (!valid(a.request, ids, end, last.tag === 'Some' ? last.value[0] : P)) return {tag: 'Unavailable', reason: 'Invalid'};
    return {tag: 'Page', attempt: a.n, ids, last: end, more};
  }
}

// A Complete validates when it is this request's own page: ascending ids, at most `count`, strictly past
// the anchor, with `last` the row nearest the far end in traversal order.
function valid(r: Request, ids: readonly bigint[], last: bigint | null, project: bigint): boolean {
  if (project !== P || BigInt(ids.length) > r.count || ids.some((id, i) => i > 0 && ids[i - 1]! >= id)) return false;
  const past = (id: bigint) => r.anchor === undefined || (r.direction === 'Ascending' ? id > r.anchor : id < r.anchor);
  if (!ids.every(past)) return false;
  const far = r.direction === 'Ascending' ? ids.at(-1) : ids[0];
  return (far ?? null) === last;
}

const page = (ids: readonly bigint[], last: bigint | null, more: boolean) => ({tag: 'Page', ids, last, more});
const shape = (d: Display) => d.tag === 'Page' ? page(d.ids, d.last, d.more) : d;
const asc = (count: bigint, anchor?: bigint): Request => ({anchor, direction: 'Ascending', count});
const desc = (count: bigint, anchor?: bigint): Request => ({anchor, direction: 'Descending', count});
const LAST = (1n << 64n) - 1n;
// A bound over 16-byte card keys, restated as the half-open [Included lo, Excluded hi) it admits. A key of
// those 16 bytes then 0x00 lies just past them, so it admits exactly what their successor key does.
export function bound(b: Bound<Uint8Array>, upper: boolean): readonly [string, number, bigint] | null {
  if (b.tag === 'Unbounded') return null;
  const {key} = b;
  if (key.length !== 16 && !(key.length === 17 && key[16] === 0)) throw new RangeError('CardKey');
  const view = new DataView(key.buffer, key.byteOffset, 16);
  const project = Number(view.getBigUint64(0)), id = view.getBigUint64(8);
  const exact = key.length === 16 && b.tag === (upper ? 'Excluded' : 'Included');
  const [p, k] = exact ? [project, id] : id === LAST ? [project + 1, 0n] : [project, id + 1n];
  return [upper ? 'Excluded' : 'Included', p, k];
}
const spans = (c: Coverage | undefined) => c?.tag !== 'Covered' ? 'opaque'
  : c.spans.map(({lo, hi}) => [bound(lo, false), bound(hi, true)]);

interface Held { readonly views: number; readonly rows: number; readonly bytes: number; readonly staged: number;
  readonly subscriptions: number; readonly interests: number }
async function held(i: Installation): Promise<Held> {
  if (!(i instanceof RealInstallation)) throw new TypeError('RealInstallationRequired');
  const r = await i.resources();
  return {...i.retained(), staged: r.stagedBytes, subscriptions: r.subscriptions, interests: r.interests};
}
const peak = (xs: readonly Held[]) => Object.fromEntries((['views', 'rows', 'bytes', 'staged', 'subscriptions'] as const)
  .map(k => [k, Math.max(...xs.map(x => x[k]))]));

async function footprint(i: Installation) {
  if (!(i instanceof RealInstallation)) throw new TypeError('RealInstallationRequired');
  return {...await held(i), ...await i.footprint()};
}

async function step(pager: Pager, i: Installation) {
  await i.settle();
  return pager.refresh();
}

export function coverWindowLaws(open: Open) {
  test('[hirsel.16] board page: forward and reverse, exact k, k + 1, empty, a deleted anchor and the product maximum',
    async () => {
      const net = open(SEED);
      const a = await net.install('A', 'A');
      const pager = new Pager(a, false);
      const visit = async (r: Request) => { pager.open(r); return shape(await step(pager, a)); };

      assert.deepEqual(await visit(asc(2n)), page([10n, 20n], 20n, true));
      // With a successor the public interval stops at the last visible key; the successor stays private.
      assert.deepEqual(spans(pager.coverage()), [[['Included', 7, 0n], ['Excluded', 7, 21n]]]);
      assert.deepEqual(await visit(asc(2n, 20n)), page([30n, 40n], 40n, false));
      // Exhausted: the whole requested interval, past the anchor through the project's last key.
      assert.deepEqual(spans(pager.coverage()), [[['Included', 7, 21n], ['Excluded', 8, 0n]]]);
      assert.deepEqual(await visit(asc(2n, 40n)), page([], null, false));
      assert.deepEqual(await visit(asc(3n, 20n)), page([30n, 40n], 40n, false));
      // Reverse: traversal from the far end, rows still in Store key order.
      assert.deepEqual(await visit(desc(2n)), page([30n, 40n], 30n, true));
      assert.deepEqual(spans(pager.coverage()), [[['Included', 7, 30n], ['Excluded', 8, 0n]]]);
      assert.deepEqual(await visit(desc(2n, 30n)), page([10n, 20n], 10n, false));
      assert.deepEqual(await visit(desc(1n, LAST)), page([40n], 40n, true));

      const b = await net.install('B', 'B');
      void b.api.removeCard({project: P, card: 20n}).catch(() => {});
      await b.settle();
      assert.deepEqual(await visit(asc(2n, 20n)), page([30n, 40n], 40n, false));
      assert.deepEqual(await visit(desc(2n, 20n)), page([10n], 10n, false));

      assert.deepEqual(await visit(asc(9n)), {tag: 'Unavailable', reason: 'Declined'});
      assert.deepEqual(await visit(asc(0n)), {tag: 'Unavailable', reason: 'Declined'});
      assert.equal(pager.coverage(), undefined);
      const h = await held(a);
      assert.deepEqual([h.views, h.rows, h.subscriptions], [1, 0, 1]);
      pager.close();
      await a.settle();
      assert.deepEqual(await held(a), {views: 0, rows: 0, bytes: 0, staged: 0, subscriptions: 0, interests: 0});
    });

  test('[hirsel.16] live page: insertion in a gap, deletion and refill, a change beyond the probe, a change only to has_more',
    async () => {
      const net = open(SEED);
      const [a, b] = [await net.install('A', 'A'), await net.install('B', 'B')];
      const pager = new Pager(a, false);
      pager.open(asc(2n));
      assert.deepEqual(shape(await step(pager, a)), page([10n, 20n], 20n, true));
      const write = async (call: Promise<unknown>) => { void call.catch(() => {}); await b.settle(); return shape(await step(pager, a)); };

      assert.deepEqual(await write(b.api.addCard({project: P, card: card(15n)})), page([10n, 15n], 15n, true));
      assert.deepEqual(await write(b.api.removeCard({project: P, card: 15n})), page([10n, 20n], 20n, true));
      // 40 lies past the probe at 30: the isolated page receives nothing.
      const frames = a.logs.frames.filter(f => f.dir === 'in').length;
      assert.deepEqual(await write(b.api.moveCard({project: P, card: 40n, column: 'done', expected: 1n})),
        page([10n, 20n], 20n, true));
      assert.equal(a.logs.frames.filter(f => f.dir === 'in').length, frames);
      assert.deepEqual(await write(b.api.removeCard({project: P, card: 30n})), page([10n, 20n], 20n, true));
      assert.deepEqual(await write(b.api.removeCard({project: P, card: 40n})), page([10n, 20n], 20n, false));
      assert.deepEqual(spans(pager.coverage()), [[['Included', 7, 0n], ['Excluded', 8, 0n]]]);
      pager.close();
    });

  test('[hirsel.16] navigation: only the latest validated Complete shows, a cancelled attempt drops, refusal and revocation',
    async t => {
      const facts = await lifecycle(open);
      t.diagnostic(`peaks ${JSON.stringify(facts.peaks)}`);
      assert.deepEqual(facts.shown, LIFECYCLE);
      assert.deepEqual(facts.ends, LIFECYCLE_ENDS);
    });

  test('[hirsel.16] release-first holds one page; funded overlap peaks at both pages and drops back', async t => {
    const facts = await memory(open);
    t.diagnostic(`release-first ${JSON.stringify(facts.release)} overlap ${JSON.stringify(facts.overlap)}`);
    assert.deepEqual(facts.release.peak, {views: 1, rows: 2, bytes: facts.pageBytes.max, staged: facts.release.peak.staged,
      subscriptions: 1});
    assert.deepEqual(facts.release.after, ONE_PAGE(facts.pageBytes.last));
    assert.deepEqual(facts.overlap.peak, {views: 2, rows: 4, bytes: facts.pageBytes.first + facts.pageBytes.second,
      staged: facts.overlap.peak.staged, subscriptions: 2});
    assert.deepEqual(facts.overlap.after, ONE_PAGE(facts.pageBytes.last));
    assert.ok(facts.release.peak.staged > 0 && facts.overlap.peak.staged > 0);
  });

  test('[hirsel.16] mutant pagers: a retired attempt that keeps showing, a page left subscribed on release-first', async () => {
    const stale = await lifecycle(open, 'stale');
    assert.notDeepEqual(stale.shown, LIFECYCLE);
    assert.deepEqual(stale.shown[4], page([30n, 35n], 35n, true));
    const leak = await memory(open, 'leak');
    assert.notDeepEqual(leak.release.after, ONE_PAGE(leak.pageBytes.last));
    assert.equal(leak.release.after.views, 3);
  });

  test('[hirsel.16] revisit after revocation: a saved page never shows while the denial is held, under either funding',
    async () => {
      for (const overlap of [false, true]) assert.deepEqual(await revisit(open, overlap), REVISIT, `overlap ${overlap}`);
      const saved = await revisit(open, false, 'saved');
      assert.deepEqual(saved.held, page([40n, 50n, 60n], 60n, true));
    });

  test('[hirsel.16] cover bounds: a key followed by 0x00 admits what its successor admits, and nothing else passes', () => {
    const key = (project: bigint, id: bigint, ...tail: number[]) => {
      const out = new Uint8Array(16 + tail.length);
      const view = new DataView(out.buffer);
      view.setBigUint64(0, project); view.setBigUint64(8, id);
      out.set(tail, 16);
      return out;
    };
    const at = (tag: 'Included' | 'Excluded', k: Uint8Array): Bound<Uint8Array> => ({tag, key: k});
    for (const hi of [at('Excluded', key(7n, 20n, 0)), at('Excluded', key(7n, 21n)), at('Included', key(7n, 20n))])
      assert.deepEqual(bound(hi, true), ['Excluded', 7, 21n]);
    for (const lo of [at('Included', key(7n, 20n, 0)), at('Included', key(7n, 21n)), at('Excluded', key(7n, 20n))])
      assert.deepEqual(bound(lo, false), ['Included', 7, 21n]);
    assert.deepEqual(bound(at('Excluded', key(7n, 20n)), true), ['Excluded', 7, 20n]);
    assert.deepEqual(bound(at('Excluded', key(7n, LAST, 0)), true), ['Excluded', 8, 0n]);
    assert.equal(bound({tag: 'Unbounded'}, true), null);
    for (const bad of [key(7n, 20n, 1), key(7n, 20n, 0, 0), key(7n, 20n).subarray(0, 15)])
      assert.throws(() => bound(at('Excluded', bad), true), /CardKey/);
  });

  test('[hirsel.16] board accounting: closed pages stay counted as snapshots, an interrupted Piece transfer as assembly',
    async () => {
      const net = new Loopback(SEED);
      try {
        const a = await net.install('A', 'A');
        const pager = new Pager(a, false);
        const shown: number[] = [];
        for (const r of [asc(2n), asc(2n, 20n), desc(2n, 30n)]) {
          pager.open(r);
          assert.equal((await step(pager, a)).tag, 'Page');
          shown.push((await held(a)).bytes);
        }
        pager.close();
        await a.settle();
        const closed = await footprint(a);
        assert.deepEqual([closed.views, closed.rows, closed.bytes, closed.staged], [0, 0, 0, 0]);
        // One snapshot per distinct page, each holding at least the row bytes that page arrived as.
        assert.equal(closed.snapshots, 3);
        assert.ok(closed.snapshotBytes > shown.reduce((x, y) => x + y, 0));

        a.hold(true);
        pager.open(asc(3n));
        await a.settle();
        const count = (a as RealInstallation).pieces(64);
        (a as RealInstallation).send(count - 1);
        await a.settle();
        a.disconnect();
        a.hold(false);
        await a.settle();
        const offline = await footprint(a);
        assert.equal(offline.staged, 0);
        // The open record is the whole Batch, which `count` Pieces of at most 64 bytes carry.
        assert.ok(offline.assemblyBytes > (count - 1) * 64 && offline.assemblyBytes <= count * 64, `${offline.assemblyBytes}`);
        a.connect();
        await a.settle();
        assert.deepEqual(shape(pager.refresh()), page([10n, 20n, 30n], 30n, true));
        assert.equal((await footprint(a)).assemblyBytes, 0);
        pager.close();
      } finally { await net.close(); }
    });
}

const TWELVE: Seed = {project: P, cards: Array.from({length: 12}, (_, i) => card(10n * BigInt(i + 1))), roster: {A: RW, B: RW}};
const REVISIT = {revoked: {tag: 'Unavailable', reason: 'Revoked'}, held: {tag: 'Pending'},
  released: {tag: 'Unavailable', reason: 'Revoked'}};

// Visit two pages, lose read access, then revisit the first page while the Place's denial is held back.
async function revisit(open: Open, overlap: boolean, mutant?: Mutant) {
  const net = open(TWELVE);
  const [a, b] = [await net.install('A', 'A'), await net.install('B', 'B')];
  const pager = new Pager(a, overlap, mutant);
  const visit = async (r: Request) => { pager.open(r); return shape(await step(pager, a)); };
  assert.deepEqual(await visit(asc(3n, 30n)), page([40n, 50n, 60n], 60n, true));
  assert.deepEqual(await visit(desc(3n, 100n)), page([70n, 80n, 90n], 70n, true));
  void b.api.setMember({member: 'A', grant: {read: false, write: false}}).catch(() => {});
  await b.settle();
  const revoked = shape(await step(pager, a));
  a.hold(true);
  const held = await visit(asc(3n, 30n));
  a.hold(false);
  const released = shape(await step(pager, a));
  pager.close();
  return {revoked, held, released};
}

const ONE_PAGE = (bytes: number) => ({views: 1, rows: 2, bytes, staged: 0, subscriptions: 1, interests: 1});
const LIFECYCLE = [
  page([10n, 20n], 20n, true),
  // Navigating with overlap: the old page stays up while the new one is pending.
  page([10n, 20n], 20n, true),
  page([10n, 20n], 20n, true),
  // The cancelled attempt (after 20) never shows; the latest request (before 30) does.
  page([10n, 20n], 10n, false),
  // A card inserted into the cancelled attempt's page leaves the shown page alone.
  page([10n, 20n], 10n, false),
  {tag: 'Unavailable', reason: 'Declined'},
  {tag: 'Unavailable', reason: 'Revoked'},
];
const LIFECYCLE_ENDS = {cancelled: {views: 2, subscriptions: 2}, settled: {views: 1, rows: 2}, declined: {views: 1, rows: 0},
  revoked: {views: 1, rows: 0}, closed: {views: 0, rows: 0, bytes: 0, staged: 0, subscriptions: 0, interests: 0}};

async function lifecycle(open: Open, mutant?: Mutant) {
  const net = open(SEED);
  const [a, b] = [await net.install('A', 'A'), await net.install('B', 'B')];
  const pager = new Pager(a, true, mutant);
  const shown: unknown[] = [], peaks: Held[] = [];
  const write = async (call: Promise<unknown>) => { void call.catch(() => {}); await b.settle(); await a.settle(); };
  pager.open(asc(2n));
  shown.push(shape(await step(pager, a)));
  a.hold(true);
  pager.open(asc(2n, 20n));
  shown.push(shape(await step(pager, a)));
  peaks.push(await held(a));
  pager.open(desc(2n, 30n));
  shown.push(shape(await step(pager, a)));
  const c = await held(a);
  peaks.push(c);
  a.hold(false);
  shown.push(shape(await step(pager, a)));
  const s = await held(a);
  peaks.push(s);
  await write(b.api.addCard({project: P, card: card(35n)}));
  shown.push(shape(pager.refresh()));
  pager.open(asc(9n));
  shown.push(shape(await step(pager, a)));
  const d = await held(a);
  pager.open(asc(2n));
  await step(pager, a);
  await write(b.api.setMember({member: 'A', grant: {read: false, write: false}}));
  shown.push(shape(pager.refresh()));
  const r = await held(a);
  pager.close();
  await a.settle();
  const closed = await held(a);
  return {shown, peaks: peak(peaks), ends: {cancelled: {views: c.views, subscriptions: c.subscriptions},
    settled: {views: s.views, rows: s.rows}, declined: {views: d.views, rows: d.rows}, revoked: {views: r.views, rows: r.rows},
    closed}};
}

// The same three pages under each funding: open, hold the next Complete in staging, deliver it, retire.
async function memory(open: Open, mutant?: Mutant) {
  const run = async (overlap: boolean) => {
    const net = open(SEED);
    const a = await net.install('A', 'A');
    const pager = new Pager(a, overlap, overlap ? undefined : mutant);
    const samples: Held[] = [], bytes: number[] = [];
    for (const r of [asc(2n), asc(2n, 20n), desc(2n, 30n)]) {
      a.hold(true);
      pager.open(r);
      await a.settle();
      samples.push(await held(a));
      a.hold(false);
      await a.settle();
      samples.push(await held(a));
      pager.refresh();
      await a.settle();
      const after = await held(a);
      samples.push(after);
      bytes.push(after.bytes);
    }
    const after = await held(a);
    pager.close();
    await a.settle();
    return {peak: peak(samples), after, bytes, closed: await footprint(a)};
  };
  const release = await run(false), overlap = await run(true);
  const [first, second, last] = overlap.bytes as [number, number, number];
  return {release, overlap, pageBytes: {first, second, last, max: Math.max(first, second, last)}};
}
