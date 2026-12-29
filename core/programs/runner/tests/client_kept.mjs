import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {createServer} from 'node:http';
import {access, mkdtemp, readdir, readFile, rm, stat, unlink, writeFile} from 'node:fs/promises';
import {homedir, tmpdir} from 'node:os';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';

// Kept images on a real Node installation directory. Every expectation is read back from the
// directory or from a fresh driver, never from the object that wrote it.
const sha = bytes => new Uint8Array(createHash('sha256').update(bytes).digest());
const hex = bytes => Buffer.from(bytes).toString('hex');
const callerA = {issuer: 1, subject: Uint8Array.of(...Array(16).fill(3))};
const callerB = {issuer: 1, subject: Uint8Array.of(...Array(16).fill(4))};
const streamName = '0'.repeat(31) + '1';
const queue = (caller, ordered = {}) => ({caller, id: {t: 0n, n: 1n}, minter: 2n, next: 0n, retired: false, sent: true,
  ordered: {token: 3n, epoch: 1n, genesis: false, history: {hi: 0n, lo: 1n}, branch: 0, allocated: 7n, ...ordered}});
const installation = (caller, ordered = {}, generation = 1n) =>
  ({version: 8, installation: 2n, generation, caller, directory: [streamName], streams: {[streamName]: queue(caller, ordered)}, queue: {}});
const code = (text, name = 'board.js') => {
  const bytes = new TextEncoder().encode(text);
  return {ref: {name, digest: sha(bytes), bytes: bytes.length}, bytes};
};
const releaseOne = [code('export const board = 1;')];
const snapshot = n => ({value: Uint8Array.of(n, n), rows: [{slot: 0, key: Uint8Array.of(1), value: Uint8Array.of(n, 9)}]});
const basis = version => ({deployment: new Uint8Array(32).fill(5), history: {hi: 0n, lo: 1n}, branch: 0, version});
const everything = [{slot: 0, cover: {tag: 'Covered', spans: [[null, null]], tail: null}}];
const proof = caller => ({caller, history: {hi: 0n, lo: 1n}, generation: 1n, token: 3n, stream: {t: 0n, n: 1n}});
const request = (caller, n, through = 4n, extra = {}) => ({
  key: `${caller.subject[0]}.board`, caller, snapshot: snapshot(n), cover: everything, basis: basis(BigInt(n)),
  progress: [{proof: proof(caller), through}], release: releaseOne, maxBytes: 4096, needs: [], ...extra,
});

