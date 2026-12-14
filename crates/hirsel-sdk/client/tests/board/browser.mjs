import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {Hirsel16, served} from './hirsel16.ts';

const {chromium} = await import(process.argv[2]);
const open = await Hirsel16.load(served());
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
const server = createServer(({url}, res) => {
  if (url === '/') return res.end('<!doctype html><title>Board</title>');
  res.setHeader('Content-Type', 'text/javascript');
  if (url === '/worker.js') return res.end(worker);
  if (/^\/(client\/(protocol\/)?|generated\/)[\w-]+\.js$/.test(url)) return res.end(readFileSync('.' + url));
  res.writeHead(404).end();
});

async function boot({url, token, offline = false}) {
  const {Client} = await import('/client/live.js');
  const {BrowserStorage} = await import('/client/durable-browser.js');
  const {local} = await import('/client/local.js');
  const {bind, identity, kind, stub, want} = await import('/generated/entries.js');
  const storage = new BrowserStorage('board');
  const client = await Client.open({url, storage, crashDurable: true, wants: want, kinds: kind, stubs: stub, identity,
    credential: async () => Uint8Array.from(token)});
  try {
    const handle = bind(client).subscribeDecoded.modules.main.entries.board_tally(1n);
    const view = local(handle);
    const seen = [];
    const select = s => s.rows('tallies').map(rows => rows[0].value.value.value);
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('Board boot did not settle')), 10000);
      const done = () => { clearTimeout(timer); resolve(); };
      view.watch(select, undefined, row => {
        if (row.tag === 'Ready') {
          seen.push({basis: row.observation.basis.freshness, tally: row.observation.value});
          if (!offline) done();
        } else seen.push(row);
      });
      if (offline) {
        client.observeState(() => { if (client.state === 'Backoff') done(); });
        if (client.state === 'Backoff') done();
      }
    });
    const pin = await client.pin(handle, 1 << 20);
    const result = {id: (await storage.read()).installation, pin, viewPin: await view.pin(), seen, state: client.state};
    view.close();
    return result;
  } finally { await client.close(); }
}

let browser;
try {
  await net.effects();
  const token = await net.credential('A');
  server.listen({fd: Number(process.argv[3])});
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
  const live = await page.evaluate(boot, {url: net.url, token: [...token]});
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
  const saved = await offline.evaluate(boot, {url: net.url, token: [...token], offline: true});
  console.log('Chromium', browser.version(), JSON.stringify({live, saved, errors, frames},
    (_, x) => typeof x === 'bigint' ? String(x) : x));
  const pin = {tag: 'Unsupported', capability: 'durable-storage'};
  assert.equal(typeof live.id, 'bigint');
  assert.deepEqual(live.seen.at(-1), {basis: 'live', tally: 4n});
  assert.deepEqual(live.pin, pin);
  assert.deepEqual(saved.pin, pin);
  assert.deepEqual(live.viewPin, {tag: 'Unsupported'});
  assert.deepEqual(saved.viewPin, {tag: 'Unsupported'});
  assert.equal(saved.id, live.id);
  assert.ok(errors.some(e => e.includes('ERR_INTERNET_DISCONNECTED')));
  assert.deepEqual(frames, []);
  assert.ok(saved.seen.some(row => row.tag === 'Unavailable'));
  for (const row of saved.seen) {
    if (row.basis) assert.deepEqual(row, {basis: 'saved', tally: 4n});
    else assert.deepEqual(row, {tag: 'Unavailable', reason: 'Offline'});
  }
  assert.equal(saved.state, 'Backoff');
} finally {
  server.close();
  await browser?.close();
  await net.close();
}
