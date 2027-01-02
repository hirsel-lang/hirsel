import {readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {transform} from 'esbuild';
import ts from 'typescript';

const root = path.dirname(fileURLToPath(import.meta.url));
const bindingsDir = path.dirname(root);
const distDir = path.join(root, 'dist');
const protocolDir = path.join(root, 'protocol');

const CHUNK = 32768;

function escapeBytes(buf) {
  let out = '';
  for (let i = 0; i < buf.length; i++) {
    const b = buf[i];
    if (b === 0x5c) out += '\\\\';
    else if (b === 0x22) out += '\\"';
    else if (b === 0x0a) out += '\\n';
    else if (b === 0x0d) out += '\\r';
    else if (b === 0x09) out += '\\t';
    else if (b >= 0x20 && b <= 0x7e) out += String.fromCharCode(b);
    else out += '\\x' + b.toString(16).padStart(2, '0');
  }
  return out;
}

function emitBytesFn(name, buf, isPublic = true) {
  const chunks = [];
  for (let i = 0; i < buf.length; i += CHUNK) {
    chunks.push(buf.subarray(i, Math.min(buf.length, i + CHUNK)));
  }
  if (chunks.length === 0) chunks.push(Buffer.alloc(0));
  const lines = [];
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`fn ${name}_${i}() -> Bytes {`);
    lines.push(`    b"${escapeBytes(chunks[i])}"`);
    lines.push('}');
    lines.push('');
  }
  lines.push(`${isPublic ? 'pub ' : ''}fn ${name}() -> Bytes {`);
  lines.push(`    let mut out: Bytes = list.with_capacity(${buf.length}u64)`);
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`    list.append(mut out, ${name}_${i}())`);
  }
  lines.push('    take out');
  lines.push('}');
  lines.push('');
  return lines.join('\n');
}

function emitBase64BytesFn(name, buf, isPublic = true) {
  const b64 = Buffer.from(buf.toString('base64'), 'ascii');
  const chunks = [];
  for (let i = 0; i < b64.length; i += CHUNK) {
    chunks.push(b64.subarray(i, Math.min(b64.length, i + CHUNK)));
  }
  if (chunks.length === 0) chunks.push(Buffer.alloc(0));
  const lines = [];
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`fn ${name}_${i}() -> Bytes {`);
    lines.push(`    b"${chunks[i].toString('ascii')}"`);
    lines.push('}');
    lines.push('');
  }
  lines.push(`${isPublic ? 'pub ' : ''}fn ${name}() -> Bytes {`);
  lines.push(`    let mut encoded: Bytes = list.with_capacity(${b64.length}u64)`);
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`    list.append(mut encoded, ${name}_${i}())`);
  }
  lines.push(`    let mut out: Bytes = list.with_capacity(${buf.length}u64)`);
  lines.push('    assert(std.base64.decode(mut out, encoded))');
  lines.push('    take out');
  lines.push('}');
  lines.push('');
  return lines.join('\n');
}

function emitStringFn(name, text) {
  const buf = Buffer.from(text, 'utf8');
  const chunks = [];
  for (let i = 0; i < buf.length; i += CHUNK) {
    chunks.push(buf.subarray(i, Math.min(buf.length, i + CHUNK)));
  }
  if (chunks.length === 0) chunks.push(Buffer.alloc(0));
  const lines = [];
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`fn ${name}_${i}() -> Bytes {`);
    lines.push(`    b"${escapeBytes(chunks[i])}"`);
    lines.push('}');
    lines.push('');
  }
  lines.push(`pub fn ${name}() -> String {`);
  lines.push(`    let mut out: Bytes = list.with_capacity(${buf.length}u64)`);
  for (let i = 0; i < chunks.length; i++) {
    lines.push(`    list.append(mut out, ${name}_${i}())`);
  }
  lines.push('    result.unwrap(string.from_utf8(take out))');
  lines.push('}');
  lines.push('');
  return lines.join('\n');
}

