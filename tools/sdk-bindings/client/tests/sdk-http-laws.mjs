import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {after, test} from 'node:test';
import {pathToFileURL} from 'node:url';
import {loadRuntime} from '../../../../core/programs/runner/tests/client.mjs';
import {makeCodec, prepareArguments} from '../protocol/codec.js';

const web = await readFile(new URL('../../web.hirsel', import.meta.url), 'utf8');
function embedded(name) {
  const chunks = [...web.matchAll(new RegExp('^fn ' + name + '_\\d+\\(\\) -> Bytes \\{\\n +b(".*")$', 'gm'))];
  assert.ok(chunks.length, name);
  return chunks.map(([, literal]) => JSON.parse(literal)).join('');
}

const sdk = await loadRuntime();
after(sdk.dispose);
const http = join(sdk.dir, 'http.js');
await writeFile(http, embedded('http_js'));
const {makeHttpBinding} = await import(pathToFileURL(http));

function route(fields, options = {}) {
  const body = fields.map(([name, , type]) => ({name, type}));
  return makeHttpBinding({
    op: 'items', path: '/items/{id}', method: 'POST', mode: 'keyed',
    fields: fields.map(([name, source]) => [name, source]),
    args: [[19, 0], [{kind: 0, body}]], okStatus: 200, errorStatus: 422,
    ...options,
  });
}

test('HTTP path, repeated query and form fields preserve both signs of zero', () => {
  for (const scalar of [[11], [12]]) {
    const binding = route([['id', 'path', scalar], ['q', 'query', [14, scalar]], ['n', 'form', [14, scalar]]]);
    const request = binding.request({id: -0, q: [-0, 0], n: [0, -0]});
    assert.equal(request.path, '/items/-0?q=-0&q=0');
    assert.equal(request.body, 'n=0&n=-0');
  }
});

test('a path field must be present even when its schema is optional', () => {
  const binding = route([['id', 'path', [16, [13]]]]);
  for (const args of [{}, {id: {tag: 'None'}}]) {
    assert.throws(() => binding.request(args), {name: 'TypeError', message: 'missing path field id'});
  }
  assert.equal(binding.request({id: {tag: 'Some', value: 'null'}}).path, '/items/null');
});

test('transactional replies decode the selected Result arm through any number of via definitions', async () => {
  const arms = [17, [6], [16, [10]]];
  for (const count of [0, 1, 2, 8]) {
    const definitions = Array.from({length: count}, (_, i) =>
      ({kind: 2, body: i + 1 === count ? arms : [19, i + 1]}));
    const result = [count ? [19, 0] : arms, definitions];
    const stream = route([], {mode: 'stream', result});
    const client = {callHttp: async () => ({tag: 'Returned', value: {
      status: 200, body: '"9007199254740993"', committed: true, applicationError: false,
    }})};
    assert.deepEqual((await stream.call(client, {}, {}, {})).value, {tag: 'Ok', value: 9007199254740993n});
    const keyed = route([], {path: '/items', result});
    const reply = await keyed.call(undefined, {
      url: 'https://place.test', headers: {'X-Client': 'test'}, redirect: 'manual',
      fetch: async (url, init) => {
        assert.equal(init.redirect, 'manual');
        assert.equal(init.headers.get('X-Client'), 'test');
        return new Response('"-7"', {status: 422, headers: {'Hirsel-Result': 'error'}});
      },
    }, {}, {});
    assert.deepEqual(reply.value, {tag: 'Error', value: {tag: 'Some', value: -7n}});
  }
});

test('cyclic and non-via results fail before decoding the payload', async () => {
  const client = {callHttp: async () => ({tag: 'Returned', value: {status: 200, body: '1', committed: true}})};
  for (const defs of [[], [{kind: 0, body: []}], [{kind: 2, body: [19, 0]}]]) {
    const binding = route([], {mode: 'stream', result: [[19, 0], defs]});
    await assert.rejects(binding.call(client, {}, {}, {}), /invalid HTTP result alias/);
  }
});

test('both codec compilers diagnose missing operands and preserve descending keys', async () => {
  assert.equal(embedded('ts_file_1'), await readFile(new URL('../protocol/codec.js', import.meta.url), 'utf8'));
  const error = {name: 'TypeError', message: 'missing operand for codec opcode 21'};
  for (const root of [[21], [16, [21]], [21, undefined]]) {
    assert.throws(() => makeCodec(root), error);
    assert.throws(() => prepareArguments([{root, definitions: []}]), error);
  }
  const key = makeCodec([21, [3]], [], true);
  assert.deepEqual(key.encode({value: 7}), Uint8Array.of(248));
  assert.deepEqual(key.decode(Uint8Array.of(248)), {value: 7});
});
