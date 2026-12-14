// Receive-limit laws (`hirsel.17`), run through the `LimitedTransport` seam. `board.test.ts` imports this module.
// Every expected size is measured relative to a funded receiver of the same image, never read from the model.
// With `BOARD_LIMITS=<path>` the run also writes per-instance wire counters for each scenario.
import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import {after, afterEach, test} from 'node:test';
import {local} from '../../client/local.js';
import {boardRules, cardAt, cardIds, tallyRules, tallyValue, type Card, type Move, type Rename} from './board.ts';
import {CEILING, Synthetic, type Mutants} from './synthetic.ts';
import {ROOM, type Installation, type LimitedInstallation, type LimitedTransport, type Seed} from './transport.ts';

// `hirsel.17` switch point: the modelled kernel stands in until the canonical schema, vectors and SDK cut land.
// Then `limited` opens the real client on a Place that reads `max_record_bytes` from Hello.
const opened: LimitedTransport[] = [];
const limited = (s: Seed, mutants?: Mutants): LimitedTransport => {
  const net = new Synthetic(s, mutants);
  opened.push(net);
  return net;
};
afterEach(async () => { for (const t of opened.splice(0)) await t.close(); });
const settled = (...is: Installation[]) => Promise.all(is.map(i => i.settle())).then(() => {});

const P = 7n;
const RW = {read: true, write: true};
const card = (id: bigint, column: string, title: string): Card => ({card: id, column, title, revision: 1n});
const BOARD0 = [card(41n, 'todo', 'Spec'), card(42n, 'todo', 'Wire'), card(43n, 'doing', 'Ship'), card(44n, 'done', 'Docs')];
const seed = (cards: readonly Card[] = BOARD0): Seed =>
  ({project: P, cards, tallies: [{counter: 1n, value: 4n}], roster: {A: RW, B: RW}});
function quiet<P extends Promise<unknown>>(call: P): P {
  call.catch(() => {});
  return call;
}
const submit = (i: Installation, edit: Move | Rename) =>
  quiet('column' in edit ? i.api.moveCard(edit) : i.api.renameCard(edit));
function ready<T>(answer: {readonly tag: string; readonly observation?: {readonly value: T}}): T {
  if (answer.tag !== 'Ready') assert.fail(`expected Ready, got ${answer.tag}`);
  return answer.observation!.value;
}
async function idle(i: Installation) {
  assert.deepEqual(await i.resources(), {subscriptions: 0, interests: 0, observers: 0, leases: 0, stagedBytes: 0, outbox: 0});
}

const counted: object[] = [];
/** Records the counters of each named instance, for the run that is not a mutant control. */
function record(net: LimitedTransport, id: string, mutants: Mutants | undefined,
  subs: Readonly<Record<string, readonly [LimitedInstallation, object]>>) {
  if (mutants) return;
  counted.push({case: id, area: 'receive_limit', executed: true, source: net.source,
    subs: Object.entries(subs).map(([sub, [i, handle]]) => ({sub, installation: i.name, ...i.counters(handle)}))});
}
after(() => {
  const path = process.env.BOARD_LIMITS;
  if (path) writeFileSync(path, counted.map(o => JSON.stringify(o) + '\n').join(''));
});

const KiB = 1024;
const BIG = 900n;
const bigCard = (n: number) => card(BIG, 'todo', 'x'.repeat(n));
const subscribes = (i: Installation) => i.logs.frames.filter(f => f.dir === 'out' && f.phase === 'subscribe').length;
const tag = (answer: {readonly tag: string}) => answer.tag;

/** A board whose project image encodes to exactly `bytes` in its Complete, as a funded receiver measures it. */
async function sized(bytes: number): Promise<Seed> {
  const measure = async (n: number) => {
    const net = limited(seed([...BOARD0, bigCard(n)]));
    const a = await net.install('Probe', 'A');
    const handle = a.api.boardAll({project: P});
    const view = local(handle, boardRules(a.api));
    await settled(a);
    view.close();
    return a.recordBytes(handle)!;
  };
  const n = bytes - await measure(0);
  // Each title byte is one encoded byte, so the probe lands exactly.
  assert.equal(await measure(n), bytes);
  return seed([...BOARD0, bigCard(n)]);
}

