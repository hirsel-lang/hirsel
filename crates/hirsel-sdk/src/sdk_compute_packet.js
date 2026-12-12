import {stableSpan} from './codec.js';

export const grantRefusal = kind => ({tag:'Refused',error:{kind}});

export function stageTraffic(span, at, {send,receive}) {
  const slots = span(at >>> 0, 72);
  slots.set(send);
  slots.set(receive, 36);
  const states = new DataView(slots.buffer, slots.byteOffset, slots.byteLength);
  states.setUint32(32, 1, true);
  states.setUint32(68, 1, true);
}

function trafficSpan(bytes) {
  try { return bytes instanceof Uint8Array ? stableSpan(bytes) : undefined; }
  catch { return undefined; }
}

export async function reservePacketSeat(ready, crypto, digest, carrier, mint, members) {
  const closed = new AbortController();
  const lifetime = AbortSignal.any([carrier,closed.signal]);
  lifetime.throwIfAborted();
  // The issuer's binding names this reservation for this actual Wasm instance.
  const seat = {live:await ready()};
  lifetime.throwIfAborted();
  const seed = crypto.getRandomValues(new Uint8Array(32));
  const mintSeed = seed.slice();
  let signal = lifetime, grant, spent = false;
  function discard() {
    grant = undefined;
    if (seed.byteLength) seed.fill(0);
    if (mintSeed.byteLength) mintSeed.fill(0);
    if (seat.busy) {
      queueMicrotask(discard);
      return;
    }
    seat.detach();
    seat.close?.();
    seat.live?.memory.fill(0);
    seat.live = undefined;
  }
  seat.detach = () => signal.removeEventListener('abort', discard);
  seat.recycle = live => {
    live.memory.fill(0);
    seat.detach();
  };
  lifetime.addEventListener('abort', discard, {once:true});
  let recipient;
  try {
    recipient = await digest(crypto, seed);
    lifetime.throwIfAborted();
    grant = await mint(mintSeed, lifetime);
    lifetime.throwIfAborted();
    if (grant?.signal) signal = AbortSignal.any([lifetime,grant.signal]);
  } catch (error) {
    discard();
    throw error;
  } finally {
    if (mintSeed.byteLength) mintSeed.fill(0);
  }
  if (signal !== lifetime) {
    lifetime.removeEventListener('abort', discard);
    signal.addEventListener('abort', discard, {once:true});
    if (signal.aborted) discard();
  }
  seat.signal = signal;
  async function claim(open, entry, args) {
    if (signal.aborted) return grantRefusal('Revoked');
    if (spent) return grantRefusal('Spent');
    spent = true;
    let send, receive;
    try {
      const {recipient: bound, expiresAt, unwrap} = grant ?? {};
      if (typeof bound !== 'string' || !Number.isSafeInteger(expiresAt) || typeof unwrap !== 'function')
        return grantRefusal('InvalidGrant');
      if (bound !== recipient) return grantRefusal('WrongBinding');
      if (Date.now() >= expiresAt) return grantRefusal('Expired');
      let pair;
      try { pair = await unwrap(seed, signal); }
      catch { return grantRefusal(signal.aborted ? 'Revoked' : 'InvalidGrant'); }
      send = trafficSpan(pair?.send);
      receive = trafficSpan(pair?.receive);
      if (signal.aborted) return grantRefusal('Revoked');
      if (Date.now() >= expiresAt) return grantRefusal('Expired');
      if (send?.length !== 32 || receive?.length !== 32 || send.every((byte, i) => byte === receive[i]))
        return grantRefusal('InvalidGrant');
      return open(entry, args, seat, {send,receive});
    } finally {
      grant = undefined;
      if (seed.byteLength) seed.fill(0);
      if (send?.byteLength) send.fill(0);
      if (receive?.byteLength) receive.fill(0);
      if (!seat.machine) discard();
    }
  }
  return {open:members(claim), close:() => closed.abort()};
}
