import assert from 'node:assert/strict';
import {existsSync, readFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {once} from 'node:events';
import path from 'node:path';
import {Hirsel17, served} from './hirsel17.ts';

const {chromium} = await import(process.argv[2]);
const place = served();
const open = await Hirsel17.load(place);
const net = open({project: 7n, cards: [], roster: {A: {read: true, write: true}}, tallies: [{counter: 1n, value: 4n}]});
const worker = `
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', event => event.respondWith((async () => {
  const cache = await caches.open('board');
  const saved = await cache.match(event.request);
  if (saved) return saved;
  const response = await fetch(event.request);
  await cache.put(event.request, response.clone());
  return response;
})()));
`;
const server = createServer(({url, headers}, res) => {
  if (url === '/') return res.end('<!doctype html><title>Board</title>');
  res.setHeader('Content-Type', 'text/javascript');
  if (url === '/worker.js') return res.end(worker);
  if (/^\/(client\/(protocol\/)?|generated\/)[\w-]+\.js$/.test(url)) {
    const file = url.startsWith('/generated/') && !existsSync('.' + url) && place
      ? path.join(place.sdk, url.slice('/generated/'.length))
      : '.' + url;
    const accept = String(headers['accept-encoding'] ?? '');
    if (/\bbr\b/.test(accept) && existsSync(file + '.br')) {
      res.setHeader('Content-Encoding', 'br');
      res.setHeader('Vary', 'Accept-Encoding');
      return res.end(readFileSync(file + '.br'));
    }
    if (/\bgzip\b/.test(accept) && existsSync(file + '.gz')) {
      res.setHeader('Content-Encoding', 'gzip');
      res.setHeader('Vary', 'Accept-Encoding');
      return res.end(readFileSync(file + '.gz'));
    }
    return res.end(readFileSync(file));
  }
  res.writeHead(404).end();
});

// One page-side client. `storage` picks the host: `kept` is IndexedDB with a code cache, `plain` is
// IndexedDB without one, `memory` is MemoryStorage. `release` is the verified code the host boots
// offline: the served generated module, none, or bytes that are not the served module.
async function boot({url, token, offline = false, storage: kind = 'kept', release: code = 'served', watchMs = 0}) {
  const {BrowserStorage, Client, MemoryStorage, local, releaseArtifact} = await import('/client/client.js');
  const {bind, identity, kind: kinds, stub, want} = await import('/generated/entries.js');
  const served = new Uint8Array(await (await fetch('/generated/entries.js')).arrayBuffer());
  const release = code === 'none' ? undefined
    : [await releaseArtifact('entries.js', code === 'served' ? served : new TextEncoder().encode('// another release'))];
  const storage = kind === 'memory' ? new MemoryStorage()
    : new BrowserStorage('board', kind === 'kept' ? {codeBytesMax: 1 << 20} : {});
  const client = await Client.open({url, storage, crashDurable: kind !== 'memory', wants: want, kinds, stubs: stub, identity,
    credential: async () => Uint8Array.from(token), ...(release && {offline: {release}})});
  try {
    const bound = bind(client);
    const handle = bound.subscribeDecoded.modules.main.entries.board_tally(1n);
    const view = local(handle);
    const seen = [], states = [];
    const select = s => s.rows('tallies').map(rows => rows[0].value.value.value);
    const stop = client.observeState(() => states.push(client.state));
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('Board boot did not settle')), 10000);
      const done = () => { clearTimeout(timer); setTimeout(resolve, watchMs); };
      view.watch(select, undefined, row => {
        if (row.tag === 'Ready') {
          seen.push({basis: row.observation.basis.freshness, tally: row.observation.value});
          if (!offline && row.observation.basis.freshness === 'live') done();
        } else seen.push(row);
      });
      if (offline) {
        let backoff = false;
        const settle = () => { if (!backoff && client.state === 'Backoff') { backoff = true; done(); } };
        client.observeState(settle);
        settle();
      }
    });
    const caller = client.currentCaller;
    if (!offline && caller && kind === 'kept') await client.kept.setOffline(caller, 'allow');
    const pin = await client.pin(handle);
    const viewPin = await view.pin();
    const overLimit = await client.pin(handle, 4);
    let undeclaredPin = null;
    if (!offline && kind === 'kept' && code === 'served') {
      const effects = bound.subscribeDecoded.modules.main.entries.board_effects(undefined);
      const effectsView = local(effects);
      await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('effects did not settle')), 10000);
        const done = () => { clearTimeout(timer); resolve(); };
        if (effects.value().tag === 'Ready') return done();
        const stopEffects = client.observe(() => { if (effects.value().tag === 'Ready') { stopEffects(); done(); } });
      });
      undeclaredPin = {direct: await client.pin(effects, 1 << 20), view: await effectsView.pin()};
      effectsView.close();
    }
    const kept = caller ? (await client.kept.list(caller)).map(h => ({pin: h.pin, state: h.state})) : [];
    const result = {id: kind === 'memory' ? null : (await storage.read()).installation, kept, seen, states, state: client.state,
      pin: pin.tag === 'Ready' ? {tag: 'Ready', pin: pin.pin, bytes: pin.bytes} : pin,
      viewPin: viewPin.tag === 'Ready' ? {tag: 'Ready', basis: viewPin.basis.id} : viewPin,
      overLimit, undeclaredPin};
    stop();
    view.close();
    return result;
  } finally { await client.close(); }
}

