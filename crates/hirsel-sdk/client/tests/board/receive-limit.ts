// Receive-limit laws (`hirsel.17`), run through the `LimitedTransport` seam. `board.test.ts` imports this module.
// Every expected size is measured relative to a funded receiver of the same image, never read from the model.
// With `BOARD_LIMITS=<path>` the run also writes per-instance wire counters for each scenario.
import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import {after, afterEach, test} from 'node:test';
import {pathToFileURL} from 'node:url';
import {local} from '../../client/local.js';
import {boardRules, cardAt, cardIds, tallyRules, tallyValue, type Card, type Move, type Rename} from './board.ts';
import {Loopback} from './real-client.ts';
import {assertServed, Hirsel17, served} from './hirsel17.ts';
import {CEILING, Synthetic, type Mutants} from './synthetic.ts';
import {ROOM, type Installation, type LimitedInstallation, type LimitedTransport, type Seed} from './transport.ts';

const place = served();
type Open = (s: Seed, mutants?: Mutants) => LimitedTransport;
const opened: LimitedTransport[] = [];
const track = (net: LimitedTransport) => (opened.push(net), net);
const loopback: Open = s => track(new Loopback(s, undefined, true));
const synthetic: Open = (s, mutants) => track(new Synthetic(s, mutants));
const restart = (i: LimitedInstallation) => i.restart() as Promise<LimitedInstallation>;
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
  if (answer.tag !== 'Ready') assert.fail(`expected Ready, got ${JSON.stringify(answer, (_, v) => typeof v === 'bigint' ? String(v) : v)}`);
  return answer.observation!.value;
}
async function idle(i: Installation) {
  assert.deepEqual(await i.resources(), {subscriptions: 0, interests: 0, observers: 0, leases: 0, stagedBytes: 0, outbox: 0});
}

const counted: {case: string; source: string; area: string; executed: boolean; subs: object[]}[] = [];
/** Records the counters of each named instance, for the run that is not a mutant control. */
function record(net: LimitedTransport, id: string, mutants: Mutants | undefined,
  subs: Readonly<Record<string, readonly [LimitedInstallation, object]>>) {
  if (mutants) return;
  counted.push({case: id, area: 'receive_limit', executed: true, source: net.source,
    subs: Object.entries(subs).map(([sub, [i, handle]]) => ({sub, installation: i.name, ...i.counters(handle)}))});
}
after(() => {
  if (place) assertServed();
  const path = process.env.BOARD_LIMITS;
  if (!path && import.meta.url !== pathToFileURL(process.argv[1]!).href) return;
  assert.ok(counted.length, 'No receive-limit cases executed');
  if (place) {
    assert.deepEqual(counted.map(c => c.case).sort(), ['RL-B1', 'RL-B2', 'RL-B4']);
    assert.ok(counted.every(c => c.source === 'hirsel.17'));
  }
  if (path) writeFileSync(path, counted.map(o => JSON.stringify(o) + '\n').join(''));
});

const KiB = 1024;
const BIG = 900n;
const bigCard = (n: number) => card(BIG, 'todo', 'x'.repeat(n));
const subscribes = (i: Installation) => i.logs.frames.filter(f => f.dir === 'out' && f.phase === 'subscribe').length;
const tag = (answer: {readonly tag: string}) => answer.tag;

/** A board whose project image encodes to exactly `bytes` in its Complete, as a funded receiver measures it. */
async function sized(limited: Open, bytes: number): Promise<Seed> {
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

async function boundary(limited: Open, mutants?: Mutants) {
  const S = 300 * KiB;
  const board = await sized(limited, S);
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
    record(net, 'RL-B2', mutants, Object.fromEntries(['under', 'exact', 'over'].map((k, i) =>
      [`${k}${frame ? '_pieces' : ''}`, [peers[i]!, handles[i]!] as const])));
    for (const view of views) view.close();
    for (const peer of peers) assert.equal((await peer.resources()).stagedBytes, 0);
  }
}

