import assert from 'node:assert/strict';
import {test} from 'node:test';
import {createConnection, createServer, type Socket} from 'node:net';
import {once} from 'node:events';
import {local} from '../../client/local.js';
import {boardRules, cardAt, tallyRules, tallyValue} from './board.ts';
import {Hirsel17, served} from './hirsel17.ts';

const place = served();
if (place && process.env.BOARD_PRESSURE) test('[hirsel.17] live board pressure repairs Round.due after the reader drains', async t => {
  const target = new URL(place.url);
  const links = new Set<Socket>();
  let upstream: Socket | undefined, downstream: Socket | undefined;
  const proxy = createServer(client => {
    downstream = client;
    const server = upstream = createConnection(Number(target.port), target.hostname);
    for (const socket of [server, client]) {
      links.add(socket);
      socket.on('error', () => socket.destroy());
      socket.once('close', () => { links.delete(socket); client.destroy(); server.destroy(); });
    }
    client.pipe(server).pipe(client);
  });
  proxy.listen(0, '127.0.0.1');
  await once(proxy, 'listening');
  t.after(() => { for (const link of links) link.destroy(); proxy.close(); });
  const address = proxy.address();
  assert.ok(address && typeof address !== 'string');
  const route = {...place};
  const open = await Hirsel17.load(route);
  const grant = {read: true, write: true};
  const project = 7n, card = 41n;
  const net = open({project, roster: {A: grant, B: grant}, tallies: [{counter: 1n, value: 4n}],
    cards: [{card, revision: 1n, title: 'x'.repeat(6000), column: 'todo'}]});
  t.after(() => net.close());
  const writer = await net.install('W', 'B');
  route.url = 'ws://127.0.0.1:' + address.port + target.pathname;
  const reader = await net.install('R', 'A');
  assert.ok(upstream && downstream);
  const log: {version: number; due: number[]; complete: number[]; replies: number; delta: number; advances: number}[] = [];
  net.batch = (i, [v, , , groups, , , replies, , round]) => {
    if (i !== reader) return;
    log.push({version: Number(v), due: round.tag === 'Some' ? round.value.due : [],
      complete: groups.filter(g => g.tag === 'Complete').map(g => g.values[0]), replies: replies.length,
      delta: groups.filter(g => g.tag === 'Delta').length, advances: round.tag === 'Some' ? round.value.advances.length : 0});
  };
  const handle = reader.api.boardAll({project});
  const view = local(handle, boardRules(reader.api));
  const windows = Array.from({length: 30}, (_, i) =>
    local(reader.api.boardWindow({project, low: BigInt(i), high: 50n}), boardRules(reader.api)));
  const tally = local(reader.api.boardTally(1n), tallyRules(reader.api));
  await reader.settle();
  const revision = () => {
    const result = view.read(cardAt, card);
    assert.equal(result.tag, 'Ready');
    return result.observation.value?.revision;
  };
  assert.equal(revision(), 1n);
  const move = async (expected: bigint) => {
    await writer.api.moveCard({project, card, column: expected % 2n ? 'doing' : 'todo', expected});
  };
  // Establish the reader's queue before stalling its inbound path.
  await reader.api.increment({counter: 1n, by: 1n});
  await move(1n);
  await reader.settle();
  assert.equal(revision(), 2n);
  assert.ok(log.every(e => !e.due.length));
  const cut = log.length;
  upstream.unpipe(downstream);
  upstream.pause();
  for (let n = 2n; n < 74n; n++) await move(n);
  const call = reader.api.increment({counter: 1n, by: 1n});
  call.catch(() => {});
  for (let n = 74n; n < 82n; n++) await move(n);
  assert.equal(revision(), 2n);
  assert.deepEqual(writer.failures(), []);
  upstream.pipe(downstream);
  await reader.settle();
  const after = log.slice(cut);
  t.diagnostic(JSON.stringify({control: log[cut - 1], count: after.length,
    special: after.filter(e => e.due.length || e.complete.length || e.replies || e.advances), last: after.at(-1),
    connects: reader.logs.connects, counters: reader.counters(handle), revision: String(revision()), outbox: reader.outbox().length}));
  assert.equal(revision(), 82n);
  const due = after.findIndex(e => e.due.length > 0);
  assert.ok(due >= 0);
  for (const id of after[due]!.due) assert.ok(after.slice(due + 1).some(e => e.complete.includes(id)));
  assert.deepEqual(reader.logs.connects, []);
  assert.equal(reader.counters(handle).reset_count, 0);
  assert.equal(after.reduce((sum, e) => sum + e.replies, 0), 1);
  await call;
  const result = tally.read(tallyValue, 1n);
  assert.equal(result.tag, 'Ready');
  assert.equal(result.observation.value, 6n);
  view.close();
  tally.close();
  for (const w of windows) w.close();
});
