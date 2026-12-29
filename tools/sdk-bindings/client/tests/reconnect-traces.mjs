import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {after, test} from 'node:test';
import {loadRuntime} from '../../../../core/programs/runner/tests/client.mjs';
import {Frame} from '../protocol/frame.js';

const sdk = await loadRuntime();
after(sdk.dispose);
const {classifyClose} = await import(`${sdk.dir}/state.js`);
const {MemoryStorage} = await import(`${sdk.dir}/memory.js`);

const tracesUrl = new URL('../../../../core/programs/runner/tests/client-reconnect-traces.json', import.meta.url);
const fixture = JSON.parse(readFileSync(tracesUrl, 'utf8'));
const enc = new TextEncoder();
const bytes = (...values) => Uint8Array.of(...values);

const recoveredWant = {identity: bytes(0), args_fp: 1n, result_fp: 2n, recovery: {tag: 'Some', value: {tag: 'Recovered'}}};
const grantedWant = {identity: bytes(1), args_fp: 1n, result_fp: 2n, recovery: {tag: 'None'}};
const unrecoveredWant = {identity: bytes(2), args_fp: 1n, result_fp: 2n, recovery: {tag: 'Some', value: {tag: 'Unrecovered'}}};
const wants = [recoveredWant, grantedWant, unrecoveredWant];
const kinds = ['transact', 'granted', 'transact'];
const identity = {digest: bytes(0x25, 0x63), target: 'trace', n_place: 1048576n};
const caller = {issuer: 3, subject: bytes(1, 2)};

const tick = () => new Promise(resolve => setImmediate(resolve));
async function drain() { for (let i = 0; i < 20; ++i) await tick(); }

