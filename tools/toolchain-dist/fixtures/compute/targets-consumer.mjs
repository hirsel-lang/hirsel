import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {load} from './targets-sdk/index.js';
import {digest} from './targets-sdk/artifact.js';
const bytes = await readFile(new URL('./targets-sdk/compute.wasm', import.meta.url));
const descriptor = JSON.parse(new TextDecoder().decode(
    WebAssembly.Module.customSections(new WebAssembly.Module(bytes), 'hirsel.compute.v2')[0])).descriptor;
assert.equal(descriptor.target, 'wasm32-unknown-unknown');
assert.equal(descriptor.layout, 'form-wasm32-v1');
const binding = await load(bytes, {digest});
assert.deepEqual(binding.call.modules.targets.entries.needs_freestanding({bytes: 1_000_000n, steps: 10_000_000n}),
    {tag: 'Returned', value: 23n});