async function boundary(mutants?: Mutants) {
  const S = 300 * KiB;
  const board = await sized(S);
  for (const frame of [undefined, 64 * KiB]) {
    const net = limited(board, mutants);
    const peers = await Promise.all([S - 1, S, S + 1].map((offer, i) => net.install(`L${i}`, 'A', offer)));
    for (const peer of peers) peer.hold(true);
    const handles = peers.map(peer => peer.api.boardAll({project: P}));
    const views = handles.map((h, i) => local(h, boardRules(peers[i]!.api)));
    await settled(...peers);
    for (const [i, peer] of peers.entries()) {
      if (frame === undefined) { peer.release('all'); continue; }
      const count = peer.pieces(frame);
      peer.send(count - 1);
      await settled(peer);
      assert.equal(tag(views[i]!.read(cardIds, undefined)), 'Pending');
      peer.send(1);
    }
    await settled(...peers);
    const [under, exact, over] = peers.map((peer, i) => ({ended: peer.ended(handles[i]!), bytes: peer.recordBytes(handles[i]!),
      title: tag(views[i]!.read(cardIds, undefined)) === 'Ready' ? ready(views[i]!.read(cardAt, BIG))?.title.length : undefined}));
    assert.deepEqual(under, {ended: ROOM, bytes: undefined, title: undefined});
    assert.equal(tag(views[0]!.read(cardIds, undefined)), 'Ended');
    for (const fit of [exact, over]) assert.deepEqual(fit, {ended: undefined, bytes: S, title: board.cards.at(-1)!.title.length});
    record(net, '4744-B2', mutants, Object.fromEntries(['under', 'exact', 'over'].map((k, i) =>
      [`${k}${frame ? '_pieces' : ''}`, [peers[i]!, handles[i]!] as const])));
    for (const view of views) view.close();
    for (const peer of peers) assert.equal((await peer.resources()).stagedBytes, 0);
  }
}

test('[synthetic] receive limit: a Complete one byte over the offer is refused, at and under it arrives, in one frame and in Pieces', () => boundary());

async function mixed(mutants?: Mutants) {
  const net = limited(await sized(300 * KiB), mutants);
  const small = await net.install('S', 'A', 256 * KiB), large = await net.install('L', 'B');
  const tallyHandle = small.api.boardTally(1n);
  const tally = local(tallyHandle, tallyRules(small.api));
  await settled(small);
  small.hold(true);
  quiet(small.api.increment({counter: 1n, by: 1n}));
  const handle = small.api.boardAll({project: P});
  const refused = local(handle, boardRules(small.api));
  const sizes: (number | string)[] = [];
  const largeHandle = large.api.boardAll({project: P});
  const shared = local(largeHandle, boardRules(large.api));
  const stop = shared.watch(cardIds, undefined, answer => { sizes.push(answer.tag === 'Ready' ? answer.observation.value.length : answer.tag); });
  await settled(small, large);
  small.hold(false);
  await settled(small, large);

  assert.equal(small.ended(handle), ROOM);
  assert.equal(tag(refused.read(cardIds, undefined)), 'Ended');
  assert.equal(ready(tally.read(tallyValue, 1n)), 5n);
  assert.deepEqual([small.outbox(), small.failures(), small.logs.connects], [[], [], []]);
  // The funded peer never saw part of the image: every callback has none or all five cards.
  assert.ok(sizes.every(n => n === 'Pending' || n === 5), `partial image ${sizes}`);
  assert.equal(ready(shared.read(cardAt, BIG))?.card, BIG);

  quiet(large.api.increment({counter: 1n, by: 1n}));
  submit(large, {project: P, card: 41n, column: 'doing', expected: 1n});
  await settled(small, large);
  assert.equal(ready(tally.read(tallyValue, 1n)), 6n);
  assert.equal(ready(shared.read(cardAt, 41n))?.column, 'doing');
  assert.equal(tag(refused.read(cardIds, undefined)), 'Ended');
  assert.equal(subscribes(small), 2);
  assert.deepEqual(small.logs.connects, []);

  // A fresh explicit subscription is allowed and is judged again on its own.
  const again = small.api.boardAll({project: P});
  const fresh = local(again, boardRules(small.api));
  await settled(small);
  assert.equal(subscribes(small), 3);
  assert.equal(small.ended(again), ROOM);
  record(net, '4744-B1', mutants, {small_board: [small, handle], small_tally: [small, tallyHandle], small_fresh: [small, again],
    large_board: [large, largeHandle]});
  stop();
  for (const view of [tally, refused, shared, fresh]) view.close();
  await settled(small, large);
  await idle(small);
}

test('[synthetic] receive limit: a 300 KiB image ends only the 256 KiB receiver\'s subscription; a funded peer takes it whole', () => mixed());

async function zero() {
  const net = limited(seed());
  const funded = await net.install('F', 'B');
  const empty = funded.api.boardTally(99n);
  const probe = local(empty, tallyRules(funded.api));
  await settled(funded);
  assert.equal(ready(probe.read(tallyValue, 99n)), undefined);
  const envelope = funded.recordBytes(empty)!;
  probe.close();
  const subs: Record<string, readonly [LimitedInstallation, object]> = {};
  for (const [offer, admitted] of [[0, false], [envelope - 1, false], [envelope, true]] as const) {
    const z = await net.install(`Z${offer}`, 'A', offer);
    const handle = z.api.boardTally(99n);
    const view = local(handle, tallyRules(z.api));
    await settled(z);
    assert.deepEqual([tag(view.read(tallyValue, 99n)), z.ended(handle)], admitted ? ['Ready', undefined] : ['Ended', ROOM]);
    subs[`empty_at_${offer}`] = [z, handle];
    view.close();
  }
  const z = await net.install('Z', 'A', 0);
  const board = z.api.boardAll({project: P});
  const view = local(board, boardRules(z.api));
  quiet(z.api.increment({counter: 1n, by: 1n}));
  await settled(z);
  assert.equal(tag(view.read(cardIds, undefined)), 'Ended');
  assert.deepEqual([z.outbox(), z.failures()], [[], []]);
  assert.deepEqual((await net.effects()).at(-1), {intent: 'z1', op: 1});
  record(net, '4744-B3', undefined, {...subs, zero_board: [z, board]});
  view.close();
  await settled(z);
  await idle(z);
}