async function mixed(limited: Open, mutants?: Mutants) {
  const net = limited(await sized(limited, 300 * KiB), mutants);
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
  record(net, 'RL-B1', mutants, {small_board: [small, handle], small_tally: [small, tallyHandle], small_fresh: [small, again],
    large_board: [large, largeHandle]});
  stop();
  for (const view of [tally, refused, shared, fresh]) view.close();
  await settled(small, large);
  await idle(small);
}

async function zero(limited: Open) {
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
  record(net, 'RL-B3', undefined, {...subs, zero_board: [z, board]});
  view.close();
  await settled(z);
  await idle(z);
}

async function beside(limited: Open, mutants?: Mutants) {
  const S = 300 * KiB;
  const net = limited(await sized(limited, S), mutants);
  // The image's own Batch carries the Round that proves the decided call. A funded twin run unheld measures it.
  const run = async (i: LimitedInstallation, held: boolean) => {
    i.hold(held);
    const tally = local(i.api.boardTally(1n), tallyRules(i.api));
    quiet(i.api.increment({counter: 1n, by: 1n}));
    await settled(i);
    const handle = i.api.boardAll({project: P});
    return {handle, tally, view: local(handle, boardRules(i.api))};
  };
  const twin = await net.install('T', 'A');
  const measured = await run(twin, false);
  await settled(twin);
  const own = twin.recordBytes(measured.handle)!;
  // The real Place counts the Round in the image's own Batch; the modelled kernel leaves it out.
  if (net.source !== 'synthetic') assert.ok(own > S, `Round counted: ${own} > ${S}`);

  const e = await net.install('E', 'A', own);
  const {handle, tally, view} = await run(e, true);
  await settled(e);
  e.release('all');
  await settled(e);
  assert.deepEqual([e.ended(handle), e.recordBytes(handle)], [undefined, own]);
  assert.deepEqual(ready(view.read(cardIds, undefined)), [41n, 42n, 43n, 44n, BIG]);
  assert.equal(ready(tally.read(tallyValue, 1n)), 6n);
  record(net, 'RL-B2', mutants, {exact_beside_round: [e, handle]});
  for (const v of [view, tally, measured.view, measured.tally]) v.close();
}