function extractEmbeddedString(hirselSource, name) {
  const re = new RegExp(`^fn ${name}_\\d+\\(\\) -> Bytes \\{\\n    b"(.*)"\\n\\}`, 'gm');
  const matches = [...hirselSource.matchAll(re)];
  if (!matches.length) throw new Error(`could not extract ${name} from web.hirsel`);
  const bytes = [];
  for (const [, raw] of matches) {
    for (let i = 0; i < raw.length; i++) {
      if (raw[i] === '\\') {
        const next = raw[++i];
        if (next === 'n') bytes.push(0x0a);
        else if (next === 'r') bytes.push(0x0d);
        else if (next === 't') bytes.push(0x09);
        else if (next === '\\') bytes.push(0x5c);
        else if (next === '"') bytes.push(0x22);
        else if (next === 'x') {
          bytes.push(parseInt(raw.slice(i + 1, i + 3), 16));
          i += 2;
        } else {
          throw new Error(`unsupported escape \\${next} in ${name}`);
        }
      } else {
        bytes.push(raw.charCodeAt(i));
      }
    }
  }
  return Buffer.from(bytes).toString('utf8');
}

const existingWeb = readFileSync(path.join(bindingsDir, 'web.hirsel'), 'utf8');
const namespaceSrc = extractEmbeddedString(existingWeb, 'namespace');
const queriesSrc = extractEmbeddedString(existingWeb, 'queries');
const httpJsSrc = extractEmbeddedString(existingWeb, 'http_js');
const placeJsSrc = extractEmbeddedString(existingWeb, 'place_js');
const placeTypesSrc = extractEmbeddedString(existingWeb, 'place_types');

// Compute exact runtime value exports of each public browser entrypoint from `.d.ts` + `client.d.ts`.
const browserPublicModules = [
  {publicPath: 'app.js', dts: path.join(distDir, 'app.d.ts'), relClient: './client.js'},
  {publicPath: 'credit.js', dts: path.join(distDir, 'credit.d.ts'), relClient: './client.js'},
  {publicPath: 'delivery.js', dts: path.join(distDir, 'delivery.d.ts'), relClient: './client.js'},
  {publicPath: 'durable-browser.js', dts: path.join(distDir, 'durable-browser.d.ts'), relClient: './client.js'},
  {publicPath: 'http-subscribe.js', dts: path.join(root, 'http-subscribe.d.ts'), relClient: './client.js'},
  {publicPath: 'kept.js', dts: path.join(distDir, 'kept.d.ts'), relClient: './client.js'},
  {publicPath: 'kernel.js', dts: path.join(distDir, 'kernel.d.ts'), relClient: './client.js'},
  {publicPath: 'live.js', dts: path.join(distDir, 'live.d.ts'), relClient: './client.js'},
  {publicPath: 'local.js', dts: path.join(distDir, 'local.d.ts'), relClient: './client.js'},
  {publicPath: 'local-feed.js', dts: path.join(distDir, 'local-feed.d.ts'), relClient: './client.js'},
  {publicPath: 'memory.js', dts: path.join(distDir, 'memory.d.ts'), relClient: './client.js'},
  {publicPath: 'persistence.js', dts: path.join(distDir, 'persistence.d.ts'), relClient: './client.js'},
  {publicPath: 'signals.js', dts: path.join(distDir, 'signals.d.ts'), relClient: './client.js'},
  {publicPath: 'testing.js', dts: path.join(distDir, 'testing.d.ts'), relClient: './client.js'},
  {publicPath: 'protocol/codec.js', dts: path.join(protocolDir, 'codec.d.ts'), relClient: '../client.js'},
  {publicPath: 'protocol/frame.js', dts: path.join(protocolDir, 'frame.d.ts'), relClient: '../client.js'},
  {publicPath: 'protocol/step.js', dts: path.join(protocolDir, 'step.d.ts'), relClient: '../client.js'},
];

const parsed = ts.parseJsonConfigFileContent({
  extends: './tsconfig.json',
  compilerOptions: {noEmit: true, declaration: false, checkJs: false, allowJs: false, types: []},
  include: [],
  files: [],
}, ts.sys, root);
const host = ts.createCompilerHost(parsed.options);
const origExists = host.fileExists.bind(host);
const origRead = host.readFile.bind(host);
const fallback = file => {
  const rel = path.relative(distDir, file);
  if (file.endsWith('.d.ts') && !rel.startsWith('..') && !origExists(file)) {
    const src = path.join(root, rel);
    if (origExists(src)) return src;
  }
  return file;
};
host.fileExists = file => origExists(fallback(file));
host.readFile = file => origRead(fallback(file));

