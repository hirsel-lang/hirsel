import assert from 'node:assert/strict'
import {readFileSync, statSync} from 'node:fs'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'

const bytes = path => readFileSync(path)
const size = ['index.js','codec.js'].reduce((n,name) => n + statSync('wasm/'+name).size, 0)
assert(size < 32768)
const {load} = await import(pathToFileURL(resolve('wasm/index.js')))
const {digest} = await import(pathToFileURL(resolve('wasm/artifact.js')))
const api = await load(bytes('wasm/compute.wasm'), {digest})
const fold = api.call.modules.digest.entries.fold
const result = fold(Uint8Array.of(1,2,3), {bytes:1048576n, steps:1000000n})
assert.deepEqual(result, {tag:'Returned',value:((7n*31n+1n)*31n+2n)*31n+3n})
console.log('PASS Wasm fold, scalar JS',size,'bytes')