async function growth(limited: Open, mutants?: Mutants) {
  const net = limited(seed(), mutants);
  const owner = await net.install('O', 'owner');
  let large = await net.install('L', 'B');
  const small = await net.install('S', 'A', 256 * KiB);
  const [hs, hl] = [small, large].map(i => i.api.boardAll({project: P}));
  const [vs, vl] = [local(hs!, boardRules(small.api)), local(hl!, boardRules(large.api))];
  await settled(owner, small, large);
  const first = small.recordBytes(hs!)!;
  assert.ok(first < 256 * KiB);

  // Deltas may carry the image past the offer; only a Complete is bounded by it. Each Delta here stays within
  // the receiver's own buffered input.
  const grown = [BIG, BIG + 1n];
  for (const id of grown) {
    quiet(owner.api.addCard({project: P, card: card(id, 'todo', 'x'.repeat(150 * KiB))}));
    await settled(owner, small, large);
  }
  for (const v of [vs, vl]) assert.deepEqual(ready(v!.read(cardIds, undefined)), [41n, 42n, 43n, 44n, ...grown]);
  assert.equal(small.recordBytes(hs!), first);

  small.hold(true);
  small.repair();
  await settled(small);
  small.hold(false);
  await settled(small);
  assert.deepEqual([small.ended(hs!), tag(vs!.read(cardIds, undefined))], [ROOM, 'Ended']);

  large.hold(true);
  large.repair();
  const count = large.pieces(64 * KiB);
  assert.ok(count >= 5);
  large.send(count - 1);
  await settled(large);
  // Short of its last Piece, the repair shows nothing: the view is repairing or still the whole earlier image.
  const mid = vl!.read(cardIds, undefined);
  if (mid.tag !== 'Repairing') assert.deepEqual(ready(mid), [41n, 42n, 43n, 44n, ...grown]);
  assert.ok((await large.resources()).stagedBytes > 0);
  large.disconnect();
  assert.equal((await large.resources()).stagedBytes, 0);

  // The offer is the client's provisioned limit, fixed while it runs and sent again on every connect: a client
  // started with a smaller one has a fresh subscription to the same image refused.
  large.offer(256 * KiB);
  const shrunk = large = await restart(large);
  large.connect();
  const smaller = large.api.boardAll({project: P});
  const vsm = local(smaller, boardRules(large.api));
  await settled(large);
  assert.deepEqual([large.ended(smaller), tag(vsm.read(cardIds, undefined))], [ROOM, 'Ended']);
  assert.equal((await large.resources()).stagedBytes, 0);

  large.disconnect();
  large.offer(CEILING);
  large = await restart(large);
  large.connect();
  const again = local(large.api.boardAll({project: P}), boardRules(large.api));
  await settled(large);
  assert.deepEqual(grown.map(id => ready(again.read(cardAt, id))?.title.length), [150 * KiB, 150 * KiB]);
  assert.deepEqual([subscribes(small), subscribes(large), small.logs.connects.length, large.logs.connects.length], [1, 3, 0, 2]);
  assert.equal(shrunk.counters(smaller).close_count, 0);
  record(net, 'RL-B4', mutants, {small_repair: [small, hs!], large_smaller_reconnect: [shrunk, smaller]});
  for (const view of [vs, vl, vsm, again]) view!.close();
  await settled(small, large);
  await idle(small);
  await idle(large);
}