const dtsProgram = ts.createProgram(
  [path.join(distDir, 'client.d.ts'), ...browserPublicModules.map(m => m.dts)],
  parsed.options,
  host,
);
const checker = dtsProgram.getTypeChecker();
function valueExportsOf(filePath) {
  const sf = dtsProgram.getSourceFile(filePath);
  if (!sf) throw new Error(`missing source file ${filePath}`);
  const sym = checker.getSymbolAtLocation(sf);
  if (!sym) return [];
  const names = [];
  for (const exp of checker.getExportsOfModule(sym)) {
    const decls = exp.getDeclarations() ?? [];
    if (decls.length > 0 && decls.every(d =>
      ts.isTypeAliasDeclaration(d) || ts.isInterfaceDeclaration(d) ||
      (ts.isExportSpecifier(d) && (d.isTypeOnly || d.parent?.parent?.isTypeOnly))
    )) continue;
    const resolved = (exp.flags & ts.SymbolFlags.Alias) ? checker.getAliasedSymbol(exp) : exp;
    if ((resolved.flags & ts.SymbolFlags.Value) === 0) continue;
    names.push(exp.name);
  }
  return [...new Set(names)].sort();
}

const bundleExports = new Set(valueExportsOf(path.join(distDir, 'client.d.ts')));
const browserFacades = browserPublicModules.map(m => {
  const names = valueExportsOf(m.dts);
  for (const name of names) {
    if (!bundleExports.has(name)) {
      throw new Error(`public export ${name} from ${m.publicPath} missing from client.js bundle`);
    }
  }
  const code = `export {${names.join(', ')}} from '${m.relClient}';\n`;
  return {publicPath: m.publicPath, names, code};
});
const codecExports = browserFacades.find(f => f.publicPath === 'protocol/codec.js').names;
const browserCodecHeader =
  `import {makeCodec} from '../client/client.js';\n` +
  `export {${codecExports.join(', ')}} from '../client/client.js';\n`;

const runtimePackageJson = JSON.stringify({
  name: '@hirsel/client',
  type: 'module',
  main: './live.js',
  types: './live.d.ts',
}, null, 2) + '\n';

