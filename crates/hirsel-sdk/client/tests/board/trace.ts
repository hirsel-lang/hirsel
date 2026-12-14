import assert from 'node:assert/strict';
import {Frame, type Round} from '../../client/protocol/frame.js';
import type {PlaceEffect} from './transport.ts';
import type {Publication} from '../../client/live.js';
import {subscriptionReader, type Sub} from '../../client/image.js';
import type {Answer, View} from '../../client/local.js';
import {tallyValue, type TallyQuery} from './board.ts';

const now = () => Number(process.hrtime.bigint() / 1000n);

interface Batch {
  publisher: number;
  decoder: number;
  version: bigint;
  groups: [number, string][];
  replies: [bigint, bigint][];
  round: Round | null;
}

export class BatchTrace {
  // On the served connection this clock starts at relay receipt of Runner output.
  readonly publishers: number[] = [];
  readonly calls: {label: string; handle: bigint; position: bigint}[] = [];
  private readonly decoded: Batch[] = [];
  private current?: Batch;
  private readonly mismatches: string[] = [];
  readonly codec = {
    encode: Frame.encode,
    decode: (bytes: Uint8Array) => {
      const frame = Frame.decode(bytes);
      if (frame.tag === 'Batch') {
        const [version, , , groups, , , replies, , round] = frame.values;
        this.decoded.push({publisher: this.publishers.shift()!, decoder: now(), version,
          groups: groups.map(g => [g.values[0], g.tag]), replies: replies.map(r => [r.handle, r.position]),
          round: round.tag === 'Some' ? round.value : null});
      }
      return frame;
    },
  };

  // Installation observes the client before the feed, so the watch consumes this exact publication.
  published(unit: Extract<Publication, {tag: 'Batch'}>) {
    if (unit.version === undefined) return;
    if (this.current) this.mismatches.push('missing callback');
    this.current = this.decoded.shift();
    if (this.current?.version !== unit.version) this.mismatches.push('unmatched publication');
  }

  callback(handle: object, view: View<TallyQuery>, answer: Answer<bigint | undefined>) {
    const callback = now(), batch = this.current;
    this.current = undefined;
    const state = subscriptionReader(handle)?.state as Sub;
    const committed = view.committed(tallyValue, 1n);
    const read = answer.tag === 'Ready' ? answer.observation : undefined;
    return {callback, batch, sub: state.wireId, due: state.due, proof: state.proof && [...state.proof.values()],
      status: answer.tag, committed: committed.tag === 'Ready' ? committed.observation.value : undefined,
      displayed: read?.value, mode: read?.mode, decided: read?.decided, pending: read?.pending};
  }

  check(rows: Visible[]) {
    assert.deepEqual(this.mismatches, []);
    assert.deepEqual(this.publishers, []);
    assert.deepEqual(this.decoded, []);
    assert.equal(this.current, undefined);
    assert.equal(this.calls.length, 1);
    const [{handle, position, label}] = this.calls;
    assert.equal(label, 'a1');
    const batches = rows.flatMap(row => row.batch ? [row.batch] : []);
    assert.deepEqual(batches.flatMap(b => b.replies), [[handle, position]]);
    let advanced = false, due = false;
    for (const {batch, callback, sub, proof, due: owed} of rows) {
      if (!batch) continue;
      assert.ok(batch.publisher > 0 && batch.publisher <= batch.decoder && batch.decoder <= callback);
      assert.ok(sub !== undefined);
      for (const [id, kind] of batch.groups) {
        assert.equal(id, sub);
        if (kind === 'Complete') due = false;
      }
      if (batch.round) {
        for (const [queue, through] of batch.round.advances) {
          assert.equal(queue, handle);
          if (through.tag === 'Some') {
            assert.equal(through.value, position);
            advanced = true;
          } else assert.ok(!advanced);
        }
        if (batch.round.due.length) {
          assert.deepEqual(batch.round.due, [sub]);
          due = true;
        }
      }
      assert.equal(owed, due);
      if (advanced) assert.deepEqual(proof, [due ? null : position]);
    }
    assert.ok(advanced && !due);
  }
}

export type Visible = ReturnType<BatchTrace['callback']>;

export function checkDisplay(rows: Visible[], effects: readonly PlaceEffect[]) {
  let committed = 4n, applied = 0, included = false, replied = false;
  const own = BigInt(effects.find(e => e.intent === 'a1')!.op);
  for (const [index, row] of rows.entries()) {
    assert.equal(row.status, 'Ready');
    if (row.batch?.groups.length) {
      assert.equal(row.batch.groups.length, 1);
      const effect = effects[applied++];
      assert.ok(effect, 'image without an effect');
      committed += BigInt(effect.op);
      if (effect.intent === 'a1') included = true;
    }
    if (row.batch?.replies.length) replied = true;
    if (own === 0n && row.batch?.round?.advances.some(([, p]) => p.tag === 'Some')) included = true;
    const displayed = committed + (included ? 0n : own);
    assert.ok(row.displayed !== undefined);
    assert.ok(row.displayed >= displayed, `lost increment at callback ${index}`);
    assert.ok(row.displayed <= displayed, `duplicate increment at callback ${index}`);
    assert.equal(row.committed, committed);
    if (included) assert.equal(row.proof?.length, 1);
    assert.equal(row.mode, included ? 'committed' : 'predicted');
    assert.equal(row.decided?.length, replied && !included ? 1 : 0);
    assert.deepEqual(row.pending, []);
  }
  assert.ok(included && replied);
  assert.equal(applied, effects.filter(e => e.op !== 0).length);
}