// A zero offer cannot open a real TS client. Keep it and the injected delivery controls offline.
if (!place) {
  test('[hirsel.17-loopback] receive limit: a Complete one byte over the offer is refused, at and under it arrives, in one frame and in Pieces', () => boundary(loopback));
  test('[hirsel.17-loopback] receive limit: a 300 KiB image ends only the 256 KiB receiver\'s subscription; a funded peer takes it whole', () => mixed(loopback));
  test('[synthetic] receive limit: a zero offer admits no Complete, not even an empty one, and calls still decide', () => zero(synthetic));
  test('[hirsel.17-loopback] receive limit: an image exactly at the offer still arrives beside a nonempty Round and a sibling Complete', () => beside(loopback));
  test('[hirsel.17-loopback] receive limit: Deltas grow past the offer, a forced repair is refused, a cancelled Piece transfer and a smaller restart show nothing stale', () => growth(loopback));
  test('[synthetic] receive-limit kernels that admit off by one, pack a Round beside, close, retry or keep a stale image each fail a law', async () => {
    await assert.rejects(boundary(synthetic, {offByOne: true}), assert.AssertionError);
    await assert.rejects(beside(synthetic, {packed: true}), assert.AssertionError);
    await assert.rejects(mixed(synthetic, {closeOnRoom: true}), assert.AssertionError);
    await assert.rejects(mixed(synthetic, {retryRoom: true}), assert.AssertionError);
    await assert.rejects(growth(synthetic, {staleOnRoom: true}), assert.AssertionError);
  });
} else {
  const live = await Hirsel17.load(place);
  test('[hirsel.17] receive limit: live mixed peers, exact Piece boundary and reconnect after Deltas', async t => {
    const net = live(seed());
    assert.ok(net instanceof Hirsel17);
    track(net);
    const size = 300 * KiB;
    const check = (i: LimitedInstallation, handle: object, offer: number, refused: boolean) => {
      const c = i.counters(handle);
      assert.equal(c.max_record_bytes_offered, offer);
      assert.equal(c.ended_reason, refused ? ROOM : null);
      assert.deepEqual([c.piece_frames_for_refused_sub, c.reset_count, c.close_count, c.retry_count], [0, 0, 0, 0]);
      assert.equal(c.record_bytes, refused ? null : size, `${i.name}: ${JSON.stringify(c)}`);
      if (refused) assert.equal(c.piece_frames, 0);
      else assert.ok(c.piece_frames! >= 2);
    };
    const small = await net.install('S', 'A', 256 * KiB);
    const writer = await net.install('W', 'B');
    const board = (i: LimitedInstallation) => {
      const handle = i.api.boardAll({project: P});
      return {handle, view: local(handle, boardRules(i.api))};
    };
    const initial = board(small);
    await settled(small);
    const first = small.recordBytes(initial.handle)!;
    assert.ok(first < 256 * KiB);
    // Keep each individual write within the board's transaction budget.
    const extra = Array.from({length: 50}, (_, i) => BIG + BigInt(i));
    for (const id of extra) await writer.api.addCard({project: P, card: card(id, 'todo', 'x'.repeat(6050))});
    await settled(small, writer);
    assert.deepEqual(writer.failures(), []);
    const ids = [...BOARD0.map(c => c.card), ...extra];
    assert.deepEqual(ready(initial.view.read(cardIds, undefined)), ids);
    assert.equal(small.recordBytes(initial.handle), first);

    // A writer's Complete includes its queue progress. Measure on a fresh peer like the boundary clients.
    const meter = await net.install('Probe', 'B');
    const probe = board(meter);
    await settled(meter);
    const title = 'x'.repeat(6050 + size - meter.recordBytes(probe.handle)!);
    await writer.api.renameCard({project: P, card: BIG, expected: 1n, title});
    await settled(writer, small);
    assert.equal(ready(initial.view.read(cardAt, BIG))?.title.length, title.length);
    small.disconnect();
    await settled(small);
    small.connect();
    await settled(small);
    assert.deepEqual([small.ended(initial.handle), initial.view.read(cardIds, undefined).tag], [ROOM, 'Ended']);
    check(small, initial.handle, 256 * KiB, true);

    const funded = await net.install('L', 'B');
    const sibling = small.api.boardTally(1n);
    const tally = local(sibling, tallyRules(small.api));
    await settled(small);
    assert.equal(ready(tally.read(tallyValue, 1n)), 4n);
    const call = quiet(small.api.increment({counter: 1n, by: 1n}));
    const refused = board(small), shared = board(funded);
    const sizes: (number | string)[] = [];
    const stop = shared.view.watch(cardIds, undefined, a => sizes.push(a.tag === 'Ready' ? a.observation.value.length : a.tag));
    await settled(small, funded);
    await call;
    assert.equal(small.ended(refused.handle), ROOM);
    assert.equal(refused.view.read(cardIds, undefined).tag, 'Ended');
    assert.equal(ready(tally.read(tallyValue, 1n)), 5n);
    assert.deepEqual([small.outbox(), small.failures()], [[], []]);
    assert.ok(sizes.every(n => n === 'Pending' || n === ids.length));
    assert.deepEqual(ready(shared.view.read(cardIds, undefined)), ids);
    check(small, refused.handle, 256 * KiB, true);
    check(funded, shared.handle, 8382688, false);
    await funded.api.increment({counter: 1n, by: 1n});
    await settled(small, funded);
    assert.equal(ready(tally.read(tallyValue, 1n)), 6n);
    assert.equal(small.logs.connects.length, 1);
    const fresh = board(small);
    await settled(small);
    check(small, fresh.handle, 256 * KiB, true);
    assert.equal(fresh.view.read(cardIds, undefined).tag, 'Ended');
    record(net, 'RL-B1', undefined, {small_board: [small, refused.handle], small_tally: [small, sibling], small_fresh: [small, fresh.handle],
      large_board: [funded, shared.handle]});

    const boundary: Record<string, [LimitedInstallation, object]> = {};
    for (const [i, name] of ['under', 'exact', 'over'].entries()) {
      const offer = size - 1 + i;
      const peer = await net.install('B' + i, 'A', offer);
      // Deliver each original Piece in its own input turn and check visibility before the last.
      peer.hold(true);
      const {handle, view} = board(peer);
      await settled(peer);
      check(peer, handle, offer, i === 0);
      if (i === 0) {
        assert.deepEqual([peer.ended(handle), view.read(cardIds, undefined).tag], [ROOM, 'Ended']);
      } else {
        const pieces = peer.counters(handle).piece_frames!;
        for (let n = 0; n < pieces; n++) {
          assert.equal(view.read(cardIds, undefined).tag, 'Pending');
          peer.send(1);
          await settled(peer);
        }
        assert.deepEqual(ready(view.read(cardIds, undefined)), ids);
      }
      peer.hold(false);
      assert.deepEqual(peer.logs.connects, []);
      assert.equal((await peer.resources()).stagedBytes, 0);
      boundary[name] = [peer, handle];
      view.close();
    }
    // Pause the actual Piece stream after one fragment, then reopen the same storage with less room.
    const receiver = await net.install('R', 'B');
    receiver.hold(true);
    const partial = board(receiver);
    await settled(receiver);
    const staged = (await receiver.resources()).stagedBytes;
    assert.ok(receiver.counters(partial.handle).piece_frames! >= 2);
    receiver.send(1);
    await settled(receiver);
    const remaining = (await receiver.resources()).stagedBytes;
    assert.ok(remaining > 0 && remaining < staged);
    assert.equal(partial.view.read(cardIds, undefined).tag, 'Pending');
    assert.equal((await receiver.footprint()).assemblyBytes, size);
    receiver.disconnect();
    assert.equal((await receiver.resources()).stagedBytes, 0);
    receiver.offer(256 * KiB);
    const smaller = await receiver.restart();
    smaller.connect();
    const restarted = board(smaller);
    await settled(smaller);
    check(smaller, restarted.handle, 256 * KiB, true);
    assert.equal(restarted.view.read(cardIds, undefined).tag, 'Ended');
    assert.equal((await smaller.footprint()).assemblyBytes, 0);
    record(net, 'RL-B4', undefined, {small_repair: [small, initial.handle], large_smaller_reconnect: [smaller, restarted.handle]});

    // Preserve native socket timing and also force the original Pieces into one input turn.
    const burst = await net.install('Burst', 'A', size);
    const natural = await net.install('Natural', 'A', size);
    burst.hold(true);
    const queued = board(burst);
    await settled(burst);
    check(burst, queued.handle, size, false);
    const wireBytes = (await burst.resources()).stagedBytes;
    assert.ok(wireBytes > size);
    assert.equal(queued.view.read(cardIds, undefined).tag, 'Pending');
    const direct = board(natural);
    burst.release('all');
    await settled(natural, burst);
    const unpaced = direct.view.read(cardIds, undefined), together = queued.view.read(cardIds, undefined);
    const delivery = {offer: size, wireBytes, natural: unpaced.tag, back_to_back: together.tag};
    t.diagnostic(JSON.stringify(delivery));
    check(natural, direct.handle, size, false);
    for (const peer of [natural, burst]) assert.deepEqual(peer.logs.connects, []);
    assert.deepEqual([unpaced.tag, together.tag], ['Ready', 'Ready'], JSON.stringify(delivery));
    assert.deepEqual(ready(unpaced), ids);
    assert.deepEqual(ready(together), ids);
    record(net, 'RL-B2', undefined, {...boundary, natural: [natural, direct.handle], back_to_back: [burst, queued.handle]});
    t.diagnostic(JSON.stringify({protocol: net.source, size, sizes, cases: counted}));
    stop();
    for (const b of [initial, probe, refused, shared, fresh, restarted, direct, queued]) b.view.close();
    tally.close();
  });
}