const clientEntries = [
  [0, 'package.json', Buffer.from(runtimePackageJson, 'utf8'), true],
  [1, 'app.js', readFileSync(path.join(distDir, 'app.js')), false],
  [2, 'app.d.ts', readFileSync(path.join(distDir, 'app.d.ts')), false],
  [3, 'bindings.js', readFileSync(path.join(distDir, 'bindings.js')), false],
  [4, 'bindings.d.ts', readFileSync(path.join(distDir, 'bindings.d.ts')), false],
  [5, 'browser.js', readFileSync(path.join(distDir, 'browser.js')), false],
  [6, 'browser.d.ts', readFileSync(path.join(distDir, 'browser.d.ts')), false],
  [7, 'client-api.js', readFileSync(path.join(distDir, 'client-api.js')), false],
  [8, 'client-api.d.ts', readFileSync(path.join(distDir, 'client-api.d.ts')), false],
  [9, 'cover.js', readFileSync(path.join(distDir, 'cover.js')), false],
  [10, 'cover.d.ts', readFileSync(path.join(distDir, 'cover.d.ts')), false],
  [11, 'credit.js', readFileSync(path.join(distDir, 'credit.js')), false],
  [12, 'credit.d.ts', readFileSync(path.join(distDir, 'credit.d.ts')), false],
  [13, 'deadlines.js', readFileSync(path.join(distDir, 'deadlines.js')), false],
  [14, 'deadlines.d.ts', readFileSync(path.join(distDir, 'deadlines.d.ts')), false],
  [15, 'delivery.js', readFileSync(path.join(distDir, 'delivery.js')), false],
  [16, 'delivery.d.ts', readFileSync(path.join(distDir, 'delivery.d.ts')), false],
  [17, 'describe.js', readFileSync(path.join(distDir, 'describe.js')), false],
  [18, 'describe.d.ts', readFileSync(path.join(distDir, 'describe.d.ts')), false],
  [19, 'durable-browser.js', readFileSync(path.join(distDir, 'durable-browser.js')), false],
  [20, 'durable-browser.d.ts', readFileSync(path.join(distDir, 'durable-browser.d.ts')), false],
  [21, 'dynamic.js', readFileSync(path.join(distDir, 'dynamic.js')), false],
  [22, 'dynamic.d.ts', readFileSync(path.join(distDir, 'dynamic.d.ts')), false],
  [23, 'event.js', readFileSync(path.join(distDir, 'event.js')), false],
  [24, 'event.d.ts', readFileSync(path.join(distDir, 'event.d.ts')), false],
  [25, 'fifo.js', readFileSync(path.join(distDir, 'fifo.js')), false],
  [26, 'fifo.d.ts', readFileSync(path.join(distDir, 'fifo.d.ts')), false],
  [27, 'image.js', readFileSync(path.join(distDir, 'image.js')), false],
  [28, 'image.d.ts', readFileSync(path.join(distDir, 'image.d.ts')), false],
  [29, 'inbox.js', readFileSync(path.join(distDir, 'inbox.js')), false],
  [30, 'inbox.d.ts', readFileSync(path.join(distDir, 'inbox.d.ts')), false],
  [31, 'kept.js', readFileSync(path.join(distDir, 'kept.js')), false],
  [32, 'kept.d.ts', readFileSync(path.join(distDir, 'kept.d.ts')), false],
  [33, 'kernel.js', readFileSync(path.join(distDir, 'kernel.js')), false],
  [34, 'kernel.d.ts', readFileSync(path.join(distDir, 'kernel.d.ts')), false],
  [35, 'lanes.js', readFileSync(path.join(distDir, 'lanes.js')), false],
  [36, 'lanes.d.ts', readFileSync(path.join(distDir, 'lanes.d.ts')), false],
  [37, 'live.js', readFileSync(path.join(distDir, 'live.js')), false],
  [38, 'live.d.ts', readFileSync(path.join(distDir, 'live.d.ts')), false],
  [39, 'local.js', readFileSync(path.join(distDir, 'local.js')), false],
  [40, 'local.d.ts', readFileSync(path.join(distDir, 'local.d.ts')), false],
  [41, 'local-domain.js', readFileSync(path.join(distDir, 'local-domain.js')), false],
  [42, 'local-domain.d.ts', readFileSync(path.join(distDir, 'local-domain.d.ts')), false],
  [43, 'local-feed.js', readFileSync(path.join(distDir, 'local-feed.js')), false],
  [44, 'local-feed.d.ts', readFileSync(path.join(distDir, 'local-feed.d.ts')), false],
  [45, 'memory.js', readFileSync(path.join(distDir, 'memory.js')), false],
  [46, 'memory.d.ts', readFileSync(path.join(distDir, 'memory.d.ts')), false],
  [47, 'node.js', readFileSync(path.join(distDir, 'node.js')), true],
  [48, 'node.d.ts', readFileSync(path.join(distDir, 'node.d.ts')), true],
  [49, 'node-kept.js', readFileSync(path.join(distDir, 'node-kept.js')), true],
  [50, 'node-kept.d.ts', readFileSync(path.join(distDir, 'node-kept.d.ts')), true],
  [51, 'ordered.js', readFileSync(path.join(distDir, 'ordered.js')), false],
  [52, 'ordered.d.ts', readFileSync(path.join(distDir, 'ordered.d.ts')), false],
  [55, 'outcome.js', readFileSync(path.join(distDir, 'outcome.js')), false],
  [56, 'outcome.d.ts', readFileSync(path.join(distDir, 'outcome.d.ts')), false],
  [57, 'persistence.js', readFileSync(path.join(distDir, 'persistence.js')), false],
  [58, 'persistence.d.ts', readFileSync(path.join(distDir, 'persistence.d.ts')), false],
  [59, 'publication.js', readFileSync(path.join(distDir, 'publication.js')), false],
  [60, 'publication.d.ts', readFileSync(path.join(distDir, 'publication.d.ts')), false],
  [61, 'publication-driver.js', readFileSync(path.join(distDir, 'publication-driver.js')), false],
  [62, 'publication-driver.d.ts', readFileSync(path.join(distDir, 'publication-driver.d.ts')), false],
  [63, 'queues.js', readFileSync(path.join(distDir, 'queues.js')), false],
  [64, 'queues.d.ts', readFileSync(path.join(distDir, 'queues.d.ts')), false],
  [65, 'recovery-driver.js', readFileSync(path.join(distDir, 'recovery-driver.js')), false],
  [66, 'recovery-driver.d.ts', readFileSync(path.join(distDir, 'recovery-driver.d.ts')), false],
  [67, 'room.js', readFileSync(path.join(distDir, 'room.js')), false],
  [68, 'room.d.ts', readFileSync(path.join(distDir, 'room.d.ts')), false],
  [69, 'round-trip.js', readFileSync(path.join(distDir, 'round-trip.js')), false],
  [70, 'round-trip.d.ts', readFileSync(path.join(distDir, 'round-trip.d.ts')), false],
  [71, 'session.js', readFileSync(path.join(distDir, 'session.js')), false],
  [72, 'session.d.ts', readFileSync(path.join(distDir, 'session.d.ts')), false],
  [73, 'signals.js', readFileSync(path.join(distDir, 'signals.js')), false],
  [74, 'signals.d.ts', readFileSync(path.join(distDir, 'signals.d.ts')), false],
  [75, 'snapshots.js', readFileSync(path.join(distDir, 'snapshots.js')), false],
  [76, 'snapshots.d.ts', readFileSync(path.join(distDir, 'snapshots.d.ts')), false],
  [77, 'state.js', readFileSync(path.join(distDir, 'state.js')), false],
  [78, 'state.d.ts', readFileSync(path.join(distDir, 'state.d.ts')), false],
  [79, 'subscriptions.js', readFileSync(path.join(distDir, 'subscriptions.js')), false],
  [80, 'subscriptions.d.ts', readFileSync(path.join(distDir, 'subscriptions.d.ts')), false],
  [81, 'tap.js', readFileSync(path.join(distDir, 'tap.js')), false],
  [82, 'tap.d.ts', readFileSync(path.join(distDir, 'tap.d.ts')), false],
  [83, 'testing.js', readFileSync(path.join(distDir, 'testing.js')), false],
  [84, 'testing.d.ts', readFileSync(path.join(distDir, 'testing.d.ts')), false],
  [85, 'http-subscribe.js', readFileSync(path.join(root, 'http-subscribe.js')), false],
  [86, 'http-subscribe.d.ts', readFileSync(path.join(root, 'http-subscribe.d.ts')), false],
];

