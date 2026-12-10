import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const signIn = readFileSync(process.env.HIRSEL_DEV_STDOUT, 'utf8')
  .split('\n').find(line => line.startsWith('Sign in '));
assert(signIn, 'the dev Place published an authenticated sign-in URL');
const url = new URL(signIn.slice('Sign in '.length));
const token = new URLSearchParams(url.hash.slice(1)).get('dev-token');
assert(token, 'the sign-in URL has a credential');
globalThis.location = new URL(url.origin);

const argument = 'main/compat_argument';
const result = 'main/compat_result';
const sibling = 'main/compat_sibling';
const old = await import('./old-sdk/main/entries.js');
const updated = process.env.HIRSEL_CONTRACT_PHASE === 'after';
const serving = updated ? await import('./app/web/dist/sdk/main/entries.js') : old;

function slotFor(sdk, key) {
  const slot = sdk.stub.findIndex(stub => stub.key === key);
  assert(slot >= 0, `missing export ${key}`);
  return slot;
}

if (updated) {
  assert.notDeepEqual(serving.identity.digest, old.identity.digest);
  const oldArgument = old.want[slotFor(old, argument)];
  const newArgument = serving.want[slotFor(serving, argument)];
  assert.notEqual(newArgument.args_fp, oldArgument.args_fp);
  assert.deepEqual({...newArgument, args_fp: oldArgument.args_fp}, oldArgument);
  const oldResult = old.want[slotFor(old, result)];
  const newResult = serving.want[slotFor(serving, result)];
  assert.notEqual(newResult.result_fp, oldResult.result_fp);
  assert.deepEqual({...newResult, result_fp: oldResult.result_fp}, oldResult);
  assert.deepEqual(serving.want[slotFor(serving, sibling)], old.want[slotFor(old, sibling)]);
}

async function exercise(root, sdk, stale) {
  const {openPlace} = await import(root + '/main/place.js');
  const {MemoryStorage} = await import(root + '/client/memory.js');
  const {Frame} = await import(root + '/client/protocol/frame.js');
  const placements = [];
  const sentSlots = [];
  let welcome;
  let offered;
  class ObservedSocket extends WebSocket {
    send(data) {
      const frame = Frame.decode(data);
      if (frame.tag === 'Hello') offered = frame.values[0];
      if (frame.tag === 'Call') {
        for (const items of frame.values) for (const item of items) sentSlots.push(item.slot);
      }
      super.send(data);
    }
  }
  const place = await openPlace('/hirsel', {
    profile: 'dev',
    storage: new MemoryStorage(),
    crashDurable: false,
    credential: async () => new TextEncoder().encode(token),
    socket(endpoint, protocols) {
      const ws = new ObservedSocket(endpoint, protocols);
      ws.addEventListener('message', ({data}) => {
        const frame = Frame.decode(new Uint8Array(data));
        if (frame.tag === 'Welcome') welcome = frame;
        if (frame.tag === 'Placed') placements.push(frame.value);
      });
      return ws;
    },
  });
  try {
    await place.whenReady();
    assert(welcome, 'the Runner sent Welcome before placement');
    assert.deepEqual(welcome.values[5], serving.identity.digest);
    assert.deepEqual(offered, sdk.want);
    assert.deepEqual(placements, sdk.stub.map(({key}, slot) =>
      stale && (key === argument || key === result) ? {tag: 'Gone'} : {tag: 'Ready', value: slot}));

    const calls = place.call.modules.main.entries;
    const gone = {tag: 'Failed', value: {tag: 'Gone'}};
    const current = updated && !stale;
    const input = current ? {value: 7, bonus: 3} : {value: 7};
    assert.deepEqual(await calls.compat_argument(input),
      stale ? gone : {tag: 'Returned', value: current ? 10 : 7});
    assert.deepEqual(await calls.compat_result(9),
      stale ? gone : {tag: 'Returned', value: {value: current ? 18n : 18}});
    assert.deepEqual(await calls.compat_sibling(41), {tag: 'Returned', value: 42});
    const called = stale ? [sibling] : [argument, result, sibling];
    assert.deepEqual(sentSlots, called.map(key => slotFor(sdk, key)));
    console.log(stale ? 'Old SDK on new Place: Gone, Gone, Ready; sibling returned 42'
      : 'Matching SDK on serving Place: all entries Ready; all three calls returned');
  } finally {
    await place.close();
  }
}

await exercise('./old-sdk', old, updated);
if (updated) await exercise('./app/web/dist/sdk', serving, false);
