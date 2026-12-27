import {MemoryStorage} from './sdk/client/memory.js';
import {openPlace} from './sdk/main/place.js';

const isLoopback = url =>
  url.hostname === '127.0.0.1' || url.hostname === 'localhost' || url.hostname === '[::1]';

export async function connect(origin, token) {
  const url = new URL('/hirsel', origin);
  const place = await openPlace(url, {
    ...(url.protocol === 'http:' && isLoopback(url) ? {profile: 'dev'} : {}),
    storage: new MemoryStorage(),
    crashDurable: false,
    credential: async () => new TextEncoder().encode(token),
  });
  try {
    await place.whenReady();
    return place;
  } catch (error) {
    await place.close();
    throw error;
  }
}

export function returned(outcome) {
  if (outcome.tag !== 'Returned') throw new Error(outcome.value?.tag ?? outcome.tag);
  return outcome.value;
}

export function ok(result) {
  if (result.tag !== 'Ok') throw new Error(result.value?.tag ?? 'Request refused');
  return result.value;
}