const codecTypes = readFileSync(path.join(protocolDir, 'codec.d.ts'));
const codecJs = readFileSync(path.join(protocolDir, 'codec.js'));
function sharedCodec(source) {
  const text = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true}).decode(source);
  const frames = text.indexOf('export const frameDefinitions');
  if (frames < 0) throw new Error('codec source has no Place frames');
  return text.slice(0, frames);
}
const computeJs = await transform(sharedCodec(codecJs), {
  target: 'es2022',
  minifyWhitespace: true,
  banner: '// @ts-nocheck',
});
const computeOut = emitBytesFn('compute_codec_js', Buffer.from(computeJs.code), false) + '\n' +
  emitBytesFn('compute_codec_types', Buffer.from(sharedCodec(codecTypes)), false);

// Build web.hirsel
let webOut = '';
webOut += emitBytesFn('ts_file_0', codecTypes);
webOut += emitBytesFn('ts_file_1', codecJs);
webOut += emitBytesFn('ts_file_2', readFileSync(path.join(protocolDir, 'frame.d.ts')));
webOut += emitBytesFn('ts_file_3', readFileSync(path.join(protocolDir, 'frame.js')));
webOut += emitBytesFn('package_info', readFileSync(path.join(protocolDir, 'package.json')));
webOut += emitBytesFn('step_schema', readFileSync(path.join(protocolDir, 'step-schema.json')));
webOut += emitBytesFn('ts_file_6', readFileSync(path.join(protocolDir, 'step.d.ts')));
webOut += emitBytesFn('ts_file_7', readFileSync(path.join(protocolDir, 'step.js')));

webOut += `pub fn ts_protocol_files(browser_only: bool) -> List[(String, Bytes)] {
    let mut out: List[(String, Bytes)] = list.new()
    list.push(mut out, ("codec.d.ts", ts_file_0()))
    list.push(mut out, ("codec.js", ts_file_1()))
    list.push(mut out, ("frame.d.ts", ts_file_2()))
    list.push(mut out, ("frame.js", ts_file_3()))
    if !browser_only {
        list.push(mut out, ("package.json", package_info()))
    }
    list.push(mut out, ("step-schema.json", step_schema()))
    list.push(mut out, ("step.d.ts", ts_file_6()))
    list.push(mut out, ("step.js", ts_file_7()))
    take out
}

`;

webOut += emitStringFn('namespace', namespaceSrc);
webOut += emitStringFn('queries', queriesSrc);
webOut += emitStringFn('http_js', httpJsSrc);
webOut += emitStringFn('place_js', placeJsSrc);
webOut += emitStringFn('place_types', placeTypesSrc);
webOut += emitStringFn('browser_codec_header', browserCodecHeader);