test('[synthetic] receive limit: a zero offer admits no Complete, not even an empty one, and calls still decide', () => zero());

async function beside(mutants?: Mutants) {
  const S = 300 * KiB;
  const net = limited(await sized(S), mutants);
  const e = await net.install('E', 'A', S);
  e.hold(true);
  const tally = local(e.api.boardTally(1n), tallyRules(e.api));
  quiet(e.api.increment({counter: 1n, by: 1n}));
  const handle = e.api.boardAll({project: P});
  const view = local(handle, boardRules(e.api));
  await settled(e);
  e.release('all');
  await settled(e);
  assert.deepEqual([e.ended(handle), e.recordBytes(handle)], [undefined, S]);
  assert.deepEqual(ready(view.read(cardIds, undefined)), [41n, 42n, 43n, 44n, BIG]);
  assert.equal(ready(tally.read(tallyValue, 1n)), 5n);
  record(net, '4744-B2', mutants, {exact_beside_round: [e, handle]});
  view.close();
  tally.close();
}

test('[synthetic] receive limit: an image exactly at the offer still arrives beside a nonempty Round and a sibling Complete', () => beside());

async function growth(mutants?: Mutants) {
  const net = limited(seed(), mutants);
  const owner = await net.install('O', 'owner');
  const small = await net.install('S', 'A', 256 * KiB), large = await net.install('L', 'B');
  const [hs, hl] = [small, large].map(i => i.api.boardAll({project: P}));
  const [vs, vl] = [local(hs!, boardRules(small.api)), local(hl!, boardRules(large.api))];
  await settled(owner, small, large);
  const first = small.recordBytes(hs!)!;
  assert.ok(first < 256 * KiB);

  // Deltas may carry the image past the offer; only a Complete is bounded by it.
  quiet(owner.api.addCard({project: P, card: bigCard(300 * KiB)}));
  await settled(owner, small, large);
  for (const v of [vs, vl]) assert.deepEqual(ready(v!.read(cardIds, undefined)), [41n, 42n, 43n, 44n, BIG]);
  assert.equal(small.recordBytes(hs!), first);

  small.hold(true);
  small.repair();
  await settled(small);
  assert.equal(tag(vs!.read(cardIds, undefined)), 'Repairing');
  small.hold(false);
  await settled(small);
  assert.deepEqual([small.ended(hs!), tag(vs!.read(cardIds, undefined))], [ROOM, 'Ended']);

  large.hold(true);
  large.repair();
  const count = large.pieces(64 * KiB);
  assert.ok(count >= 5);
  large.send(count - 1);
  await settled(large);
  assert.equal(tag(vl!.read(cardIds, undefined)), 'Repairing');
  assert.ok((await large.resources()).stagedBytes > 300 * KiB);
  large.disconnect();
  assert.equal((await large.resources()).stagedBytes, 0);
  large.offer(256 * KiB);
  large.hold(false);
  large.connect();
  await settled(large);
  assert.deepEqual([large.ended(hl!), tag(vl!.read(cardIds, undefined))], [ROOM, 'Ended']);
  assert.equal((await large.resources()).stagedBytes, 0);

  // The offer is recomputed on every connect, so a funded reconnect takes a fresh subscription whole.
  large.disconnect();
  large.offer(CEILING);
  large.connect();
  const again = local(large.api.boardAll({project: P}), boardRules(large.api));
  await settled(large);
  assert.equal(ready(again.read(cardAt, BIG))?.title.length, 300 * KiB);
  assert.deepEqual([subscribes(small), subscribes(large), small.logs.connects.length, large.logs.connects.length], [1, 2, 0, 2]);
  record(net, '4744-B4', mutants, {small_repair: [small, hs!], large_smaller_reconnect: [large, hl!]});
  for (const view of [vs, vl, again]) view!.close();
  await settled(small, large);
  await idle(small);
  await idle(large);
}

test('[synthetic] receive limit: Deltas grow past the offer, a forced repair is refused, a cancelled Piece transfer and a smaller reconnect show nothing stale', () => growth());

test('[synthetic] receive-limit kernels that admit off by one, pack a Round beside, close, retry or keep a stale image each fail a law', async () => {
  await assert.rejects(boundary({offByOne: true}), assert.AssertionError);
  await assert.rejects(beside({packed: true}), assert.AssertionError);
  await assert.rejects(mixed({closeOnRoom: true}), assert.AssertionError);
  await assert.rejects(mixed({retryRoom: true}), assert.AssertionError);
  await assert.rejects(growth({staleOnRoom: true}), assert.AssertionError);
});