function sameBytes(a, b) {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

function outcomeName(outcome) {
  switch (outcome.tag) {
    case 'Transient': return 'transient';
    case 'RefreshCredential': return 'refresh_credential';
    case 'BindingRevoked': return 'binding_revoked';
    case 'ConnectDenied': return 'connect_denied';
    case 'Incompatible': return 'incompatible';
  }
}

function outcomeRetryable(outcome) {
  return outcome.tag === 'Transient' || outcome.tag === 'RefreshCredential';
}

function canonicalState(state) {
  switch (state) {
    case 'Ready': return 'ready';
    case 'Backoff': return 'retryable';
    case 'CredentialNeeded': return 'refresh_credential';
    case 'Incompatible': return 'terminal_incompatible';
    case 'Unbound': return 'terminal_unbound';
    case 'BindingRevoked': return 'terminal_revoked';
    case 'ConnectDenied': return 'terminal_denied';
    case 'SubjectTooLong': return 'terminal_subject_too_long';
    case 'Behind': return 'handshake_behind';
    case 'BookmarkReset': return 'handshake_bookmark_reset';
    default: return state.toLowerCase();
  }
}

test('shared close_matrix matches TypeScript classifyClose', () => {
  assert.equal(fixture.contract, 'hirsel.client.reconnect.v1');
  assert.equal(fixture.close_matrix.length, 40);
  for (const row of fixture.close_matrix) {
    const got = classifyClose(row.welcomed, row.code);
    assert.equal(outcomeName(got), row.outcome, `code=${row.code} welcomed=${row.welcomed}`);
    assert.equal(outcomeRetryable(got), row.retryable, `retryable code=${row.code} welcomed=${row.welcomed}`);
    assert.equal(got.closeCode ?? null, row.reported_close_code, `closeCode code=${row.code} welcomed=${row.welcomed}`);
  }
});

for (const trace of fixture.traces) {
  test(`shared reconnect trace: ${trace.name}`, async () => {
    const sockets = [];
    let epoch = 0n;
    let time = 1000;
    let timerId = 0;
    const timers = new Map();
    const clock = {
      now: () => time,
      random: () => 0.5,
      set: (fn, ms) => { const id = ++timerId; timers.set(id, {fn, at: time + ms}); return id; },
      clear: id => { timers.delete(id); },
    };

    const recoveredSent = new Map(); // traceIntent -> {streamHex, position, key, arg, callIntent, handle, epoch, sendId}
    const traceCalls = new Map(); // traceIntent -> {kind, arg, call}
    const handleToStream = new Map(); // handle -> {streamHex, epoch}
    const historyMissingStreams = new Set();
    let nextHandle = 0n;
    let settledUnknown = [];
    let allSettledUnknown = [];
    let settledOk = [];
    let replayedSame = false;
    let ambiguousReplayed = 0;

    let initialConsumed = false;
    let pendingCredResolve = null;
    let credentialRequested = false;

    const credential = trace.initial_credential === null ? undefined : () => {
      if (!initialConsumed) {
        initialConsumed = true;
        return Promise.resolve(enc.encode(trace.initial_credential));
      }
      credentialRequested = true;
      return new Promise(resolve => { pendingCredResolve = resolve; });
    };

    const storage = new MemoryStorage();
    const socket = () => {
      let linkSendCount = 0n;
      const link = {
        sent: [],
        bufferedAmount: 0,
        binaryType: 'arraybuffer',
        onopen: null,
        onmessage: null,
        onclose: null,
        onerror: null,
        close() {},
        send(raw) {
          const frame = Frame.decode(raw);
          link.sent.push(frame);
          if (frame.tag === 'QueueResume') {
            const {stream, epoch: queueEpoch, settled} = frame.value;
            const streamKey = sdk.streamHex(stream);
            if (historyMissingStreams.has(streamKey)) {
              link.emit({tag: 'QueueReady', values: [stream, queueEpoch, {tag: 'HistoryMissing'}]});
            } else {
              const handle = ++nextHandle;
              handleToStream.set(handle, {streamHex: streamKey, epoch: queueEpoch});
              link.emit({tag: 'QueueReady', values: [stream, queueEpoch, {tag: 'Owned', values: [handle, settled, settled]}]});
            }
          } else if (frame.tag === 'Call') {
            for (const start of frame.values[0]) {
              const sendId = linkSendCount++;
              if (start.tag === 'NumberedStart') {
                const item = start.values[1];
                const info = handleToStream.get(item.handle);
                assert.ok(info, `${trace.name}: missing queue handle ${item.handle}`);
                let matched = false;
                for (const rec of recoveredSent.values()) {
                  if (rec.streamHex === info.streamHex &&
                      rec.position === item.position &&
                      sameBytes(rec.key, item.key) &&
                      sameBytes(rec.arg, item.arg)) {
                    rec.handle = item.handle;
                    rec.epoch = item.epoch;
                    rec.sendId = sendId;
                    replayedSame = true;
                    matched = true;
                  }
                }
                if (!matched) {
                  for (const [id, entry] of traceCalls) {
                    if (entry.kind === 'recovered' && sameBytes(entry.arg, item.arg) && !recoveredSent.has(id)) {
                      recoveredSent.set(id, {
                        streamHex: info.streamHex,
                        position: item.position,
                        key: item.key.slice(),
                        arg: item.arg.slice(),
                        callIntent: entry.call.intent,
                        handle: item.handle,
                        epoch: item.epoch,
                        sendId,
                      });
                      break;
                    }
                  }
                }
              } else if (start.tag === 'OnceStart' || start.tag === 'StreamStart' || start.tag === 'LocalStart') {
                if (epoch > 1n) ambiguousReplayed += 1;
              }
            }
          }
        },
        emit(frame) { link.onmessage?.({data: Frame.encode(frame)}); },
      };
      sockets.push(link);
      queueMicrotask(() => link.onopen?.());
      return link;
    };

    const client = await sdk.Client.open({
      url: 'wss://trace.invalid/hirsel',
      wants,
      kinds,
      identity,
      storage,
      socket,
      clock,
      ...(credential ? {credential} : {}),
    });

    const welcomeAndPlace = async link => {
      epoch += 1n;
      link.emit({
        tag: 'Welcome',
        values: [
          caller, epoch,
          {calls: 64n, byte_count: 262144n, share_calls: 64, share_bytes: 262144n},
          262144, 65536n,
          identity.digest, identity.target, identity.n_place,
          1369353600000n, 100000n,
          {hi: 7n, lo: 8n}, 3,
          {item_bytes: 65536, positions: 64, retained_bytes: 262144n},
        ],
      });
      await drain();
      for (let slot = 0; slot < wants.length; ++slot) {
        link.emit({tag: 'Placed', value: {tag: 'Ready', value: slot}});
      }
      await drain();
    };

    const currentLink = () => sockets[sockets.length - 1];

    try {
      for (const step of trace.steps) {
        settledUnknown = [];
        settledOk = [];
        replayedSame = false;
        const beforeSockets = sockets.length;

        switch (step.action) {
          case 'connect_ready':
            await drain();
            await welcomeAndPlace(currentLink());
            break;
          case 'connect_await_welcome':
            await drain();
            assert.ok(currentLink().sent.some(f => f.tag === 'Hello'), `${trace.name}: expected Hello`);
            break;
          case 'send_call': {
            const slot = step.call_kind === 'recovered' ? 0 : step.call_kind === 'granted' ? 1 : 2;
            const arg = enc.encode(step.arg);
            const opts = step.call_kind === 'recovered' ? {queue: 'rec'}
              : step.call_kind === 'unrecovered' ? {queue: 'unr'} : undefined;
            const call = client.call(wants[slot], arg, raw => raw, opts);
            const entry = {kind: step.call_kind, arg, call};
            traceCalls.set(step.intent, entry);
            call.then(outcome => {
              if (outcome.tag === 'LocallyUnknown') {
                settledUnknown.push(step.intent);
                allSettledUnknown.push(step.intent);
              } else if (outcome.tag === 'Returned') {
                settledOk.push(step.intent);
              }
            }, () => {});
            await drain();
            break;
          }
          case 'lose':
            credentialRequested = false;
            currentLink().onclose?.({code: step.code});
            await drain();
            break;
          case 'supply_credential': {
            assert.ok(pendingCredResolve, `${trace.name}: expected pending credential refresh`);
            const resolve = pendingCredResolve;
            pendingCredResolve = null;
            credentialRequested = false;
            resolve(step.token_failed || step.token === null ? undefined : enc.encode(step.token));
            await drain();
            break;
          }
          case 'supply_credential_await_welcome': {
            assert.ok(pendingCredResolve, `${trace.name}: expected pending credential refresh`);
            const resolve = pendingCredResolve;
            pendingCredResolve = null;
            credentialRequested = false;
            resolve(step.token === null ? undefined : enc.encode(step.token));
            await drain();
            assert.ok(sockets.length > beforeSockets, `${trace.name}: expected new socket after refresh`);
            assert.ok(currentLink().sent.some(f => f.tag === 'Hello'), `${trace.name}: expected Hello after refresh`);
            break;
          }
          case 'supply_credential_ready': {
            assert.ok(pendingCredResolve, `${trace.name}: expected pending credential refresh`);
            const resolve = pendingCredResolve;
            pendingCredResolve = null;
            credentialRequested = false;
            resolve(step.token === null ? undefined : enc.encode(step.token));
            await drain();
            assert.ok(sockets.length > beforeSockets, `${trace.name}: expected new socket after refresh`);
            await welcomeAndPlace(currentLink());
            break;
          }
          case 'reconnect_ready': {
            client.reconnect();
            await drain();
            if (pendingCredResolve) {
              const resolve = pendingCredResolve;
              pendingCredResolve = null;
              credentialRequested = false;
              resolve(step.token === null ? undefined : enc.encode(step.token));
              await drain();
            }
            assert.ok(sockets.length > beforeSockets, `${trace.name}: expected new socket on reconnect`);
            await welcomeAndPlace(currentLink());
            break;
          }
          case 'refusal': {
            credentialRequested = false;
            let frame;
            if (step.refusal === 'subject_too_long') frame = {tag: 'SubjectTooLong', values: [64n, 70n]};
            else if (step.refusal === 'behind') frame = {tag: 'RefusedOpen', value: {tag: 'Behind', value: {store: {hi: 7n, lo: 8n}, branch: 3, version: 4n}}};
            else if (step.refusal === 'bookmark_reset') frame = {tag: 'Reset', values: [4n, {tag: 'Holder'}, 0n, [], [], []]};
            else throw new Error(`unknown refusal ${step.refusal}`);
            currentLink().emit(frame);
            await drain();
            break;
          }
          case 'reply_ok': {
            const rec = recoveredSent.get(step.intent);
            assert.ok(rec, `${trace.name}: missing recovered record for intent ${step.intent}`);
            currentLink().emit({
              tag: 'Batch',
              values: [
                epoch + 10n, {tag: 'Holder'}, 0n, [], [], [],
                [{
                  handle: rec.handle,
                  epoch: rec.epoch,
                  position: rec.position,
                  send_id: rec.sendId,
                  result: {tag: 'Decided', value: {tag: 'Returned', value: enc.encode('ok')}},
                }],
                {tag: 'None'}, {tag: 'None'},
              ],
            });
            await drain();
            break;
          }
          case 'reply_history_unavailable': {
            const rec = recoveredSent.get(step.intent);
            assert.ok(rec, `${trace.name}: missing recovered record for intent ${step.intent}`);
            historyMissingStreams.add(rec.streamHex);
            currentLink().emit({tag: 'Revoked', value: rec.sendId});
            await drain();
            break;
          }
          default:
            throw new Error(`unknown action ${step.action}`);
        }

        if (step.expect_state !== undefined) {
          assert.equal(canonicalState(client.state), step.expect_state, `${trace.name}: state mismatch`);
        }
        if (step.expect_auto_retry !== undefined) {
          const autoRetry = client.state === 'Backoff' || client.state === 'CredentialNeeded';
          assert.equal(autoRetry, step.expect_auto_retry, `${trace.name}: auto_retry mismatch`);
        }
        if (step.expect_credential_requested !== undefined) {
          assert.equal(credentialRequested, step.expect_credential_requested, `${trace.name}: credential_requested mismatch`);
        }
        if (step.check_close_code) {
          assert.equal(client.lastCloseCode ?? null, step.expect_close_code, `${trace.name}: lastCloseCode mismatch`);
        }
        if (step.expect_unknown !== undefined) {
          assert.deepEqual([...settledUnknown].sort((a, b) => a - b), [...step.expect_unknown].sort((a, b) => a - b),
            `${trace.name}: settled_unknown mismatch`);
        }
        if (step.expect_unknown_at_least !== undefined) {
          for (const id of step.expect_unknown_at_least) {
            assert.ok(settledUnknown.includes(id), `${trace.name}: missing unknown intent ${id}`);
          }
        }
        if (step.expect_unknown_total !== undefined) {
          assert.deepEqual([...allSettledUnknown].sort((a, b) => a - b), [...step.expect_unknown_total].sort((a, b) => a - b),
            `${trace.name}: all_settled_unknown mismatch`);
        }
        if (step.expect_retained !== undefined) {
          const pending = client.pending().filter(p => p.phase.tag !== 'Retained');
          const retainedIds = [];
          for (const [id, rec] of recoveredSent) {
            if (pending.some(p => {
              let v = 0n;
              for (const b of p.intent) v = (v << 8n) | BigInt(b);
              return v === rec.callIntent;
            })) retainedIds.push(id);
          }
          assert.deepEqual(retainedIds.sort((a, b) => a - b), [...step.expect_retained].sort((a, b) => a - b),
            `${trace.name}: retained intents mismatch`);
        }
        if (step.expect_replayed_same_identity !== undefined) {
          assert.equal(replayedSame, step.expect_replayed_same_identity, `${trace.name}: replayed_same_identity mismatch`);
        }
        if (step.expect_ambiguous_replayed !== undefined) {
          assert.equal(ambiguousReplayed, step.expect_ambiguous_replayed, `${trace.name}: ambiguous_replayed mismatch`);
        }
        if (step.expect_settled_ok !== undefined) {
          assert.deepEqual([...settledOk].sort((a, b) => a - b), [...step.expect_settled_ok].sort((a, b) => a - b),
            `${trace.name}: settled_ok mismatch`);
        }
      }
    } finally {
      await client.close();
    }
  });
}
