import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {entryKey} from './client/credit.js'
import {stub} from './api/entries.js'
import {stub as stale} from '../js/api/entries.js'

// After corpus.edge's handler changes signature, the regenerated caller reaches
// it and the caller generated before the change is refused.
const answer = (want, args) => {
    const hex = bytes => Buffer.from(bytes).toString('hex')
    const run = spawnSync('./place', {input: `${hex(entryKey(want))} ${hex(args)}`})
    assert.equal(run.status, 0, String(run.stderr))
    return String(run.stdout).trim()
}
const fields = {type:41n, match:'m', self:{tag:'None'}, h_74797065:5, Fn:[2]}
const edge = stub.find(entry => entry.key === 'corpus.edge/async')
const reply = answer(edge.want, edge.args.encode([fields, 3]))
assert.deepEqual(edge.result.decode(Buffer.from(reply.slice(9), 'hex')), {...fields, type:44n, match:'m!'})
const old = stale.find(entry => entry.key === 'corpus.edge/async')
assert.equal(answer(old.want, old.args.encode(fields)), 'refused NoEntry')
console.log('PASS regenerated caller and stale caller refusal')
