import assert from 'node:assert/strict'
import {createHash} from 'node:crypto'
import {readFileSync, statSync} from 'node:fs'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'

const bytes = path => readFileSync(path)
const text = path => bytes(path).toString()
const digest = data => createHash('sha256').update(data).digest('hex')
const framework = 'swift/DigestCore.xcframework'
const slice = framework + '/macos-arm64'
assert.deepEqual(bytes(slice + '/libdigest.a'), bytes('apple/libhirsel_compute.a'))
assert.deepEqual(bytes(slice + '/Headers/hirsel_compute.h'), bytes('apple/hirsel_compute.h'))
assert.match(text(slice + '/Headers/module.modulemap'), /module DigestCore/)
assert.match(text('swift/Package.swift'), /DigestCore\.xcframework/)
assert.match(text('swift/Sources/Digest/Compute.swift'), /digest/)
assert.deepEqual(bytes('runtime-kit/libhirsel_rt.a'), bytes('runtime.a'))
assert.deepEqual(JSON.parse(text('runtime-kit/runtime.json')), {
    target:'aarch64-apple-darwin', archive:'libhirsel_rt.a', sha256:digest(bytes('runtime.a'))
})
const size = ['index.js','codec.js'].reduce((n,name) => n + statSync('wasm/'+name).size, 0)
assert(size < 32768)
assert.deepEqual(bytes('wasm/compute.wasm'), bytes('digest.wasm'))
const {load} = await import(pathToFileURL(resolve('wasm/index.js')))
const api = await load(bytes('wasm/compute.wasm'))
const fold = api.call.modules.digest.entries.fold
const result = fold(Uint8Array.of(1,2,3), {bytes:1048576n, steps:1000000n})
assert.deepEqual(result, {tag:'Returned',value:((7n*31n+1n)*31n+2n)*31n+3n})
console.log('PASS Apple XCFramework, Darwin runtime, Wasm fold, scalar JS',size,'bytes')
