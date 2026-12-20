import assert from 'node:assert/strict';
import {test} from 'node:test';
import {ClientError} from '../../client/live.js';
import {Frame} from '../../client/protocol/frame.js';
import {fresh, queueKey, queueLock, tryMemoryLock, unlockMemoryLock} from '../../client/persistence.js';
import {seedBoard} from './hirsel17.ts';
import {Loopback, RealInstallation} from './real-client.ts';
import {OWNER} from './transport.ts';

test('a seed claim one byte short reports OutOfBytes and the allocation instead of just Failed', async t => {
  class ShortGrant extends Loopback {
    override stream(key: string) {
      const stream = super.stream(key);
      // Replay the first queue decision from Store's ordered_first_claim_fits_attempt.
      stream.through = 0n;
      stream.replies.set(0n, {tag: 'Failed', value: {tag: 'OutOfBytes', value: {requested: 552n, available: 551n}}});
      return stream;
    }
  }
  const seed = {project: 7n, cards: [], roster: {}};
  const net = new ShortGrant(seed);
  t.after(() => net.close());
  const owner = await RealInstallation.install(net, 'owner', OWNER);
  await assert.rejects(seedBoard(owner['client'], net.binding, seed),
    {message: 'SeedRefused claim OutOfBytes requested=552 available=551'});
});

for (const ahead of ['idle', 'runIssue', 'active', 'reset'] as const) for (const pump of [false, true]) {
  test(`memory submission order with ${ahead} work${pump ? ' and a queued pump' : ''}`, async t => {
    const net = new Loopback({project: 7n, cards: [], comments: [], tallies: [{counter: 1n, value: 4n}],
      roster: {A: {read: true, write: true}}});
    t.after(() => net.close());
    const a = await RealInstallation.install(net, 'A', 'A');
    const client = a['client'], storage = a['store'];
    const send = (by: bigint) => a.api.increment({counter: 1n, by});
    const returned = (value: bigint) => ({tag: 'Returned', value: {tag: 'Ok', value: {counter: 1n, value}}});
    assert.deepEqual(await send(1n), returned(5n));
    await client['enqueue'](() => {});
    const before = (await storage.read())!;
    assert.deepEqual(before.queue, {});
    const token = Object.values(before.streams).find(row => row.ordered)!.ordered!.token;
    assert.equal(await storage.lock(queueLock(before, token), false), null);
    const reset = fresh(before.installation);
    let release!: () => void, entered!: () => void;
    const barrier = new Promise<void>(resolve => { release = resolve; });
    const running = new Promise<void>(resolve => { entered = resolve; });
    const blocked = ahead === 'active' || ahead === 'reset';
    if (pump && ahead !== 'active') client['enqueueVoid'](client['runPump']);
    const work = blocked && client['enqueue'](async () => {
      entered();
      await barrier;
      if (ahead === 'reset') await storage.write(reset);
    });
    try {
      if (ahead === 'active') {
        await running;
        if (pump) client['enqueueVoid'](client['runPump']);
      }
      if (ahead === 'runIssue') client['enqueueVoid'](client['runIssue']);
      assert.ok(storage[tryMemoryLock]!());
      storage[unlockMemoryLock]!();
      const next = send(2n);
      assert.ok(next.stored);
      const settled: unknown[] = [];
      [next.stored, next].forEach((promise, i) => promise.then(
        value => { settled[i] = {value}; }, error => { settled[i] = {error}; }));
      const snapshot = storage.read();
      if (blocked) await running;
      const queue = (await snapshot)!.queue;
      if (blocked) {
        assert.deepEqual(queue, {}, 'submission must wait behind earlier work');
        assert.deepEqual(settled, []);
        assert.deepEqual(await storage.read(), before);
        assert.deepEqual(a.logs.outbox_appends.map(row => row.intent), ['a1']);
        assert.deepEqual(a.logs.sends.map(row => row.intent), ['a1']);
      } else {
        assert.deepEqual(settled, [{value: undefined}]);
        const key = queueKey(token, 2n);
        assert.ok(Number.isSafeInteger(queue[key]?.at));
        assert.deepEqual(queue, {[key]: {queue: token, key: '', order: 2n, intent: next.intent, caller: before.caller,
          want: net.binding.entries.increment.want, args: net.binding.args('increment', {counter: 1n, by: 2n}), at: queue[key]?.at}});
      }
      release();
      await work;
      await client['enqueue'](() => {});
      if (ahead === 'reset') {
        const rejected = {error: new ClientError('Fenced')};
        assert.deepEqual(settled, [rejected, rejected]);
        assert.equal(client.state, 'Fenced');
        assert.deepEqual(await storage.read(), reset);
      } else {
        assert.deepEqual(await next, returned(7n));
        assert.deepEqual(settled, [{value: undefined}, {value: returned(7n)}]);
        assert.deepEqual((await storage.read())!.queue, {});
      }
      const labels = ahead === 'reset' ? ['a1'] : ['a1', 'a2'];
      assert.deepEqual(a.logs.outbox_appends.map(row => row.intent), labels);
      assert.deepEqual(a.logs.sends.map(row => row.intent), labels);
      assert.deepEqual(await net.effects(), labels.map((intent, i) => ({intent, op: i + 1})));
    } finally { release(); }
  });
}

test('revoking an outstanding numbered send reclaims its queue and reuses the decided position', async t => {
  const net = new Loopback({project: 7n, cards: [], comments: [], tallies: [{counter: 1n, value: 4n}],
    roster: {A: {read: true, write: true}}});
  t.after(() => net.close());
  const a = await RealInstallation.install(net, 'A', 'A');
  a.dropReplies(true);
  const answer = a.api.increment({counter: 1n, by: 2n});
  await a.settle();
  assert.deepEqual(await net.effects(), [{intent: 'a1', op: 2}]);
  a.dropReplies(false);
  const {socket} = a['conn']!;
  socket.onmessage!({data: Frame.encode({tag: 'Revoked', value: 0n})});
  await a.settle();
  assert.equal(a['conn']?.socket, socket);
  assert.deepEqual(a.logs.sends.map(row => row.intent), ['a1', 'a1']);
  assert.deepEqual(await answer, {tag: 'Returned', value: {tag: 'Ok', value: {counter: 1n, value: 6n}}});
  assert.deepEqual(await net.effects(), [{intent: 'a1', op: 2}]);
  assert.deepEqual((await a['store'].read())!.queue, {});
});