export function keptLaws({runtime, setup, ready, settle, wire}) {
  const {NodeStorage, KeptImages} = runtime;
  const content = n => runtime.encodeContent(runtime.normalizeContent(snapshot(n), everything));
  const roots = [];
  async function device(caller = callerA, {bytesMax = 1 << 16, codeBytesMax = 1 << 12} = {}) {
    const dir = await mkdtemp(join(tmpdir(), 'hirsel-kept-'));
    roots.push(dir);
    const storage = new NodeStorage(dir, {codeBytesMax});
    const lease = await storage.lock('install', true);
    try { await storage.write(installation(caller)); } finally { await lease.release(); }
    return {dir, storage, kept: new KeptImages(storage, bytesMax, () => ({caller, generation: 1n})), caller, bytesMax, codeBytesMax};
  }
  // A cold boot: a new process sees only the directory.
  const reopen = ({dir, bytesMax, codeBytesMax}, caller = null) => {
    const storage = new NodeStorage(dir, {codeBytesMax});
    return {storage, kept: new KeptImages(storage, bytesMax, () => caller && {caller, generation: 1n})};
  };
  const files = async (dir, sub) => (await readdir(join(dir, sub)).catch(() => [])).filter(n => !n.startsWith('.')).sort();
  const open = async (d, caller = d.caller, release = releaseOne.map(a => a.ref)) => {
    const {storage, kept} = reopen(d);
    return kept.open(`${caller.subject[0]}.board`, caller, release, await storage.read());
  };
  const rewrite = async (d, state) => {
    const lease = await d.storage.lock('install', true);
    try { await d.storage.write(state); } finally { await lease.release(); }
  };
  const tests = {};
  const cleanup = async () => { for (const dir of roots.splice(0)) await rm(dir, {recursive: true, force: true}); delete crypto.subtle.digest; };

  tests.kept_pin_refresh_and_strict_tokens = async () => {
    try {
      const d = await device();
      const first = await d.kept.pin(request(callerA, 1));
      assert.equal(first.tag, 'Ready');
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'Policy'}, 'an offline reopen is locked until the device allows it');
      await d.kept.setOffline(callerA, 'allow');
      const saved = await open(d);
      assert.equal(saved.tag, 'Saved');
      assert.deepEqual([saved.snapshot, saved.pin, saved.historical], [snapshot(1), first.pin, false]);

      const [blob] = await files(d.dir, 'kept-content');
      const [header] = await files(d.dir, 'kept');
      const before = await stat(join(d.dir, 'kept-content', blob), {bigint: true});
      const headerBefore = await readFile(join(d.dir, 'kept', header));
      const refreshed = await d.kept.refresh(request(callerA, 1, 9n), first.pin, false);
      assert.deepEqual([refreshed.tag, refreshed.pin], ['Ready', first.pin], 'a refresh keeps the pin identity');
      const after = await stat(join(d.dir, 'kept-content', blob), {bigint: true});
      assert.deepEqual([await files(d.dir, 'kept-content'), after.ino, after.mtimeNs], [[blob], before.ino, before.mtimeNs],
        'a progress-only refresh rewrites the header and leaves the content alone');
      assert.notDeepEqual(await readFile(join(d.dir, 'kept', header)), headerBefore);

      const key = request(callerA, 1).key;
      await d.storage.putImage(key, runtime.encodeSnapshot(key, snapshot(7)), d.bytesMax);
      assert.deepEqual((await open(d)).snapshot, snapshot(1), 'an ordinary snapshot write never replaces a kept record');

      const second = await d.kept.pin(request(callerA, 2));
      assert.notEqual(second.pin, first.pin, 'an explicit pin mints a new identity');
      assert.equal(await first.unpin(), false, 'a stale unpin token removes nothing');
      assert.equal((await open(d)).pin, second.pin);
      assert.deepEqual(await files(d.dir, 'kept-content'), [hex(sha(content(2)))],
        'the replaced content is collected');
      assert.equal(await second.unpin(), true);
      assert.deepEqual([await files(d.dir, 'kept'), await files(d.dir, 'kept-content'), await files(d.dir, 'kept-code')], [[], [], []]);
    } finally { await cleanup(); }
  };

  tests.kept_capacity_and_unsupported = async () => {
    try {
      const blob = content(1).length;
      const d = await device();
      assert.deepEqual(await d.kept.pin(request(callerA, 1, 4n, {maxBytes: blob - 1})),
        {tag: 'Capacity', required: blob, available: blob - 1}, 'an image over its declared max_bytes');
      assert.deepEqual(await d.kept.pin(request(callerA, 1, 4n, {maxBytes: null})), {tag: 'Refused', reason: 'NotPinnable'});
      assert.deepEqual(await d.kept.pin(request(callerA, 1, 4n, {needs: ['slot 1']})), {tag: 'Incomplete', needs: ['slot 1']});
      assert.deepEqual(await d.kept.pin(request(callerA, 1, 4n, {release: []})), {tag: 'Unsupported', capability: 'offline-release'});
      assert.deepEqual(await d.kept.pin(request(callerB, 1)), {tag: 'Refused', reason: 'Caller'});
      const bad = [{ref: releaseOne[0].ref, bytes: new TextEncoder().encode('export const board = 2;')}];
      assert.deepEqual(await d.kept.pin(request(callerA, 1, 4n, {release: bad})), {tag: 'Refused', reason: 'CodeDigest'});
      const memory = new KeptImages(new runtime.MemoryStorage(), 1 << 16, () => ({caller: callerA, generation: 1n}));
      assert.deepEqual(await memory.pin(request(callerA, 1)), {tag: 'Unsupported', capability: 'durable-storage'});
      assert.deepEqual([await files(d.dir, 'kept'), await files(d.dir, 'kept-content'), await files(d.dir, 'kept-code')], [[], [], []],
        'a refused pin writes nothing');

      // Quota: ordinary snapshots are evicted for a pin, oldest first; a pin is never evicted.
      const probe = await device();
      await probe.kept.pin(request(callerA, 1));
      const [probeHeader] = await files(probe.dir, 'kept');
      const keptBytes = (await stat(join(probe.dir, 'kept', probeHeader))).size - 4 - request(callerA, 1).key.length
        + content(1).length;
      const tight = await device(callerA, {bytesMax: keptBytes + 2 * 150 + 50, codeBytesMax: releaseOne[0].bytes.length});
      const imageName = key => createHash('sha256').update(key).digest('hex');
      for (const n of [1, 2, 3]) {
        await tight.storage.putImage(`ordinary.${n}`, new Uint8Array(150).fill(n), tight.bytesMax);
        await new Promise(resolve => setTimeout(resolve, 5));
      }
      assert.equal((await tight.kept.pin(request(callerA, 1))).tag, 'Ready');
      assert.deepEqual(await files(tight.dir, 'images'), ['ordinary.2', 'ordinary.3'].map(imageName).sort(),
        'the oldest ordinary snapshot made room for the pin');
      await tight.storage.putImage('ordinary.4', new Uint8Array(590), tight.bytesMax);
      assert.equal((await files(tight.dir, 'images')).includes(imageName('ordinary.4')), false,
        'an ordinary snapshot with no room beside the pin is not stored');
      assert.equal((await reopen(tight).kept.list(callerA)).length, 1);
      const codeTight = await device(callerA, {codeBytesMax: releaseOne[0].bytes.length});
      await codeTight.kept.pin(request(callerA, 1));
      const other = code('export const other = 1;', 'other.js');
      assert.deepEqual(await codeTight.kept.pin({...request(callerA, 2), key: 'second', release: [other]}),
        {tag: 'Capacity', required: other.bytes.length, available: 0}, 'the code cache is bounded on its own');
      const huge = await tight.kept.pin({...request(callerA, 2), key: 'second', snapshot: {value: new Uint8Array(500), rows: []}});
      assert.equal(huge.tag, 'Capacity', 'quota exhaustion refuses a second pin rather than evicting the first');
      await tight.kept.setOffline(callerA, 'allow');
      assert.deepEqual((await open(tight)).snapshot, snapshot(1));
    } finally { await cleanup(); }
  };

  tests.kept_open_verifies_code_and_data = async () => {
    try {
      const d = await device();
      await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      const [artifact] = await files(d.dir, 'kept-code');
      const [blob] = await files(d.dir, 'kept-content');
      const other = [code('export const board = 1;', 'next.js').ref];
      assert.deepEqual(await open(d, callerA, other), {tag: 'Refused', reason: 'Release'}, 'another release, even with the same bytes');
      assert.deepEqual(await open(d, callerB), {tag: 'Refused', reason: 'Policy'});
      const codeBytes = await readFile(join(d.dir, 'kept-code', artifact));
      await writeFile(join(d.dir, 'kept-code', artifact), Buffer.from('export const board = 9;'));
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'CodeCorrupt'});
      await unlink(join(d.dir, 'kept-code', artifact));
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'CodeMissing'});
      await writeFile(join(d.dir, 'kept-code', artifact), codeBytes);
      const data = await readFile(join(d.dir, 'kept-content', blob));
      data[data.length - 1] ^= 1;
      await writeFile(join(d.dir, 'kept-content', blob), data);
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'DataCorrupt'});
      await unlink(join(d.dir, 'kept-content', blob));
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'DataMissing'});
    } finally { await cleanup(); }
  };

  // A record of another format is refused by every path and left byte for byte.
  tests.kept_incompatible_record_refused_without_mutation = async () => {
    try {
      const d = await device();
      const done = await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      const [header] = await files(d.dir, 'kept');
      const path = join(d.dir, 'kept', header);
      const bytes = await readFile(path);
      const key = request(callerA, 1).key;
      bytes[4 + new TextEncoder().encode(key).length + 3] = 0x32; // HSK2
      await writeFile(path, bytes);
      const dump = async () => Promise.all(['kept', 'kept-content', 'kept-code'].map(async sub =>
        Promise.all((await files(d.dir, sub)).map(async name => [sub, name, hex(await readFile(join(d.dir, sub, name)))]))));
      const before = await dump();
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'Corrupt'});
      assert.deepEqual(await d.kept.pin(request(callerA, 2)), {tag: 'Refused', reason: 'Corrupt'});
      assert.deepEqual(await d.kept.refresh(request(callerA, 1, 9n), done.pin, false), {tag: 'Refused', reason: 'Corrupt'});
      assert.equal(await done.unpin(), false);
      await d.kept.suspend(callerA);
      await d.kept.collect();
      assert.deepEqual(await dump(), before, 'no write, deletion or collection touched the installation');
      await d.kept.remove(callerA);
      assert.deepEqual(await dump(), before, 'removal by Caller cannot claim a record it cannot read');
    } finally { await cleanup(); }
  };

  tests.kept_revocation_tombstones_and_isolates_accounts = async () => {
    try {
      const d = await device();
      await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      const [header] = await files(d.dir, 'kept');
      const staged = d.kept.pin({...request(callerA, 2), key: 'late'});
      await d.kept.revoke();
      assert.deepEqual(await staged, {tag: 'Refused', reason: 'Revoked'}, 'a pin staged before a revocation never lands');
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'Revoked'});
      assert.deepEqual([(await files(d.dir, 'kept')).length, await files(d.dir, 'kept-content'), await files(d.dir, 'kept-code')],
        [1, [], []], 'the record is a tombstone holding no account data');
      assert.deepEqual(await reopen(d).kept.list(callerA), []);
      const unframed = join(d.dir, 'kept', 'f'.repeat(64));
      await writeFile(unframed, Uint8Array.of(1, 2));
      await d.kept.revoke();
      assert.deepEqual(await files(d.dir, 'kept'), [header], 'a revocation deletes a header it cannot read');
      assert.equal((await d.kept.pin(request(callerA, 3))).tag, 'Ready', 'a new Complete after the revocation may pin again');
      await d.kept.remove(callerA);
      assert.deepEqual([await files(d.dir, 'kept'), await files(d.dir, 'kept-content')], [[], []], 'removal deletes strictly');
    } finally { await cleanup(); }
  };

  // Crash at every durable step of a first pin and of a replacing pin. Each cut leaves the old
  // record or the new one, whole, and a later collection leaves only referenced bytes.
  tests.kept_crash_cuts = async () => {
    try {
      for (const replacing of [false, true]) {
        for (let cut = 0; ; cut++) {
          const d = await device();
          if (replacing) await d.kept.pin(request(callerA, 1));
          await d.kept.setOffline(callerA, 'allow');
          const driver = d.storage.kept;
          let steps = 0, published = false;
          for (const name of ['putCode', 'putContent', 'swap', 'deleteContent', 'deleteCode', 'evictOrdinary']) {
            const real = driver[name].bind(driver);
            driver[name] = async (...args) => {
              if (steps++ >= cut) throw new Error('crash');
              const out = await real(...args);
              if (name === 'swap') published = true;
              return out;
            };
          }
          const result = await d.kept.pin(request(callerA, 2)).catch(() => 'crashed');
          const found = await open(d);
          const expected = published ? snapshot(2) : replacing ? snapshot(1) : undefined;
          if (expected) assert.deepEqual([found.tag, found.snapshot], ['Saved', expected], `cut ${cut}`);
          else assert.deepEqual(found, {tag: 'Refused', reason: 'NotKept'}, `cut ${cut}`);
          await reopen(d).kept.collect();
          const named = (await reopen(d).kept.list(callerA)).map(h => hex(h.content.digest));
          assert.deepEqual(await files(d.dir, 'kept-content'), named, `cut ${cut}: only referenced content survives`);
          if (result !== 'crashed') { assert.equal(result.tag, 'Ready'); break; }
        }
      }
    } finally { await cleanup(); }
  };

  tests.kept_suspension_epoch = async () => {
    try {
      const d = await device();
      const first = await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      const staged = d.kept.pin({...request(callerA, 2), key: 'late'});
      await d.kept.suspend(callerA);
      assert.deepEqual(await staged, {tag: 'Refused', reason: 'Suspended'}, 'a pin staged before a Reset never lands');
      assert.deepEqual(await open(d), {tag: 'Refused', reason: 'Suspended'});
      assert.deepEqual(await d.kept.pin(request(callerA, 2)), {tag: 'Refused', reason: 'Suspended'},
        'a new explicit pin cannot re-arm a suspended record');
      assert.deepEqual(await d.kept.refresh(request(callerA, 2), first.pin, false), {tag: 'Refused', reason: 'Suspended'});
      assert.equal((await d.kept.refresh(request(callerA, 2), first.pin, true)).tag, 'Ready');
      assert.deepEqual((await open(d)).snapshot, snapshot(2), 'a new Complete makes the record eligible again');
    } finally { await cleanup(); }
  };

  // A collection that runs while a pin is staged must not leave the pin naming deleted bytes.
  tests.kept_collect_during_staging = async () => {
    try {
      const d = await device();
      await d.kept.setOffline(callerA, 'allow');
      const driver = d.storage.kept;
      // Each staged write is followed by a collection, as from another pin's cleanup; a re-put
      // under the commit lease is not.
      const collected = new Set();
      for (const name of ['putContent', 'putCode']) {
        const real = driver[name].bind(driver);
        driver[name] = async (...args) => {
          await real(...args);
          if (!collected.has(name)) { collected.add(name); await d.kept.collect(); }
        };
      }
      assert.equal((await d.kept.pin(request(callerA, 1))).tag, 'Ready');
      assert.deepEqual((await open(d)).snapshot, snapshot(1));
    } finally { await cleanup(); }
  };

  // Two installations of one board on one device: each boots cold and offline from its own
  // directory, and only with the release, the data and the policy all matching.
  tests.kept_cold_offline_boot_two_installations = async () => {
    try {
      const a = await device(callerA), b = await device(callerB);
      await a.kept.pin(request(callerA, 1));
      await b.kept.pin(request(callerB, 2));
      await a.kept.setOffline(callerA, 'allow');
      const bootA = await open(a), bootB = await open(b);
      assert.deepEqual([bootA.tag, bootA.snapshot], ['Saved', snapshot(1)]);
      assert.deepEqual(bootB, {tag: 'Refused', reason: 'Policy'}, 'the second installation never allowed offline reopen');
      await b.kept.setOffline(callerB, 'allow');
      assert.deepEqual((await open(b)).snapshot, snapshot(2));
      assert.deepEqual(await open(a, callerB), {tag: 'Refused', reason: 'Policy'}, 'one directory never opens the other account');
      await a.kept.setOffline(callerA, 'locked');
      assert.deepEqual(await open(a), {tag: 'Refused', reason: 'Policy'}, 'locking keeps the record and refuses the reopen');
      assert.equal((await reopen(a).kept.list(callerA)).length, 1);
      // A settled position past the saved prefix makes the reopen historical.
      await rewrite(a, installation(callerA, {settled: 6n}));
      await a.kept.setOffline(callerA, 'allow');
      assert.equal((await open(a)).historical, true);
    } finally { await cleanup(); }
  };

  // Through a session: a clean transport loss keeps the pin reopenable; a Reset before the loss
  // does not, and a new Binding revokes it.
  tests.kept_reset_then_disconnect = async () => {
    try {
      for (const reset of [false, true]) {
        const dir = await mkdtemp(join(tmpdir(), 'hirsel-kept-'));
        roots.push(dir);
        const h = await setup();
        h.storage.durability = 'crash';
        h.storage.kept = new runtime.NodeKept(dir, join(dir, 'images'), 1 << 12);
        await ready(h);
        const caller = h.storage.raw.caller;
        const pinned = await h.client.kept.pin({...request(caller, 1), key: 'board'});
        assert.equal(pinned.tag, 'Ready');
        await h.client.kept.setOffline(caller, 'allow');
        const socket = h.server.sockets[0];
        // A slow disk: each header swap after the pin takes real time.
        const swap = h.storage.kept.swap.bind(h.storage.kept);
        h.storage.kept.swap = async (...args) => { await new Promise(resolve => setTimeout(resolve, 30)); return swap(...args); };
        if (reset) { h.server.emit(socket, {tag: 'Reset', values: [2n, {tag: 'Holder'}, 0n, [], [], []]}); await settle(); }
        h.server.close(socket, 1006, ''); await settle();
        // The host opens at once, before the suspension's disk writes can have finished.
        const found = await h.client.kept.open('board', caller, releaseOne.map(a => a.ref), h.storage.raw);
        if (reset) assert.deepEqual(found, {tag: 'Refused', reason: 'Suspended'}, 'Reset before the loss suspends the pin');
        else assert.deepEqual([found.tag, found.snapshot], ['Saved', snapshot(1)], 'a clean loss reopens the saved image');
        await h.client.close();
      }
    } finally { await cleanup(); }
  };
  // A window certifies absence only inside its spans; the rows alone never say which keys are absent.
  tests.kept_cover_certifies_absence_only_where_covered = async () => {
    try {
      const d = await device();
      await d.kept.setOffline(callerA, 'allow');
      const k = n => Uint8Array.of(n);
      const rows = {value: Uint8Array.of(1), rows: [{slot: 0, key: k(15), value: Uint8Array.of(7)}]};
      const window = (key, spans, tail = null) => d.kept.pin({...request(callerA, 1), key, snapshot: rows,
        cover: [{slot: 0, cover: spans ? {tag: 'Covered', spans, tail} : {tag: 'Opaque'}}]});
      const saved = key => reopen(d).kept.open(key, callerA, releaseOne.map(a => a.ref), installation(callerA));
      for (const [key, spans] of [['a', [[k(10), k(20)]]], ['b', [[k(10), k(30)]]], ['split', [[k(15), k(20)], [k(30), k(30)], [k(10), k(15)]]],
        ['none', []], ['opaque', null]]) assert.equal((await window(key, spans)).tag, 'Ready', key);
      const digest = async key => hex((await reopen(d).kept.list(callerA)).find(h => h.key === key).content.digest);
      assert.notEqual(await digest('a'), await digest('b'), 'two windows over the same rows are different images');
      assert.equal(await digest('split'), await digest('a'), 'one certified key set has one encoding');
      assert.notEqual(await digest('none'), await digest('opaque'));
      const a = await saved('a'), b = await saved('b');
      assert.deepEqual(a.cover, [{slot: 0, cover: {tag: 'Covered', spans: [[k(10), k(20)]], tail: null}}], 'the cover survives a cold reopen');
      const ask = (image, n) => runtime.lookup(image, 0, k(n));
      assert.deepEqual([ask(a, 15), ask(a, 10), ask(a, 19), ask(a, 20), ask(a, 25), ask(a, 9)],
        [{tag: 'Known', row: Uint8Array.of(7)}, {tag: 'Known', row: null}, {tag: 'Known', row: null},
          {tag: 'NeedsData'}, {tag: 'NeedsData'}, {tag: 'NeedsData'}]);
      assert.deepEqual(ask(b, 25), {tag: 'Known', row: null});
      for (const key of ['none', 'opaque']) assert.deepEqual(ask(await saved(key), 12), {tag: 'NeedsData'}, key);
      assert.deepEqual(await d.kept.pin({...request(callerA, 1), key: 'bare', cover: []}), {tag: 'Refused', reason: 'Cover'},
        'rows of a slot with no cover are refused');
    } finally { await cleanup(); }
  };

  // A restored prefix answers only for the very queue it was saved from.
  tests.kept_restored_progress_attestation = async () => {
    try {
      const d = await device();
      await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      const through = {proof: proof(callerA), through: 4n, attestation: {tag: 'Through', through: 4n}};
      const matching = await open(d);
      assert.deepEqual([matching.progress, matching.historical], [[through], false]);
      for (const [name, state] of [['generation', installation(callerA, {}, 2n)], ['token', installation(callerA, {token: 4n})],
        ['history', installation(callerA, {history: {hi: 0n, lo: 2n}})]]) {
        await rewrite(d, state);
        const found = await open(d);
        assert.deepEqual([found.progress, found.historical],
          [[{...through, attestation: {tag: 'Unattested'}}], true], `another ${name} leaves the prefix unattested`);
      }
      await rewrite(d, installation(callerA));
      assert.deepEqual((await open(d)).progress, [through]);
      // An installation generation is 128 random bits, and a prefix saved under one is kept and attested.
      const wide = (1n << 127n) + 5n, widened = {...proof(callerA), generation: wide};
      await rewrite(d, installation(callerA, {}, wide));
      const kept = new KeptImages(d.storage, d.bytesMax, () => ({caller: callerA, generation: wide}));
      assert.equal((await kept.pin(request(callerA, 2, 4n, {progress: [{proof: widened, through: 4n}]}))).tag, 'Ready');
      assert.deepEqual((await open(d)).progress, [{proof: widened, through: 4n, attestation: {tag: 'Through', through: 4n}}]);
    } finally { await cleanup(); }
  };

  // The installation's bound account decides, not only the record's: a switch hides the image.
  tests.kept_account_switch_hides_image = async () => {
    try {
      const d = await device();
      await d.kept.pin(request(callerA, 1));
      await d.kept.setOffline(callerA, 'allow');
      for (const state of [installation(callerB), {...installation(null), directory: [], streams: {}}]) {
        await rewrite(d, state);
        assert.deepEqual(await open(d), {tag: 'Refused', reason: 'Caller'});
      }
      await rewrite(d, installation(callerA));
      assert.equal((await open(d)).tag, 'Saved');
    } finally { await cleanup(); }
  };

  // Through a real Client and its LocalFeed: a host pin, a transport loss and a cold boot that
  // never reaches the server. Every expectation is read from the handle, its feed or the directory.
  const {want, batch, complete, delta, row, bytes} = wire;
  const query = {...want, identity: bytes(3), recovery: {tag: 'None'}};
  const pinnable = {tag: 'Pinnable', maxBytes: 4096n};
  const spec = (retention = pinnable) => ({query: {want: query, slots: [{name: 0}], retention}, args: undefined, codec: {}});
  const read = handle => [handle.value(), handle.get(0, bytes(1)), handle.get(0, bytes(2))];
  // The kept-store operations and digests the client has started and that have not ended.
  const busy = new Set();
  const track = work => { const done = () => busy.delete(work); busy.add(work); work.then(done, done); return work; };
  const tracked = driver => new Proxy(driver, {get: (target, name) =>
    typeof target[name] === 'function' ? (...args) => track(target[name](...args)) : target[name]});
  async function host({kept = true, release = releaseOne, storage, offline = true, prepare} = {}) {
    const dir = await mkdtemp(join(tmpdir(), 'hirsel-kept-'));
    roots.push(dir);
    crypto.subtle.digest = (...args) => track(SubtleCrypto.prototype.digest.apply(crypto.subtle, args));
    const h = await setup(storage, {wants: [want, query], kinds: ['transact', 'query'], ...(release && {offline: {release}}),
      prepare: server => { server.revision = new Uint8Array(32).fill(5); prepare?.(server); }});
    if (kept && !storage) { h.storage.durability = 'crash'; h.storage.kept = tracked(new runtime.NodeKept(dir, join(dir, 'images'), 1 << 12)); }
    if (offline) await ready(h);
    h.dir = dir;
    return h;
  }
  // A cold boot of the same installation with the server unreachable.
  const coldBoot = (h, extra = {}) => host({storage: h.storage, offline: false, prepare: server => { server.welcome = false; }, ...extra});
  const view = async (h, retention) => {
    const handle = h.client.subscribe(query, bytes(1));
    const feed = runtime.localFeeds(h.client).attach(handle, spec(retention));
    await disk();
    return {handle, feed};
  };
  const emit = async (h, frame) => { h.server.emit(h.server.sockets.at(-1), frame); await settle(); };
  async function pinned(extra) {
    const h = await host(extra), v = await view(h);
    assert.deepEqual(await v.feed.pin(), {tag: 'Incomplete', missing: []}, 'no image yet');
    await emit(h, batch(1n, [complete(0, [row(0, 1, 41), row(0, 2, 42)], bytes(90))]));
    const pin = await v.feed.pin();
    assert.equal(pin.tag, 'Ready');
    h.caller = h.storage.raw.caller;
    await h.client.kept.setOffline(h.caller, 'allow');
    return {h, ...v, pin};
  }
  // Kept reads touch the disk, so a reopen lands once every operation it started has ended.
  const disk = async () => {
    await settle();
    while (busy.size) { await Promise.allSettled(busy); await settle(); }
  };
  const lose = async h => { h.server.close(h.server.sockets.at(-1), 1006, ''); await disk(); };
  const headers = async h => (await new runtime.NodeKept(h.dir, join(h.dir, 'images'), 1 << 12).headers()).map(([k]) => k);

  tests.kept_feed_pin_survives_loss_and_cold_boot = async () => {
    try {
      const {h, handle, feed, pin} = await pinned();
      const [header] = await h.client.kept.list(h.caller);
      await emit(h, batch(2n, [delta(0, [row(0, 1, 43)])]));
      await disk();
      const [refreshed] = await h.client.kept.list(h.caller);
      assert.deepEqual([refreshed.pin, refreshed.basis.version], [header.pin, 2n], 'a publication refreshes the pin under its identity');
      // An ordinary snapshot written late, with older rows, never decides what the pin reopens.
      const key = [...h.storage.images.keys()][0];
      h.storage.images.set(key, h.storage.images.get(key));
      const late = structuredClone(h.storage.images.get(key)), pinnedView = read(handle);
      assert.equal(pinnedView[0].tag, 'Ready');
      await lose(h);
      assert.deepEqual(read(handle), pinnedView, 'a transport loss reopens the kept image');
      assert.deepEqual([handle.current(), feed.current().tag, feed.current().basis.freshness], [false, 'Ready', 'saved']);
      await h.client.close();
      h.storage.images.set(key, late.map((b, i) => i === late.length - 1 ? b ^ 1 : b));
      const cold = await coldBoot(h), again = await view(cold);
      assert.deepEqual(read(again.handle), pinnedView, 'a cold boot reopens the kept image');
      assert.deepEqual([again.feed.current().tag, again.feed.current().basis.freshness], ['Ready', 'saved']);
      assert.equal(pin.basis.freshness, 'live');
      await cold.client.close();
    } finally { await cleanup(); }
  };

  // Every host or query that cannot keep the image answers without writing anything.
  tests.kept_feed_pin_fails_closed = async () => {
    try {
      for (const [name, extra, retention, expected] of [
        ['memory host', {kept: false}, pinnable, {tag: 'Unsupported'}],
        ['no verified release', {release: null}, pinnable, {tag: 'Unsupported'}],
        ['cached query', {}, {tag: 'Cached'}, {tag: 'Refused'}],
        ['over the declared bound', {}, {tag: 'Pinnable', maxBytes: 4n}, {tag: 'Capacity', required: 0n, available: 4n}],
      ]) {
        const h = await host(extra), v = await view(h, retention);
        await emit(h, batch(1n, [complete(0, [row(0, 1, 41)], bytes(90))]));
        const result = await v.feed.pin();
        if (expected.tag === 'Capacity') assert.deepEqual([result.tag, result.available], ['Capacity', 4n], name);
        else assert.deepEqual(result, expected, name);
        assert.deepEqual(await headers(h), [], `${name} writes no kept record`);
        await h.client.close();
      }
    } finally { await cleanup(); }
  };

  // A Reset before the loss and a change of account both leave nothing to reopen, though an
  // ordinary snapshot of the image is still stored.
  tests.kept_feed_reset_or_account_change_never_reopens = async () => {
    try {
      {
        const {h, handle} = await pinned();
        await emit(h, {tag: 'Reset', values: [2n, {tag: 'Holder'}, 0n, [], [], []]});
        await lose(h);
        assert.deepEqual(handle.value(), {tag: 'Pending'}, 'a Reset suspends the pin before the loss');
        await h.client.close();
        assert.equal(h.storage.images.size, 1);
        const cold = await coldBoot(h), again = await view(cold);
        assert.deepEqual([again.handle.value(), again.feed.current().tag], [{tag: 'Pending'}, 'Unavailable']);
        await cold.client.close();
      }
      {
        const {h} = await pinned();
        await lose(h); await h.client.close();
        const other = {issuer: 2, subject: bytes(...Array(16).fill(8))};
        const next = await host({storage: h.storage, prepare: server => { server.caller = other; }});
        const again = await view(next);
        assert.deepEqual(again.handle.value(), {tag: 'Pending'}, 'another account never sees the image');
        assert.deepEqual(await next.client.kept.list(h.caller), [], 'the record is a tombstone');
        await next.client.close();
      }
    } finally { await cleanup(); }
  };

  // A record whose code or data no longer verifies reopens nothing and is left exactly as found.
  tests.kept_feed_cold_boot_refuses_unverified_record = async () => {
    try {
      for (const damage of ['kept-code', 'kept-content', 'kept']) {
        const {h} = await pinned();
        await h.client.close();
        const [file] = await files(h.dir, damage);
        const path = join(h.dir, damage, file), bytes0 = await readFile(path);
        await writeFile(path, bytes0.map((b, i) => i === bytes0.length - 1 ? b ^ 1 : b));
        const before = await Promise.all(['kept', 'kept-content', 'kept-code'].map(d => files(h.dir, d)));
        const cold = await coldBoot(h), again = await view(cold);
        assert.deepEqual(again.handle.value(), {tag: 'Pending'}, `damaged ${damage} reopens nothing`);
        assert.deepEqual(await Promise.all(['kept', 'kept-content', 'kept-code'].map(d => files(h.dir, d))), before, damage);
        await cold.client.close();
      }
      const {h} = await pinned({release: [code('export const board = 2;')]});
      await h.client.close();
      const cold = await coldBoot(h), again = await view(cold);
      assert.deepEqual(again.handle.value(), {tag: 'Pending'}, 'another release reopens nothing');
      await cold.client.close();
    } finally { await cleanup(); }
  };

  // A pin keeps its identity across re-pins and handle closes; only its own unpin releases it.
  tests.kept_pin_identity_and_stale_unpin = async () => {
    try {
      const {h, handle, pin} = await pinned();
      const first = (await h.client.kept.list(h.caller))[0].pin;
      handle.unsubscribe();
      await settle();
      assert.deepEqual((await h.client.kept.list(h.caller)).map(k => k.pin), [first], 'closing the handle keeps the pin');
      const v = await view(h);
      await emit(h, batch(2n, [complete(1, [row(0, 1, 44)], bytes(91))]));
      assert.equal((await v.feed.pin()).tag, 'Ready', 'a pin racing the publication refresh still lands');
      assert.deepEqual((await h.client.kept.list(h.caller)).map(k => k.pin), [first], 'a re-pin keeps the identity');
      await pin.unpin();
      assert.deepEqual(await h.client.kept.list(h.caller), []);
      const next = await v.feed.pin();
      await pin.unpin();
      const kept = await h.client.kept.list(h.caller);
      assert.equal(kept.length, 1, 'a stale unpin leaves the newer pin');
      assert.notEqual(kept[0].pin, first);
      await next.unpin();
      assert.deepEqual(await h.client.kept.list(h.caller), []);
      await h.client.close();
    } finally { await cleanup(); }
  };

  // Declared retention on stubs governs both direct `client.pin()` and `local(handle).pin()`:
  // Pinnable enforces its declared bound (never raised to fit), Cached refuses pins, Volatile
  // refuses pins and stores no ordinary snapshots, and a release mismatch refuses cold reopen.
  tests.kept_declared_retention_stub_enforcement = async () => {
    try {
      const qPin = {...want, identity: bytes(10), recovery: {tag: 'None'}};
      const qSmall = {...want, identity: bytes(11), recovery: {tag: 'None'}};
      const qCached = {...want, identity: bytes(12), recovery: {tag: 'None'}};
      const qVol = {...want, identity: bytes(13), recovery: {tag: 'None'}};
      const dummyArg = {decode: x => x};
      const stubs = [
        {key: 'm/op', args: dummyArg},
        {key: 'm/pin', args: dummyArg, retention: {tag: 'Pinnable', maxBytes: 4096n}},
        {key: 'm/small', args: dummyArg, retention: {tag: 'Pinnable', maxBytes: 12n}},
        {key: 'm/cached', args: dummyArg, retention: {tag: 'Cached'}},
        {key: 'm/vol', args: dummyArg, retention: {tag: 'Volatile'}},
      ];
      const wants = [want, qPin, qSmall, qCached, qVol];
      const kinds = ['transact', 'query', 'query', 'query', 'query'];
      // Verify `fetchRelease` discovers modules from `modules.json` and hashes every artifact.
      const filesMap = new Map([
        ['modules.json', JSON.stringify(['entries.js', 'place.js'])],
        ['entries.js', 'export const release = 1;'],
        ['place.js', 'export function openPlace() {}'],
      ]);
      const fetched = await runtime.fetchRelease('https://app.test/sdk/', undefined, async input => {
        const name = new URL(String(input)).pathname.split('/').at(-1);
        const body = filesMap.get(name);
        return body === undefined ? new Response(null, {status: 404}) : new Response(body, {status: 200});
      });
      assert.deepEqual(fetched.map(a => a.ref.name), ['entries.js', 'place.js']);
      const otherRelease = [await runtime.releaseArtifact('entries.js', new TextEncoder().encode('export const release = 2;'))];

      const openHost = async (extra = {}) => {
        const dir = await mkdtemp(join(tmpdir(), 'hirsel-kept-'));
        roots.push(dir);
        crypto.subtle.digest = (...args) => track(SubtleCrypto.prototype.digest.apply(crypto.subtle, args));
        const h = await setup(extra.storage, {
          wants, kinds, stubs, offline: {release: extra.release ?? fetched},
          prepare: server => { server.revision = new Uint8Array(32).fill(5); extra.prepare?.(server); },
        });
        if (!extra.storage) {
          h.storage.durability = 'crash';
          h.storage.kept = tracked(new runtime.NodeKept(dir, join(dir, 'images'), 1 << 16));
        }
        if (extra.online !== false) await ready(h);
        h.dir = dir;
        return h;
      };

      const h = await openHost();
      const subFor = (client, q, retention) => {
        const handle = client.subscribe(q, bytes(1), undefined,
          {query: {want: q, slots: [{name: 0}], retention}, args: undefined, codec: {}});
        const feed = client.feeds.feed(handle);
        return {handle, feed};
      };
      const vPin = subFor(h.client, qPin, stubs[1].retention);
      const vSmall = subFor(h.client, qSmall, stubs[2].retention);
      const vCached = subFor(h.client, qCached, stubs[3].retention);
      const vVol = subFor(h.client, qVol, stubs[4].retention);
      await emit(h, batch(1n, [
        complete(0, [row(0, 1, 71)], bytes(91)),
        complete(1, [row(0, 1, 72)], bytes(92)),
        complete(2, [row(0, 1, 73)], bytes(93)),
        complete(3, [row(0, 1, 74)], bytes(94)),
      ]));
      await disk();
      assert.deepEqual(h.client.currentCaller, h.storage.raw.caller);
      await h.client.kept.setOffline(h.client.currentCaller, 'allow');

      // 1. Undeclared (`Cached`) view refuses both `view.pin()` and direct `client.pin(handle, big)`.
      assert.deepEqual(await vCached.feed.pin(), {tag: 'Refused'});
      assert.deepEqual(await h.client.pin(vCached.handle, 1 << 20), {tag: 'Refused', reason: 'NotPinnable'});
      assert.deepEqual(await h.client.pin(vCached.handle), {tag: 'Refused', reason: 'NotPinnable'});

      // 2. `Volatile` view refuses pins AND stores no ordinary snapshot.
      assert.deepEqual(await vVol.feed.pin(), {tag: 'Refused'});
      assert.deepEqual(await h.client.pin(vVol.handle, 1 << 20), {tag: 'Refused', reason: 'NotPinnable'});
      const volKey = await runtime.imageKey(h.client.currentCaller, qVol, bytes(1));
      assert.equal(h.storage.images.has(volKey), false, 'Volatile query must not store an ordinary snapshot');

      // 3. `Pinnable(maxBytes: 12n)` refuses over-size image and NEVER raises its limit to fit.
      const smallView = await vSmall.feed.pin();
      assert.deepEqual([smallView.tag, smallView.available], ['Capacity', 12n]);
      const smallDirect = await h.client.pin(vSmall.handle, 1 << 20);
      assert.deepEqual([smallDirect.tag, smallDirect.available], ['Capacity', 12]);
      const smallDefault = await h.client.pin(vSmall.handle);
      assert.deepEqual([smallDefault.tag, smallDefault.available], ['Capacity', 12]);
      assert.deepEqual(await headers(h), [], 'refused pins write no kept headers');

      // 4. Declared `Pinnable(maxBytes: 4096n)` pins with no explicit maxBytes and survives offline restart.
      const okDirect = await h.client.pin(vPin.handle);
      assert.equal(okDirect.tag, 'Ready');
      const okView = await vPin.feed.pin();
      assert.equal(okView.tag, 'Ready');
      assert.equal((await h.client.kept.list(h.client.currentCaller)).length, 1);
      await h.client.close();

      // 5. Cold restart with mismatched release refuses to reopen and leaves the record intact.
      const wrong = await openHost({storage: h.storage, online: false, release: otherRelease, prepare: s => { s.welcome = false; }});
      const wrongSub = subFor(wrong.client, qPin, stubs[1].retention);
      await disk();
      assert.deepEqual(wrongSub.handle.value(), {tag: 'Pending'}, 'mismatched release reopens nothing');
      assert.equal((await wrong.client.kept.list(h.storage.raw.caller)).length, 1, 'mismatched release leaves kept record');
      await wrong.client.close();

      // 6. Cold restart with matching release and no network opens the saved view; Volatile stays empty.
      const cold = await openHost({storage: h.storage, online: false, release: fetched, prepare: s => { s.welcome = false; }});
      const coldPin = subFor(cold.client, qPin, stubs[1].retention);
      const coldVol = subFor(cold.client, qVol, stubs[4].retention);
      await disk();
      assert.deepEqual(coldPin.handle.value(), {tag: 'Ready', value: bytes(91)});
      assert.deepEqual(coldPin.handle.get(0, bytes(1)), {tag: 'Ready', value: row(0, 1, 71)});
      assert.deepEqual([coldPin.feed.current().tag, coldPin.feed.current().basis.freshness], ['Ready', 'saved']);
      assert.deepEqual(coldVol.handle.value(), {tag: 'Pending'}, 'Volatile reopens nothing');
      await cold.client.close();
    } finally { await cleanup(); }
  };

  // Real Chromium browser App using `BrowserStorage`, Service Worker, `fetchRelease` (`modules.json`)
  // and `Client.open` with `offline: {release}`: opens a saved view with no network after a restart,
  // and refuses undeclared views, views over their declared size limit, and mismatched releases.
  tests.kept_browser_app_offline_reopen = async () => {
    const pwCandidates = [
      process.env.PLAYWRIGHT_CORE,
      join(homedir(), '.cache', 'hirsel', 'n1', 'node_modules', 'playwright-core', 'index.mjs'),
      join(homedir(), '.cache', 'hirsel', 'n1', 'node_modules', 'playwright-core', 'index.js'),
    ].filter(Boolean);
    let pwPath = null;
    for (const p of pwCandidates) {
      try { await access(p); pwPath = p; break; } catch {}
    }
    if (!pwPath) {
      console.error('client kept_browser_app_offline_reopen: SKIP (playwright-core not installed)');
      return;
    }
    const {chromium} = await import(pathToFileURL(pwPath).href);
    const frameCodec = wire.codec;
    const revision = new Uint8Array(32).fill(9);
    const browserCaller = {issuer: 1, subject: new Uint8Array(16).fill(11)};

    // Minimal RFC 6455 binary WebSocket frame encoder/decoder for `hirsel.17`.
    const wsSend = (sock, payload) => {
      const len = payload.length;
      const head = len < 126 ? Buffer.from([0x82, len])
        : len < 65536 ? Buffer.from([0x82, 126, len >> 8, len & 0xff])
        : Buffer.from([0x82, 127, 0, 0, 0, 0, (len >>> 24) & 0xff, (len >>> 16) & 0xff, (len >>> 8) & 0xff, len & 0xff]);
      sock.write(Buffer.concat([head, Buffer.from(payload)]));
    };
    const attachWs = (sock, onMessage) => {
      let buf = Buffer.alloc(0);
      sock.on('data', chunk => {
        buf = Buffer.concat([buf, chunk]);
        while (buf.length >= 2) {
          const opcode = buf[0] & 0x0f, masked = (buf[1] & 0x80) !== 0;
          let len = buf[1] & 0x7f, off = 2;
          if (len === 126) { if (buf.length < 4) return; len = buf.readUInt16BE(2); off = 4; }
          else if (len === 127) { if (buf.length < 10) return; len = Number(buf.readBigUInt64BE(2)); off = 10; }
          const need = off + (masked ? 4 : 0) + len;
          if (buf.length < need) return;
          const payload = Buffer.allocUnsafe(len);
          if (masked) {
            const mask = buf.subarray(off, off + 4);
            for (let i = 0; i < len; i++) payload[i] = buf[off + 4 + i] ^ mask[i & 3];
          } else buf.copy(payload, 0, off, off + len);
          buf = buf.subarray(need);
          if (opcode === 8) { sock.end(); return; }
          if (opcode === 9) { sock.write(Buffer.concat([Buffer.from([0x8a, payload.length]), payload])); continue; }
          if (opcode === 2) onMessage(new Uint8Array(payload));
        }
      });
    };

    const swScript = `
self.addEventListener('activate', e => e.waitUntil(self.clients.claim()));
self.addEventListener('fetch', e => e.respondWith((async () => {
  const cache = await caches.open('kept-app-v1');
  const saved = await cache.match(e.request);
  if (saved) return saved;
  const resp = await fetch(e.request);
  await cache.put(e.request, resp.clone());
  return resp;
})()));
`;
    const sdkModules = ['entries.js'];
    const entriesModule = `
export const wants = [
  {identity: new Uint8Array([21]), args_fp: 1n, result_fp: 2n, recovery: {tag: 'None'}},
  {identity: new Uint8Array([22]), args_fp: 1n, result_fp: 2n, recovery: {tag: 'None'}},
  {identity: new Uint8Array([23]), args_fp: 1n, result_fp: 2n, recovery: {tag: 'None'}},
];
export const kinds = ['query', 'query', 'query'];
export const stubs = [
  {key: 'app/pinnable', args: {decode: x => x}, retention: {tag: 'Pinnable', maxBytes: 4096n}},
  {key: 'app/small', args: {decode: x => x}, retention: {tag: 'Pinnable', maxBytes: 12n}},
  {key: 'app/cached', args: {decode: x => x}, retention: {tag: 'Cached'}},
];
`;
    const server = createServer(async (req, res) => {
      try {
        if (req.url === '/') { res.setHeader('Content-Type', 'text/html'); return res.end('<!doctype html><title>KeptApp</title>'); }
        if (req.url === '/sw.js') { res.setHeader('Content-Type', 'text/javascript'); return res.end(swScript); }
        if (req.url === '/sdk/modules.json') { res.setHeader('Content-Type', 'application/json'); return res.end(JSON.stringify(sdkModules)); }
        if (req.url === '/sdk/entries.js') { res.setHeader('Content-Type', 'text/javascript'); return res.end(entriesModule); }
        if (req.url?.startsWith('/client/') && /^\/client\/(protocol\/)?[\w.-]+\.js$/.test(req.url)) {
          const data = await readFile(join(runtime.dir, req.url.slice('/client/'.length)));
          res.setHeader('Content-Type', 'text/javascript');
          return res.end(data);
        }
        res.writeHead(404).end();
      } catch { res.writeHead(500).end(); }
    });
    const sockets = new Set();
    server.on('upgrade', (req, sock) => {
      sockets.add(sock);
      sock.on('close', () => sockets.delete(sock));
      const key = req.headers['sec-websocket-key'];
      const accept = createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
      sock.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\nSec-WebSocket-Protocol: hirsel.17\r\n\r\n`);
      let epoch = 1n;
      attachWs(sock, raw => {
        const f = frameCodec.decode(raw);
        if (f.tag === 'Hello') {
          wsSend(sock, frameCodec.encode({tag: 'Welcome', values: [
            browserCaller, epoch++, {calls: 8n, byte_count: 262144n, share_calls: 0, share_bytes: 0n},
            262144, 262144n, revision, 'kept-app', 1024n, 14000000n, 5184000000n,
            {hi: 0n, lo: 0n}, 0, {item_bytes: 262132, positions: 64, retained_bytes: 262144n},
          ]}));
          for (const _ of f.values[0]) wsSend(sock, frameCodec.encode({tag: 'Placed', value: {tag: 'Ready', value: 0}}));
        } else if (f.tag === 'Subscribe') {
          const [handle, slot] = f.values;
          const val = slot === 0 ? bytes(101) : slot === 1 ? bytes(102) : bytes(103);
          const rowVal = slot === 0 ? bytes(7, 7) : bytes(8, 8, 8, 8, 8, 8, 8, 8, 8, 8);
          wsSend(sock, frameCodec.encode(batch(1n, [complete(handle, [row(0, 1, rowVal[0])], val)])));
        }
      });
    });

    let browser;
    try {
      server.listen(0, '127.0.0.1');
      await once(server, 'listening');
      const origin = `http://127.0.0.1:${server.address().port}`;
      const wsUrl = `ws://127.0.0.1:${server.address().port}/app`;
      browser = await chromium.launch();
      const context = await browser.newContext();
      const page = await context.newPage();
      await page.goto(origin);
      await page.evaluate(async () => {
        await navigator.serviceWorker.register('/sw.js');
        await navigator.serviceWorker.ready;
        if (!navigator.serviceWorker.controller) await new Promise(r => { navigator.serviceWorker.oncontrollerchange = r; });
      });
      await page.reload();

      const bootApp = async ({wsUrl, offline, mismatch}) => {
        const {Client, DEFAULT_CODE_BYTES_MAX, fetchRelease, releaseArtifact} = await import('/client/live.js');
        const {BrowserStorage} = await import('/client/durable-browser.js');
        const {local} = await import('/client/local.js');
        const {wants, kinds, stubs} = await import('/sdk/entries.js');
        const release = mismatch
          ? [await releaseArtifact('entries.js', new TextEncoder().encode('// mismatched release'))]
          : await fetchRelease(new URL('/sdk/', location.href));
        const storage = new BrowserStorage('kept-app-install', {codeBytesMax: DEFAULT_CODE_BYTES_MAX});
        const client = await Client.open({
          url: wsUrl, storage, crashDurable: true, wants, kinds, stubs,
          credential: async () => new Uint8Array([1, 2, 3, 4]),
          offline: {release},
        });
        try {
          const openView = idx => {
            const handle = client.subscribe(wants[idx], new Uint8Array([1]),
              {value: x => x, slot: () => 'items', row: r => r.value, key: (_s, k) => k},
              {query: {want: wants[idx], slots: [{name: 'items', kind: 'table', disclosed: true}], retention: stubs[idx].retention},
                args: undefined, codec: {key: (_s, k) => k, row: (_s, _k, r) => r}});
            return {handle, feed: local(handle)};
          };
          const pinV = openView(0);
          const smallV = openView(1);
          const cachedV = openView(2);
          const seen = [];
          await new Promise((resolve, reject) => {
            const timer = setTimeout(() => reject(new Error('App view did not settle')), 10000);
            const done = () => { clearTimeout(timer); setTimeout(resolve, offline ? 300 : 50); };
            pinV.feed.watch(s => s.rows('items').map(rows => [...rows[0].value]), undefined, row => {
              if (row.tag === 'Ready') {
                seen.push({freshness: row.observation.basis.freshness, value: row.observation.value});
                if (!offline && row.observation.basis.freshness === 'live') done();
              }
            });
            if (offline) {
              const check = () => { if (client.state === 'Backoff') done(); };
              client.observeState(check);
              check();
            }
          });
          if (!offline) {
            await new Promise(resolve => {
              const ok = () => smallV.handle.value().tag === 'Ready' && cachedV.handle.value().tag === 'Ready';
              if (ok()) return resolve();
              const stop = client.observe(() => { if (ok()) { stop(); resolve(); } });
            });
            await client.kept.setOffline(client.currentCaller, 'allow');
            const pinOk = await client.pin(pinV.handle);
            const pinViewOk = await pinV.feed.pin();
            const pinSmall = await client.pin(smallV.handle, 1 << 20);
            const pinSmallView = await smallV.feed.pin();
            const pinCached = await client.pin(cachedV.handle, 1 << 20);
            const pinCachedView = await cachedV.feed.pin();
            const kept = (await client.kept.list(client.currentCaller)).length;
            return {
              seen, kept,
              pinOk: pinOk.tag, pinViewOk: pinViewOk.tag,
              pinSmall: {tag: pinSmall.tag, available: pinSmall.available},
              pinSmallView: {tag: pinSmallView.tag, available: Number(pinSmallView.available)},
              pinCached, pinCachedView,
            };
          }
          const kept = (await client.kept.list(client.currentCaller)).length;
          return {seen, kept, state: client.state};
        } finally {
          await client.close();
        }
      };

      const online = await page.evaluate(bootApp, {wsUrl, offline: false, mismatch: false});
      assert.deepEqual(online.seen.at(-1), {freshness: 'live', value: [7]});
      assert.equal(online.pinOk, 'Ready');
      assert.equal(online.pinViewOk, 'Ready');
      assert.deepEqual(online.pinSmall, {tag: 'Capacity', available: 12});
      assert.deepEqual(online.pinSmallView, {tag: 'Capacity', available: 12});
      assert.deepEqual(online.pinCached, {tag: 'Refused', reason: 'NotPinnable'});
      assert.deepEqual(online.pinCachedView, {tag: 'Refused'});
      assert.equal(online.kept, 1);

      // Tear down page and server completely, then restart with ZERO network.
      await page.close();
      for (const s of sockets) s.destroy();
      await new Promise(resolve => server.close(resolve));

      await context.setOffline(true);
      const offlinePage = await context.newPage();
      const resp = await offlinePage.goto(origin);
      assert.ok(resp.fromServiceWorker(), 'restarted page must load from Service Worker offline');

      const mismatched = await offlinePage.evaluate(bootApp, {wsUrl, offline: true, mismatch: true});
      assert.deepEqual(mismatched.seen, [], 'mismatched release must not reopen saved view');
      assert.equal(mismatched.kept, 1, 'mismatched release must keep record intact');

      const saved = await offlinePage.evaluate(bootApp, {wsUrl, offline: true, mismatch: false});
      assert.ok(saved.seen.length > 0, 'matching release offline restart must open saved view');
      assert.deepEqual(saved.seen.at(-1), {freshness: 'saved', value: [7]});
      assert.equal(saved.kept, 1);
    } finally {
      await browser?.close();
      for (const s of sockets) s.destroy();
      if (server.listening) await new Promise(resolve => server.close(resolve));
      await cleanup();
    }
  };
  return tests;
}
