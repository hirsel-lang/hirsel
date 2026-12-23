import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'
import {vectors, differential} from '../../core/programs/runner/tests/codec_frames.mjs'
import {controls, mutations} from '../../core/programs/runner/tests/client_mutations.mjs'

const file = path => pathToFileURL(resolve('frame', path))
const codec = await import(file('api/codec.js'))
const frame = await import(file('client/protocol/frame.js'))
const entries = await import(file('api/entries.js'))
const result = await vectors(codec, frame, entries, file('api/http.js'), resolve('frame/client'))
assert(result.clients >= 140)
assert(result.vectors >= 142)
for (const name of Object.keys(controls)) await mutations(frame.Frame, [name])
const {cases, hex} = differential(codec, frame)
assert.equal(cases, 10000)
writeFileSync('frames.bin', Buffer.from(hex, 'hex'))
console.log('PASS', result.vectors, 'frame vectors and', result.clients, 'client laws')