// Revokes the installation's kept records as an account change does, then lists them.
async function revoke() {
  const {BrowserStorage, KeptImages, decodeHeader} = await import('/client/client.js');
  const storage = new BrowserStorage('board', {codeBytesMax: 1 << 20});
  const state = await storage.read();
  const kept = new KeptImages(storage, 1 << 24, () => ({caller: state.caller, generation: state.generation}));
  await kept.revoke();
  const listed = (await kept.list(state.caller)).length;
  const headers = await Promise.all((await storage.kept.headers()).map(async ([key, bytes]) =>
    (await decodeHeader(bytes, key)).state));
  const contents = (await storage.kept.contents()).size, codes = (await storage.kept.codes()).size;
  storage.close();
  return {listed, headers, contents, codes};
}

let browser;
try {
  await net.effects();
  const token = await net.credential('A');
  server.listen(Number(process.argv[3] ?? 0), '127.0.0.1');
  await once(server, 'listening');
  const origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(origin);
  await page.evaluate(async () => {
    await navigator.serviceWorker.register('/worker.js');
    await navigator.serviceWorker.ready;
    if (!navigator.serviceWorker.controller) await new Promise(resolve => navigator.serviceWorker.oncontrollerchange = resolve);
  });
  await page.reload();
  const args = {url: net.url, token: [...token]};
  const memory = await page.evaluate(boot, {...args, storage: 'memory'});
  const plain = await page.evaluate(boot, {...args, storage: 'plain'});
  const unreleased = await page.evaluate(boot, {...args, release: 'none'});
  const live = await page.evaluate(boot, args);
  await page.close();
  await new Promise(resolve => server.close(resolve));
  const offline = await context.newPage();
  const errors = [], frames = [];
  offline.on('websocket', socket => {
    socket.on('socketerror', error => errors.push(error));
    socket.on('framesent', () => frames.push('out'));
    socket.on('framereceived', () => frames.push('in'));
  });
  await context.setOffline(true);
  const response = await offline.goto(origin);
  assert.ok(response.fromServiceWorker());
  const otherRelease = await offline.evaluate(boot, {...args, offline: true, release: 'other'});
  const saved = await offline.evaluate(boot, {...args, offline: true, watchMs: 3000});
  const revoked = await offline.evaluate(revoke);
  const afterRevoke = await offline.evaluate(boot, {...args, offline: true});
  console.log('Chromium', browser.version(), JSON.stringify({memory, plain, unreleased, live, otherRelease, saved, revoked,
    afterRevoke, errors, frames}, (_, x) => typeof x === 'bigint' ? String(x) : x));
  const offlineRow = {tag: 'Unavailable', reason: 'Offline'};
  // Hosts that cannot keep an image answer Unsupported and reopen nothing.
  assert.deepEqual(memory.pin, {tag: 'Unsupported', capability: 'durable-storage'});
  assert.deepEqual(plain.pin, {tag: 'Unsupported', capability: 'durable-storage'});
  assert.deepEqual(unreleased.pin, {tag: 'Unsupported', capability: 'offline-release'});
  for (const control of [memory, plain, unreleased]) {
    assert.deepEqual(control.viewPin, {tag: 'Unsupported'});
    assert.deepEqual(control.kept, []);
  }
  // Online, the client pin and the view pin are one kept record: the second refreshes the first.
  assert.equal(typeof live.id, 'bigint');
  assert.deepEqual(live.seen.at(-1), {basis: 'live', tally: 4n});
  assert.equal(live.pin.tag, 'Ready');
  assert.equal(live.viewPin.tag, 'Ready');
  assert.equal(live.overLimit.tag, 'Capacity');
  assert.equal(live.overLimit.available, 4);
  assert.deepEqual(live.undeclaredPin, {direct: {tag: 'Refused', reason: 'NotPinnable'}, view: {tag: 'Refused'}});
  assert.ok(live.viewPin.basis.includes(`pin:${live.pin.pin.toString(16)}@`));
  assert.deepEqual(live.kept, [{pin: live.pin.pin, state: 'eligible'}]);
  // A release other than the one the image was pinned under reopens nothing and leaves the record.
  assert.deepEqual(otherRelease.seen.filter(row => row.basis), []);
  assert.deepEqual(otherRelease.kept, live.kept);
  // Offline on the same installation: the kept image is the view, and stays it through every Backoff.
  assert.equal(saved.id, live.id);
  assert.ok(errors.some(e => e.includes('ERR_INTERNET_DISCONNECTED')));
  assert.deepEqual(frames, []);
  const first = saved.seen.findIndex(row => row.basis);
  assert.ok(first >= 0);
  for (const row of saved.seen.slice(0, first)) assert.deepEqual(row, offlineRow);
  for (const row of saved.seen.slice(first)) assert.deepEqual(row, {basis: 'saved', tally: 4n});
  assert.ok(saved.states.filter(state => state === 'Backoff').length >= 2);
  // A pin needs the instance's own Complete; the restored image is not one. The record is kept.
  assert.equal(saved.pin.tag, 'Incomplete');
  assert.ok(saved.pin.needs.includes('complete'));
  assert.deepEqual(saved.kept, live.kept);
  // A revocation leaves only a tombstone with no content or code, and the next offline boot shows nothing saved.
  assert.deepEqual(revoked, {listed: 0, headers: ['revoked'], contents: 0, codes: 0});
  assert.deepEqual(afterRevoke.seen.filter(row => row.basis), []);
  assert.deepEqual(afterRevoke.kept, []);
} finally {
  server.close();
  await browser?.close();
  await net.close();
}
