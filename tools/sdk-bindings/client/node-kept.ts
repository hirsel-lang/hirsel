import {hash} from 'node:crypto';
import {mkdir, open, readdir, readFile, rename, stat, unlink} from 'node:fs/promises';
import {join} from 'node:path';
import {equal} from './image.js';
import {digestHex, type KeptDriver, type OfflinePolicy} from './kept.js';
import type {Caller} from './persistence.js';

const missing = (error: NodeJS.ErrnoException): null => { if (error.code === 'ENOENT') return null; throw error; };
const named = (text: string) => hash('sha256', text, 'hex');
// A header file that holds no key of its own is listed under its file name behind this mark, so a
// revocation can still delete it.
const unnamed = '\0';
const utf8Encoder = new TextEncoder();
const utf8Decoder = new TextDecoder();

// Kept headers, content and code of one Node installation. Each file is written to a temporary
// name, synced, renamed into place and its directory synced, so a crash leaves the old file or the
// new one. A header file holds its key before the header bytes, since its name is a digest.
export class NodeKept implements KeptDriver {
  private readonly headersPath: string;
  private readonly contentPath: string;
  private readonly codePath: string;
  private readonly policyPath: string;
  constructor(directory: string, private readonly imagesPath: string, readonly codeBytesMax: number) {
    this.headersPath = join(directory, 'kept');
    this.contentPath = join(directory, 'kept-content');
    this.codePath = join(directory, 'kept-code');
    this.policyPath = join(directory, 'kept-policy');
  }

  private headerPath(key: string): string {
    return join(this.headersPath, key.startsWith(unnamed) ? key.slice(1) : named(key));
  }
  async header(key: string): Promise<Uint8Array | null> {
    const file = await readFile(this.headerPath(key)).catch(missing);
    if (!file) return null;
    const framed = unframe(file);
    // A file whose key does not match its name is no header of `key`; it reads as corrupt.
    return framed && framed[0] === key ? framed[1] : new Uint8Array(0);
  }
  async headers(): Promise<Array<[string, Uint8Array]>> {
    const names = await list(this.headersPath);
    const entries = await Promise.all(names.map(async (name): Promise<[string, Uint8Array] | null> => {
      const file = await readFile(join(this.headersPath, name)).catch(missing);
      if (!file) return null;
      const framed = unframe(file);
      // An unframed file still counts, under its file name, so it is invalidated rather than skipped.
      return framed && named(framed[0]) === name ? framed : [unnamed + name, new Uint8Array(0)];
    }));
    const out: Array<[string, Uint8Array]> = [];
    for (const entry of entries) if (entry) out.push(entry);
    return out;
  }
  async swap(key: string, expect: Uint8Array | null, next: Uint8Array | null): Promise<boolean> {
    const current = await this.header(key);
    if (current === null ? expect !== null : expect === null || !equal(current, expect)) return false;
    const path = this.headerPath(key);
    if (next) await durable(this.headersPath, path, frame(key, next));
    else await remove(this.headersPath, path);
    return true;
  }

  putContent(digest: Uint8Array, bytes: Uint8Array): Promise<void> {
    return durable(this.contentPath, join(this.contentPath, digestHex(digest)), bytes);
  }
  content(digest: Uint8Array): Promise<Uint8Array | null> { return read(join(this.contentPath, digestHex(digest))); }
  hasContent(digest: Uint8Array): Promise<boolean> { return exists(join(this.contentPath, digestHex(digest))); }
  contents(): Promise<Map<string, number>> { return sizes(this.contentPath); }
  deleteContent(digest: string): Promise<void> { return remove(this.contentPath, join(this.contentPath, digest)); }

  putCode(digest: Uint8Array, bytes: Uint8Array): Promise<void> {
    return durable(this.codePath, join(this.codePath, digestHex(digest)), bytes);
  }
  code(digest: Uint8Array): Promise<Uint8Array | null> { return read(join(this.codePath, digestHex(digest))); }
  hasCode(digest: Uint8Array): Promise<boolean> { return exists(join(this.codePath, digestHex(digest))); }
  codes(): Promise<Map<string, number>> { return sizes(this.codePath); }
  deleteCode(digest: string): Promise<void> { return remove(this.codePath, join(this.codePath, digest)); }