webOut += `pub fn browser_http_js() -> String {
    let mut out = string.new()
    string.push_replaced(
        mut out,
        http_js(),
        "import {resolvePlaceHttpUrl, setHttpContentType} from '../client/delivery.js';\\nimport {formContentType} from '../client/persistence.js';",
        "import {formContentType, resolvePlaceHttpUrl, setHttpContentType} from '../client/client.js';",
    )
    take out
}

pub fn browser_place_js() -> String {
    let mut out = string.new()
    string.push_replaced(
        mut out,
        place_js(),
        "import {BrowserStorage} from '../client/durable-browser.js';\\nimport {assertPlaceHttpDestination, placeHttpPrefix} from '../client/delivery.js';\\nimport {Client, ClientError, DEFAULT_CODE_BYTES_MAX, fetchRelease} from '../client/live.js';",
        "import {BrowserStorage, Client, ClientError, DEFAULT_CODE_BYTES_MAX, assertPlaceHttpDestination, fetchRelease, placeHttpPrefix} from '../client/client.js';",
    )
    take out
}

`;

webOut += emitBytesFn('browser_client_js', readFileSync(path.join(distDir, 'client.js')));
webOut += emitBase64BytesFn('browser_client_js_br', readFileSync(path.join(distDir, 'client.js.br')));
webOut += emitBase64BytesFn('browser_client_js_gz', readFileSync(path.join(distDir, 'client.js.gz')));
webOut += emitBytesFn('browser_client_js_map', readFileSync(path.join(distDir, 'client.js.map')));
webOut += emitBytesFn('browser_client_dts', readFileSync(path.join(distDir, 'client.d.ts')));
webOut += emitBytesFn('browser_tap_js', readFileSync(path.join(distDir, 'tap.browser.js')));
webOut += emitBase64BytesFn('browser_tap_js_br', readFileSync(path.join(distDir, 'tap.browser.js.br')));
webOut += emitBase64BytesFn('browser_tap_js_gz', readFileSync(path.join(distDir, 'tap.browser.js.gz')));

for (const [id, , buf] of clientEntries) {
  if (id <= 32) webOut += emitBytesFn(`client_file_${id}`, buf);
}

// Build web_kernel.hirsel (33..58)
let kernelOut = '';
for (const [id, , buf] of clientEntries) {
  if (id >= 33 && id <= 58) kernelOut += emitBytesFn(`client_file_${id}`, buf);
}

// Build web_publication.hirsel (59..86 + client_files)
let pubOut = '';
for (const [id, , buf] of clientEntries) {
  if (id >= 59) pubOut += emitBytesFn(`client_file_${id}`, buf);
}

pubOut += `pub fn client_files(browser_only: bool) -> List[(String, Bytes)] {
    let mut out: List[(String, Bytes)] = list.new()
    if browser_only {
        list.push(mut out, ("client.js", browser_client_js()))
        list.push(mut out, ("client.js.br", browser_client_js_br()))
        list.push(mut out, ("client.js.gz", browser_client_js_gz()))
        list.push(mut out, ("client.js.map", browser_client_js_map()))
        list.push(mut out, ("client.d.ts", browser_client_dts()))
        list.push(mut out, ("tap.js", browser_tap_js()))
        list.push(mut out, ("tap.js.br", browser_tap_js_br()))
        list.push(mut out, ("tap.js.gz", browser_tap_js_gz()))
`;
for (const facade of browserFacades) {
  pubOut += `        list.push(mut out, ("${facade.publicPath}", b"${escapeBytes(Buffer.from(facade.code, 'utf8'))}"))\n`;
}
for (const [id, name, , nodeOnly] of clientEntries) {
  if (!nodeOnly && name.endsWith('.d.ts')) {
    pubOut += `        list.push(mut out, ("${name}", client_file_${id}()))\n`;
  }
}
pubOut += `        return take out
    }
`;
for (const [id, name] of clientEntries) {
  pubOut += `    list.push(mut out, ("${name}", client_file_${id}()))\n`;
}
pubOut += `    take out
}
`;

writeFileSync(path.join(bindingsDir, 'web.hirsel'), webOut);
writeFileSync(path.join(bindingsDir, 'web_kernel.hirsel'), kernelOut);
writeFileSync(path.join(bindingsDir, 'web_publication.hirsel'), pubOut);
writeFileSync(path.resolve(root, '../../../compiler/hirsel-guest-eval/sdk_compute_codec.hirsel'), computeOut);
console.log(`sdk_compute_codec.hirsel: ${Buffer.byteLength(computeJs.code)} B codec.js`);

for (const file of ['web.hirsel', 'web_kernel.hirsel', 'web_publication.hirsel']) {
  const full = path.join(bindingsDir, file);
  const data = readFileSync(full);
  const lines = data.toString('utf8').split('\n').length - 1;
  console.log(`${file}: ${data.length} B, ${lines} lines`);
}
