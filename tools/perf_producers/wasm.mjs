// Adapt the compute ABI loop in crates/hirsel-core-driver/examples/wasm_compute/bench.mjs.
// Compile once. Compare instantiation + first call with another call on that same instance.
import { readFileSync } from 'node:fs';
import { performance } from 'node:perf_hooks';

const module = new WebAssembly.Module(readFileSync(process.argv[2]));
const key = 0x5a5a5a5a5a5a5a5an;
function identity({ memory, hc_control, hc_begin, hc_run, hc_release }, word) {
  const offset = hc_control();
  if (hc_begin(0, 8, 1048576n, 0xffffffffffffffffn, key, key) !== 0) throw Error('hc_begin');
  const input = new Uint32Array(memory.buffer, offset, 8)[2];
  new DataView(memory.buffer, input, 8).setBigUint64(0, word, true);
  if (hc_run() !== 0) throw Error('hc_run');
  const record = new Uint32Array(memory.buffer, offset, 8);
  if (record[5] !== 8 || new DataView(memory.buffer, record[4], 8).getBigUint64(0, true) !== word) {
    throw Error('wrong scalar identity result');
  }
  if (hc_release() !== 0) throw Error('hc_release');
}

if (process.argv[3] === '--check') {
  const instance = new WebAssembly.Instance(module);
  const words = [42, 43];
  for (const word of words) identity(instance.exports, BigInt(word));
  console.log(JSON.stringify(words));
} else {
  const count = Number(process.argv[3]);
  if (!Number.isSafeInteger(count) || count < 1 || count > 100) throw Error('invalid Wasm run count');
  const samples = [];
  for (let i = 0; i < count; i++) {
    const start = performance.now();
    const instance = new WebAssembly.Instance(module);
    identity(instance.exports, 42n);
    const mid = performance.now();
    identity(instance.exports, 43n);
    samples.push({ fresh_ms: mid - start, reused_ms: performance.now() - mid });
  }
  console.log(JSON.stringify(samples));
}
