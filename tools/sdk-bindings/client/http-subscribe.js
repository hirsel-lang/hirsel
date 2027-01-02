/** @import {Client} from './live.js' */
/** @import {Clock} from './browser.js' */
/** @import {HttpRequest} from './persistence.js' */
/** @import {Group, GroupEvent, Row} from './protocol/frame.js' */
/** @import {ImageState, ImageSlots, GroupStep, SubscriptionCodec} from './image.js' */
/** @import {SubscriptionEnd} from './outcome.js' */
/** @import {HttpOptions, WireBatch, SseBinding, SseCodecs, End, SseOptions, SseSubscription, Bookmark} from './http-subscribe.js' */
/** @typedef {End | {tag: 'Expired'; cause: string} | {tag: 'Lost' | 'Eof' | 'Reset' | 'Unavailable'}} StreamResult */
import {defaultClock} from './browser.js';
import {resolvePlaceHttpUrl, subjectLengthError} from './delivery.js';
import {commitImage, freezeDecoded, invalidation, stageImageValue, subscriptionHandle} from './image.js';
import {eventCallback} from './event.js';

const own = Object.hasOwn;

/**
 * @param {ReadableStream<Uint8Array>} body
 * @param {AbortSignal} signal
 * @param {(delay: number) => void} retry
 * @returns {AsyncGenerator<{name: string; data: string; id: string | undefined}, "lost" | "eof", unknown>}
 */
