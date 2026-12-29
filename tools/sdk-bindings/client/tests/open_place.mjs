import assert from 'node:assert/strict';
import {Client} from '../client/live.js';
import {bind, want} from './entries.js';
import {openPlace} from './place.js';

const url = new URL('https://place.test/');
const placePath = '/place/selected/hirsel';
globalThis.location = url;
const membership = {};
const calls = [];
const listeners = new Set();
const publish = unit => { for (const listener of listeners) listener(unit); };
let nextHandle = 4;
let unsubscribed = 0;
const connection = {
  state: 'Ready',
  room(entry, bytes) {
    assert.equal(entry, want[2]);
    assert.deepEqual(bytes, Uint8Array.of(17, 0, 0, 0, 0, 0, 0, 0));
    return membership;
  },
  subscribe(entry, bytes) {
    assert.equal(entry, want[1]);
    assert.deepEqual(bytes, Uint8Array.of(17, 0, 0, 0, 0, 0, 0, 0));
    return {
      id: nextHandle++,
      value: () => ({tag: 'Pending'}),
      unsubscribe: () => unsubscribed++,
    };
  },
  observe(listener) {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
  observeState() {},
  observeIntents(listener) {
    calls.push(['observeIntents', typeof listener]);
    return () => {};
  },
  decodeIntent(intent) {
    calls.push(['decodeIntent', intent]);
    return undefined;
  },
  reconnect() {
    calls.push(['reconnect']);
  },
  whenOpen() {
    calls.push(['whenOpen']);
    return Promise.resolve();
  },
  pending(access) {
    calls.push(['pending', access]);
    return [];
  },
  async acknowledge(intent) {
    calls.push(['acknowledge', intent]);
  },
  async httpSubscribeCredential() {
    return {authorization: 'Bearer example', signal: new AbortController().signal};
  },
  async close() {},
};
await assert.rejects(openPlace('/hirsel'), {code: 'CredentialNeeded'});
await assert.rejects(openPlace('/hirsel', {credential: 'missing'}), {code: 'CredentialNeeded'});
await assert.rejects(openPlace('http://place.test/hirsel', {credential: 'anonymous', crossOrigin: true}), {code: 'InvalidPlaceOrigin'});
let http;
const auth = async () => new TextEncoder().encode('Bearer example');
const requests = [];
const fetchPlace = async (input, init) => {
  const request = new Request(input, init);
  requests.push([request.url, request.mode, request.credentials, request.redirect,
    request.headers.get('Authorization')]);
  return new Response(null, {status: 204});
};
Client.open = async ({url, credential, http: endpoint}) => {
  assert.equal(url, 'wss://place.test/place/selected/hirsel');
  http = endpoint;
  assert.equal(credential, auth);
  return connection;
};
const httpOptions = {url: 'https://place.test/place/selected/hirsel', fetch: fetchPlace};
const place = await openPlace(placePath, {
  credential: auth,
  http: httpOptions,
});
await http.fetch(http.url);
await assert.rejects(http.fetch('https://other.test/hirsel'), {code: 'InvalidPlaceOrigin'});
await assert.rejects(http.fetch('https://place.test/hirsel'), {code: 'InvalidPlaceOrigin'});
await assert.rejects(http.fetch('https://place.test/place/selected-other/hirsel'), {code: 'InvalidPlaceOrigin'});

assert.equal(place.room.modules.berths.entries.admit(17n), membership);
assert.equal(place.state, 'Ready');
place.reconnect();
place.decodeIntent(undefined);
place.observeIntents(() => {})();
await place.whenOpen();
assert.deepEqual(place.pending(), []);
assert.deepEqual(place.pending('arguments'), []);
await place.acknowledge(7n);
assert.deepEqual(calls, [
  ['reconnect'],
  ['decodeIntent', undefined],
  ['observeIntents', 'function'],
  ['whenOpen'],
  ['pending', undefined],
  ['pending', 'arguments'],
  ['acknowledge', 7n],
]);

function checkNamespace(actual, expected, path) {
  assert.equal(typeof actual, typeof expected, path);
  if (typeof expected === 'object') {
    assert.deepEqual(Object.keys(actual), Object.keys(expected), path);
    for (const [name, member] of Object.entries(expected)) {
      checkNamespace(actual[name], member, `${path}.${name}`);
    }
  }
}

for (const [name, namespace] of Object.entries(bind(connection))) {
  checkNamespace(place[name], namespace, name);
}
const subscribe = place.subscribeDecoded.modules.berths.entries.current;
const ended = [];
let changes = 0;
const active = subscribe(17n, () => changes++, reason => ended.push(reason));
const other = subscribe(17n);
assert.deepEqual(active.value(), {tag: 'Pending'});
const reason = {tag: 'Refused', value: {tag: 'NoEntry'}};
publish({tag: 'Ended', handle: other.id, reason, fates: []});
assert.deepEqual(ended, []);
publish({tag: 'Ended', handle: active.id, reason, fates: []});
publish({tag: 'Ended', handle: active.id, reason, fates: []});
publish({tag: 'Batch', content: [{handle: active.id}], events: [], fates: []});
assert.deepEqual(ended, [reason]);
assert.equal(changes, 0);
assert.equal(listeners.size, 0);
const cancelled = subscribe(17n, undefined, reason => ended.push(reason));
cancelled.unsubscribe();
publish({tag: 'Ended', reason: 'BindingRevoked', fates: []});
assert.deepEqual(ended, [reason]);
assert.equal(unsubscribed, 1);
await place.close();

Client.open = async ({credential, http: endpoint}) => {
  assert.equal(credential, undefined);
  http = endpoint;
  return connection;
};
const anonymous = await openPlace(placePath, {credential: 'anonymous', http: httpOptions});
try {
  await http.fetch(http.url);
  await http.fetch(http.url, {headers: {Authorization: 'Bearer example'}});
  await assert.rejects(http.fetch('https://other.test/hirsel'), {code: 'InvalidPlaceOrigin'});
  assert.deepEqual(requests, [
    [httpOptions.url, 'same-origin', 'omit', 'error', 'Bearer example'],
    [httpOptions.url, 'same-origin', 'omit', 'error', null],
    [httpOptions.url, 'same-origin', 'omit', 'error', 'Bearer example'],
  ]);
} finally {
  await anonymous.close();
}

for (const [origin, options] of [['http://play.local', {profile: 'dev'}],
  ['http://192.168.8.2:4000', {allowInsecure: true}], ['https://other.test', {}]]) {
  const url = origin + '/hirsel';
  const remote = await openPlace(url, {...options, crossOrigin: true, credential: 'anonymous',
    http: {url, fetch: fetchPlace, redirect: 'follow'}});
  await http.fetch(url);
  assert.deepEqual(requests.at(-1), [url, 'cors', 'omit', 'follow', null]);
  await remote.close();
}

Client.open = async () => assert.fail('an invalid endpoint must be rejected before connecting');
await assert.rejects(openPlace('/hirsel', {credential: auth, url: 'wss://other.test/hirsel'}),
  {code: 'InvalidPlaceOrigin'});
await assert.rejects(openPlace('/hirsel', {credential: auth, http: {url: 'https://other.test/hirsel'}}),
  {code: 'InvalidPlaceOrigin'});
await assert.rejects(openPlace(placePath, {credential: auth, http: {url: 'https://place.test/place/other/hirsel'}}),
  {code: 'InvalidPlaceOrigin'});

// Offline option enables BrowserStorage code cache automatically and forwards release artifacts.
const artifact = {ref: {name: 'entries.js', bytes: 2, digest: new Uint8Array(32).fill(1)}, bytes: Uint8Array.of(1, 2)};
let seenOffline;
Client.open = async ({offline, storage}) => {
  seenOffline = {offline, codeBytesMax: storage.kept?.codeBytesMax ?? 0};
  return {
    ...connection,
    currentCaller: {issuer: 1, subject: new Uint8Array(16).fill(5)},
    kept: {tag: 'kept-proxy'},
    pin: async (handle, maxBytes) => ({tag: 'Ready', handle, maxBytes}),
    switchCaller: async next => { calls.push(['switchCaller', next.issuer]); },
  };
};
const offlinePlace = await openPlace(placePath, {credential: auth, http: httpOptions, offline: {release: [artifact]}});
assert.deepEqual(seenOffline.offline, {release: [artifact]});
assert.ok(seenOffline.codeBytesMax > 0);
assert.deepEqual(offlinePlace.currentCaller, {issuer: 1, subject: new Uint8Array(16).fill(5)});
assert.deepEqual(offlinePlace.kept, {tag: 'kept-proxy'});
assert.deepEqual(await offlinePlace.pin('h', 64), {tag: 'Ready', handle: 'h', maxBytes: 64});
await offlinePlace.switchCaller({issuer: 7, subject: new Uint8Array(16).fill(9)});
assert.deepEqual(calls.at(-1), ['switchCaller', 7]);
await offlinePlace.close();
