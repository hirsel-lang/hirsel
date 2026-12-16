import {callWithScratch} from '../client/live.js';

/**
 * @template A, R
 * @param {number} size
 * @param {(bytes: Uint8Array) => (value: A) => void} writer
 * @param {(bytes: Uint8Array) => R} decode
 */
function smallCall(size, writer, decode) {
  function allocate() {
    const bytes = new Uint8Array(size);
    return {bytes, write: writer(bytes)};
  }
  // An argument or option getter can reenter before admission takes its snapshot.
  /** @type {ReturnType<typeof allocate> | undefined} */
  let spare;
  /**
   * @param {import('../client/live.js').Transport} client
   * @param {import('../client/live.js').Transport['call']} call
   * @param {import('../client/live.js').Want} want
   * @param {A} args
   * @param {import('../client/live.js').CallOptions | undefined} options
   */
  return (client, call, want, args, options) => {
    const scratch = spare ?? allocate();
    spare = undefined;
    try {
      scratch.write(args);
      return callWithScratch(client, call, want, scratch.bytes, decode, options);
    } finally {
      spare = scratch;
    }
  };
}
