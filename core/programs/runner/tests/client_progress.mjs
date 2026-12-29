import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {loadRuntime} from './client.mjs';

const law = await readFile(new URL('../../../sdk_client/queue_laws.hirsel', import.meta.url), 'utf8');
const [, expected] = law.match(/const PROGRESS_TRACE: String = "([^"]+)"/);
const runtime = await loadRuntime();
try {
  const {Subscriptions} = await import(runtime.dir + '/subscriptions.js');
  const {PublicationDriver} = await import(runtime.dir + '/publication-driver.js');
  const subs = new Subscriptions(() => 0, {}, () => {}, () => {});
  const token = 13n | (1n << 127n);
  const driver = new PublicationDriver(subs, {queueOf: h => h === 7n ? token : undefined});
  const want = {identity: Uint8Array.of(0), args_fp: 1n, result_fp: 2n, recovery: {tag: 'None'}};
  const images = [1, 2].map(n => subs.open(want, Uint8Array.of(n)).sub);
  assert.ok(subs.restore(images[0], {value: Uint8Array.of(9), rows: []}));
  let wire = 0;
  const attach = () => subs.sendPending(() => true, () => ({
    operation: 1n, request: {tag: 'Send', value: {tag: 'Subscribe', values: [++wire]}}
  }), async () => {}, assert.fail);
  const trace = [];
  function record() {
    trace.push(images.map(s => {
      const t = s.proof?.get(token);
      return s.due ? '!' : t === undefined ? '?' : t === null ? '-' : String(t);
    }).join(''));
  }
  function batch(completes, due, handle = 7n) {
    const round = due && {due, advances: [[handle, {tag: 'Some', value: 0n}]]};
    const groups = completes.map(id => ({tag: 'Complete', values: [id, Uint8Array.of(1), [], []]}));
    const staged = subs.stage({tag: 'Batch', values: [11n, null, 0n, groups]});
    subs.commit(staged);
    if (round) driver.advance(round);
    subs.prove(staged.completes, round, driver.progress);
    record();
  }
  function gap() {
    subs.clear();
    driver.invalidate();
    record();
  }
  await attach();
  record();
  driver.undecided(token);
  batch([1, 2]);
  batch([], [1]);
  assert.equal(images[0].proof.get(token), null);
  batch([], []);
  batch([1]);
  batch([2], [2], 999n);
  assert.equal(images[1].proof, undefined);
  batch([2]);
  gap();
  await attach();
  batch([3, 4], [1], 999n);
  batch([]);
  batch([], []);
  gap();
  assert.equal(trace.join(' '), expected);
  console.log('CLIENT-SPEC §2 TS/Hirsel progress', expected);
} finally {
  await runtime.dispose();
}