async function* eventStream(body, signal, retry) {
  const reader = body.getReader();
  const cancel = () => { void reader.cancel().catch(() => {}); };
  signal.addEventListener('abort', cancel, {once: true});
  const decoder = new TextDecoder();
  /** @type {string | undefined} */
  let id;
  let buffer = '', name = '', data = [], skipLF = false;
  try {
    while (!signal.aborted) {
      let part;
      try { part = await reader.read(); } catch { return 'lost'; }
      if (part.done || signal.aborted) return 'eof';
      const text = decoder.decode(part.value, {stream: true});
      if (!text) continue;
      buffer += skipLF && text[0] === '\n' ? text.slice(1) : text;
      skipLF = false;
      let start = 0;
      const len = buffer.length;
      while (start < len) {
        const lf = buffer.indexOf('\n', start);
        const cr = buffer.indexOf('\r', start);
        let cut, advance;
        if (cr >= 0 && (lf < 0 || cr < lf)) {
          cut = cr;
          if (cr + 1 < len && buffer.charCodeAt(cr + 1) === 10) {
            advance = 2;
            skipLF = false;
          } else {
            advance = 1;
            skipLF = cr + 1 === len;
          }
        } else if (lf >= 0) {
          cut = lf;
          advance = 1;
          skipLF = false;
        } else {
          break;
        }
        const line = buffer.slice(start, cut);
        start = cut + advance;
        if (!line) {
          if (data.length) yield {name: name || 'message', data: data.join('\n'), id};
          name = ''; data = []; id = undefined;
          continue;
        }
        const colon = line.indexOf(':');
        const field = colon < 0 ? line : line.slice(0, colon);
        const value = colon < 0 ? '' : (line.charCodeAt(colon + 1) === 32 ? line.slice(colon + 2) : line.slice(colon + 1));
        if (field === 'event') name = value;
        else if (field === 'data') data.push(value);
        else if (field === 'id' && !value.includes('\0')) id = value;
        else if (field === 'retry' && /^[0-9]+$/.test(value)) retry(Math.min(10000, Number(value)));
      }
      buffer = start === len ? '' : buffer.slice(start);
    }
    return 'eof';
  } finally {
    signal.removeEventListener('abort', cancel);
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

/**
 * @param {Clock} clock
 * @param {number} delay
 * @param {AbortSignal} signal
 * @returns {Promise<void>}
 */
function pause(clock, delay, signal) {
  if (signal.aborted) return Promise.resolve();
  return new Promise(resolve => {
    const done = () => {
      signal.removeEventListener('abort', done);
      clock.clear(timer);
      resolve();
    };
    const timer = clock.set(done, delay);
    signal.addEventListener('abort', done, {once: true});
  });
}

/**
 * @param {SseBinding} binding
 * @param {WireBatch} envelope
 * @param {boolean} initialized
 * @param {SseCodecs} codecs
 * @param {Map<string, import('./http-subscribe.js').Projection>} slots
 */
function sseBatch(binding, envelope, initialized, {httpVersion, batchGroups, completeGroup, readGroup, convert}, slots) {
  const version = httpVersion(envelope.version);
  const rawGroups = batchGroups(envelope);
  let first = false, replaced = false;
  /** @type {Uint8Array | undefined} */
  let value;
  /** @type {Row[]} */
  let rows = [];
  /** @type {Array<{version: bigint; order: number; payload: unknown}>} */
  const events = [];
  for (let gi = 0; gi < rawGroups.length; gi++) {
    const group = rawGroups[gi];
    const complete = completeGroup(group);
    if (!binding.event && own(group, 'events')) throw new TypeError('events on an ordinary subscription');
    const decoded = readGroup(binding, group, slots);
    if (complete) {
      if (gi === 0) first = true;
      replaced = true;
      value = binding.value.encode(decoded.value);
      rows = [];
    } else {
      if (own(decoded, 'value')) value = binding.value.encode(decoded.value);
      if (binding.event) pushSseOccurrences(binding, version, group.events, convert, events);
    }
    for (let ri = 0; ri < decoded.rows.length; ri++) {
      const row = decoded.rows[ri];
      const slot = /** @type {number} */ (binding.slotIndex.get(row.slot));
      rows.push({slot, key: binding.keys[slot].encode(row.key), value: row.present
        ? {tag: 'Some', value: binding.rows[slot].encode(row.value)} : {tag: 'None'}});
    }
  }
  if (!first && !initialized) throw new TypeError('delta before complete');
  return {version, step: {sub: 0, first, replaced, value, rows}, events};
}

/**
 * @param {SseBinding} binding
 * @param {bigint} version
 * @param {unknown} rawEvents
 * @param {SseCodecs["convert"]} convert
 * @param {Array<{version: bigint; order: number; payload: unknown}>} out
 */
function pushSseOccurrences(binding, version, rawEvents, convert, out) {
  if (!Array.isArray(rawEvents) || rawEvents.length > 64) throw new TypeError('invalid SSE events');
  for (let i = 0; i < rawEvents.length; i++) {
    const event = rawEvents[i];
    if (!event || !own(event, 'payload')) throw new TypeError('missing SSE event payload');
    const {order, payload} = event;
    if (order !== i) throw new TypeError('invalid SSE event order');
    const decoded = convert(.../** @type {NonNullable<SseBinding['event']>} */ (binding.event), payload, false);
    out.push({version, order, payload: freezeDecoded(decoded)});
  }
}

/**
 * @param {Pick<Client, "httpSubscribeCredential">} client
 * @param {HttpOptions} options
 * @param {SseBinding} binding
 * @param {HttpRequest} request
 * @param {SseCodecs} codecs
 * @param {Bookmark} bookmark
 * @param {SseOptions} [subscription]
 * @returns {SseSubscription}
 */
export function subscribeHttp(client, options, binding, request, codecs, bookmark, subscription = {}) {
  const {httpVersion, convert, outcomeSchema} = codecs;
  /** @type {Map<string, import('./http-subscribe.js').Projection> | undefined} */
  let slots;
  // The shared image owns keys and rows erased from a particular binding.
  const codec = /** @type {SubscriptionCodec<unknown, ImageSlots, ImageSlots>} */ (
    /** @type {unknown} */ (binding.codec)
  );
  const controller = new AbortController();
  const signal = subscription.signal ? AbortSignal.any([controller.signal, subscription.signal]) : controller.signal;
  /**
   * @type {ImageState & {active: boolean}}
   */
  const state = {active: !signal.aborted, image: undefined};
  /** @type {bigint | undefined} */
  let version;
  // HTTP B-9: the newest batch id resumes the stream as Last-Event-ID. The server still opens
  // with a Complete; the id only bounds how old that Complete may be.
  /** @type {string | undefined} */
  let lastId;
  let dispatching = false, abortAfterDispatch = false;
  /** @type {(callback: () => void) => void} */
  const notify = binding.event ? eventCallback : callback => callback();
  const handle = /** @type {SseSubscription} */ (subscriptionHandle(state, codec, () => {
    if (dispatching) abortAfterDispatch = true;
    else controller.abort();
  }));
  const clear = () => {
    const hadImage = state.image !== undefined;
    state.image = undefined;
    const after = version;
    version = undefined;
    if (hadImage) {
      notify(() => subscription.onChange?.(handle, invalidation));
      if (binding.event) notify(() => subscription.onGap?.(handle, {after}));
    }
  };
  const stop = () => { state.active = false; state.image = undefined; };
  signal.addEventListener('abort', stop, {once: true});
  handle.done = run().finally(() => {
    signal.removeEventListener('abort', stop);
    stop();
  });
  void handle.done.catch(() => {});
  return handle;

  /**
   * @returns {Promise<End>}
   */
  async function run() {
    const clock = options.clock ?? defaultClock;
    const fetcher = options.fetch ?? globalThis.fetch;
    const url = resolvePlaceHttpUrl(options.url, request.path);
    let retry = 1000, backoff = retry, retried = false;
    const delay = async () => {
      const wait = clock.random() * backoff;
      backoff = Math.min(10000, backoff * 2);
      await pause(clock, wait, signal);
    };
    while (!signal.aborted) {
      let credential;
      try {
        credential = await client.httpSubscribeCredential(signal);
      } catch (error) {
        if (signal.aborted) break;
        throw error;
      }
      const attempt = AbortSignal.any([signal, credential.signal]);
      const headers = new Headers(options.headers);
      headers.set('Accept', 'text/event-stream');
      if (credential.authorization !== undefined) headers.set('Authorization', credential.authorization);
      // B-13 takes Freshness on Query entries only; Event streams carry no positions.
      let sent = binding.event ? [] : bookmark.sent();
      if (sent.length !== 0) headers.set('Hirsel-Freshness', 'at-least=' + sent.join(','));
      if (lastId !== undefined) headers.set('Last-Event-ID', lastId);
      credential.signal.addEventListener('abort', clear, {once: true});
      let result;
      try {
        result = await consume();
      } finally {
        credential.signal.removeEventListener('abort', clear);
      }
      if (signal.aborted) break;
      if (credential.signal.aborted) continue;
      if (result.tag === 'Expired') {
        clear();
        await credential.refused(result.cause, retried);
        retried = true;
      } else if (result.tag === 'Ended') {
        stop();
        notify(() => subscription.onEnd?.(result.reason));
        return result;
      } else if (result.tag === 'Refused' || result.tag === 'Forbidden') {
        return result;
      } else {
        clear();
        if (result.tag === 'Lost' || result.tag === 'Reset' || result.tag === 'Unavailable') await delay();
      }

      /**
       * @returns {Promise<StreamResult>}
       */
      async function consume() {
        let response;
        try {
          response = await fetcher(url, {method: binding.method, headers, redirect: options.redirect ?? 'error', signal: attempt});
        } catch {
          return {tag: 'Lost'};
        }
        if (attempt.aborted) {
          await response.body?.cancel().catch(() => {});
          return {tag: 'Lost'};
        }
        if (response.status === 401) {
          void response.body?.cancel().catch(() => {});
          return {tag: 'Expired', cause: 'HTTP Subscribe 401'};
        }
        if (response.status !== binding.okStatus) {
          let body;
          try { body = await response.text(); } catch { body = ''; }
          // An empty 503 is the place unable to decide now: a binding's Unavailable
          // (RUNNER-SPEC §15.6) or transport capacity. It is not a credential failure, so
          // the same bytes re-request after jittered backoff, as after a lost stream.
          // A 503 with a body is the subscription's own refusal (budget, reset).
          if (response.status === 400) {
            const problem = subjectLengthError(body);
            if (problem) throw problem;
          }
          if (response.status === 403 && body === '') return {tag: 'Forbidden'};
          if (response.status === 503 && body === '') return {tag: 'Unavailable'};
          // B-13: the place has not reached this client's bookmark yet; reconnect as after a Reset.
          if (response.status === 503 && body === '{"refused":"reset"}') return {tag: 'Reset'};
          return {tag: 'Refused', status: response.status, body};
        }
        retried = false;
        if (!/^text\/event-stream(?:\s*;|\s*$)/i.test(response.headers.get('Content-Type') ?? '') || !response.body) {
          void response.body?.cancel().catch(() => {});
          throw new TypeError('expected a text/event-stream response');
        }
        const events = eventStream(response.body, attempt, ms => { retry = backoff = ms; });
        try {
          for (;;) {
            const event = await events.next();
            if (attempt.aborted) return {tag: 'Lost'};
            if (event.done) return {tag: event.value === 'lost' ? 'Lost' : 'Eof'};
            const {name, data, id} = event.value;
            if (name === 'batch') {
              slots ??= new Map((binding.projections ?? []).map(slot => [slot.slot, slot]));
              const batch = sseBatch(binding, JSON.parse(data), version !== undefined, codecs, slots);
              if (id !== undefined) {
                bookmark.advance(sent, id);
                sent = [id];
                lastId = id;
              }
              if (version !== undefined && batch.version < version) throw new TypeError('SSE version went backwards');
              const {step} = batch;
              const edit = stageImageValue(codec, state.image, step, step.replaced, step.value);
              const change = commitImage(state, edit);
              version = batch.version;
              backoff = retry;
              dispatching = binding.event !== undefined;
              try {
                if (change.replaced || change.value || change.rows.length) notify(() => subscription.onChange?.(handle, change));
                for (const event of batch.events) notify(() => subscription.onEvent?.(handle, event));
              } finally {
                dispatching = false;
                if (abortAfterDispatch) controller.abort();
              }
            } else if (name === 'ended') {
              const ended = JSON.parse(data);
              if (ended.sub !== 0) throw new TypeError('invalid SSE ended');
              return {tag: 'Ended', reason: /** @type {SubscriptionEnd} */ (freezeDecoded(convert(...outcomeSchema, ended.outcome, false)))};
            } else if (name === 'reset') {
              const reset = JSON.parse(data);
              if (reset.outcomes.length !== 0 || httpVersion(reset.version) < (version ?? 0n)) {
                throw new TypeError('invalid SSE reset');
              }
              return {tag: 'Reset'};
            } else if (name === 'expired') {
              if (JSON.parse(data).reason !== 'auth_expired') throw new TypeError('invalid SSE expiry');
              return {tag: 'Expired', cause: 'HTTP Subscribe expired'};
            }
          }
        } finally {
          await events.return('eof');
        }
      }
    }
    return {tag: 'Aborted'};
  }
}