  // The bytes kept records hold: their headers and each content blob.
  async bytes(): Promise<number> {
    const [headers, contents] = await Promise.all([this.headers(), this.contents()]);
    let total = 0;
    for (const [, header] of headers) total += header.length;
    for (const size of contents.values()) total += size;
    return total;
  }

  async evictOrdinary(keep: number): Promise<void> {
    const names = await list(this.imagesPath);
    const stats = await Promise.all(names.map(async name =>
      [name, await stat(join(this.imagesPath, name), {bigint: true}).catch(missing)] as const));
    const files: Array<[string, bigint, number]> = [];
    let total = 0;
    for (const [name, found] of stats) {
      if (found) { files.push([name, found.mtimeNs, Number(found.size)]); total += Number(found.size); }
    }
    files.sort((a, b) => a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : a[0] < b[0] ? -1 : 1);
    for (const [name, , size] of files) {
      if (total <= keep) break;
      await unlink(join(this.imagesPath, name)).catch(missing);
      total -= size;
    }
  }

  async policy(caller: Caller): Promise<OfflinePolicy> {
    const file = await readFile(join(this.policyPath, callerName(caller)), 'utf8').catch(missing);
    return file === 'allow' ? 'allow' : 'locked';
  }
  setPolicy(caller: Caller, policy: OfflinePolicy): Promise<void> {
    return durable(this.policyPath, join(this.policyPath, callerName(caller)), utf8Encoder.encode(policy));
  }
}

const callerName = (caller: Caller) => named(`${caller.issuer}.${digestHex(caller.subject)}`);

function frame(key: string, header: Uint8Array): Uint8Array {
  const name = utf8Encoder.encode(key), out = new Uint8Array(4 + name.length + header.length);
  new DataView(out.buffer).setUint32(0, name.length);
  out.set(name, 4); out.set(header, 4 + name.length);
  return out;
}
function unframe(file: Uint8Array): [string, Uint8Array] | null {
  if (file.length < 4) return null;
  const length = new DataView(file.buffer, file.byteOffset, file.byteLength).getUint32(0);
  if (4 + length > file.length) return null;
  return [utf8Decoder.decode(file.subarray(4, 4 + length)), new Uint8Array(file.subarray(4 + length))];
}

async function exists(path: string): Promise<boolean> {
  return (await stat(path).catch(missing)) !== null;
}
async function read(path: string): Promise<Uint8Array | null> {
  const file = await readFile(path).catch(missing);
  return file && new Uint8Array(file.buffer, file.byteOffset, file.byteLength);
}
async function list(directory: string): Promise<string[]> {
  return ((await readdir(directory).catch(missing)) ?? []).filter(name => /^[0-9a-f]{64}$/.test(name));
}
async function sizes(directory: string): Promise<Map<string, number>> {
  const names = await list(directory);
  const stats = await Promise.all(names.map(async name => [name, await stat(join(directory, name)).catch(missing)] as const));
  const out = new Map<string, number>();
  for (const [name, found] of stats) if (found) out.set(name, found.size);
  return out;
}
async function syncDirectory(directory: string): Promise<void> {
  const handle = await open(directory, 'r');
  try { await handle.sync(); } finally { await handle.close(); }
}
async function durable(directory: string, path: string, bytes: Uint8Array): Promise<void> {
  await mkdir(directory, {recursive: true, mode: 0o700});
  const temporary = join(directory, `.kept-${process.pid}-${crypto.randomUUID()}`);
  const file = await open(temporary, 'wx', 0o600);
  try {
    await file.writeFile(bytes);
    await file.sync();
  } catch (error) {
    await file.close();
    await unlink(temporary).catch(() => {});
    throw error;
  }
  await file.close();
  await rename(temporary, path);
  await syncDirectory(directory);
}
async function remove(directory: string, path: string): Promise<void> {
  if (await unlink(path).then(() => true, missing)) await syncDirectory(directory);
}
